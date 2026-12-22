//! Files use the current authenticated conversation, never a global picker
//! destination. Keep the draft, asynchronous result and preview scoped even
//! if the user switches channels while a dialog is still open.
use super::{model::DraftKey, *};
use anyhow::Context as _;
use peer_rooms::attachment::{File, Info, Request, Response as ResultFile, Transfer};
use platform::peers::{self, files::attachment as local};
use std::{
    collections::{HashMap, VecDeque},
    thread::JoinHandle,
};

mod paste;
pub(in crate::ui) use paste::PrivatePaste;
mod text;
pub(in crate::ui) use text::Reader;
mod cards;
mod queue;
pub(in crate::ui) use queue::Rename;
mod collection;
pub(in crate::ui) use collection::Collection;
mod gallery;
pub(in crate::ui) use gallery::Gallery;
mod movie;
mod player;
pub(in crate::ui) use movie::Watch;
mod recording;

fn image_data(rgba: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    )
}

fn pasted_image(ctx: &Context) -> Option<Arc<ColorImage>> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| {
            if let egui::Event::PasteImage(p) = e {
                Some(p.clone())
            } else {
                None
            }
        })
    })
}

fn from_paste(image: Arc<ColorImage>) -> Result<File> {
    let [w, h] = image.resolution();
    anyhow::ensure!(w.saturating_mul(h) <= 25_000_000, "Imagem muito grande.");
    let bytes = image
        .pixels()
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect::<Vec<u8>>();
    let image =
        image::RgbaImage::from_raw(w as u32, h as u32, bytes).context("Imagem inválida.")?;
    local::pasted(image)
}

struct Picture {
    frames: Arc<local::Preview>,
    image: TextureHandle,
    frame: usize,
    next: Instant,
    playing: bool,
}
impl Picture {
    fn new(ctx: &Context, frames: impl Into<Arc<local::Preview>>) -> Self {
        let frames = frames.into();
        let image = ctx.load_texture(
            "chat-preview",
            image_data(&frames.frames[0].0),
            TextureOptions::LINEAR,
        );
        Self {
            frames,
            image,
            frame: 0,
            next: Instant::now(),
            playing: false,
        }
    }
    fn tick(&mut self, ctx: &Context) {
        if !self.playing {
            return;
        }
        let now = Instant::now();
        if now >= self.next {
            self.frame = (self.frame + 1) % self.frames.frames.len();
            let (pixels, delay) = &self.frames.frames[self.frame];
            self.image.set(image_data(pixels), TextureOptions::LINEAR);
            self.next = now + *delay;
        }
        ctx.request_repaint_after(self.next.saturating_duration_since(now));
    }
    fn size(&self) -> usize {
        self.frames
            .frames
            .iter()
            .map(|(p, _)| p.as_raw().len())
            .sum::<usize>()
            + self.frames.frames[0].0.as_raw().len()
    }
}

#[derive(Clone)]
pub(super) struct ForwardFile {
    file: File,
    frames: Option<Arc<local::Preview>>,
}

pub(super) struct Publication {
    file: ForwardFile,
    transfer: Transfer,
}

impl ForwardFile {
    pub(super) fn publish(
        &self,
        app: &App,
        to: peer_rooms::ChatTarget,
        caption: String,
    ) -> Option<Publication> {
        let file = self.file.forwarded();
        let transfer = app
            .mesh
            .as_ref()?
            .attachment(Request::Publish {
                to,
                caption,
                file: file.clone(),
            })
            .ok()?;
        Some(Publication {
            file: ForwardFile {
                file,
                frames: self.frames.clone(),
            },
            transfer,
        })
    }
}

impl Publication {
    pub(super) fn accepted(&self, app: &mut App, t: Thread, ctx: &Context) -> Option<bool> {
        match self.transfer.result.try_recv() {
            Ok(Ok(ResultFile::Published(id))) => {
                if app.can_send_to(t) {
                    let picture = self
                        .file
                        .frames
                        .as_ref()
                        .map(|p| Picture::new(ctx, p.clone()));
                    app.chat_ui.files.insert(
                        t,
                        id,
                        Stored {
                            file: self.file.file.clone(),
                            picture,
                        },
                    );
                }
                Some(true)
            }
            Err(crossbeam_channel::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(25));
                None
            }
            _ => Some(false),
        }
    }
}

struct Stored {
    file: File,
    picture: Option<Picture>,
}

impl Stored {
    fn size(&self) -> usize {
        self.file.info().size + self.picture.as_ref().map_or(0, Picture::size)
    }
}

const MAX_BATCH: usize = 4;
const DRAFT_BUDGET: usize = 96 * 1024 * 1024;
#[derive(Default)]
struct Batch {
    files: VecDeque<Stored>,
    selected: usize,
}
impl Batch {
    fn remove(&mut self, index: usize) -> Option<Stored> {
        let taken = self.files.remove(index);
        if taken.is_some() && index < self.selected {
            self.selected -= 1;
        }
        self.selected = self.selected.min(self.files.len().saturating_sub(1));
        taken
    }
}
enum Work {
    Audio(usize, Box<audio::Audition>),
    Prepare(DraftKey, Vec<(File, Option<local::Preview>)>),
    Ready(u64, File, Option<local::Preview>),
    Saved(String),
    PrivatePaste(peer_rooms::hub::Audience, PathBuf),
    PasteFailed,
    Kept(u64, bool),
    StorageError,
    Unavailable,
    Cancelled,
}
struct Job {
    target: Thread,
    message: Option<u64>,
    worker: JoinHandle<Result<Work>>,
    audio: bool,
}
enum Operation {
    Publish {
        slot: DraftKey,
        draft: Option<String>,
        reference: Option<model::Reference>,
        silent: bool,
    },
    Fetch(u64),
}
struct Active {
    target: Thread,
    action: Operation,
    transfer: Transfer,
}

#[derive(Default)]
pub(in crate::ui) struct Files {
    pub(super) revision: u64,
    prepared: HashMap<DraftKey, Batch>,
    ready: VecDeque<(Thread, u64, Stored)>,
    active: Option<Active>,
    job: Option<Job>,
    player: Option<player::Player>,
    recording: Option<recording::Recording>,
}
impl Files {
    fn find(&self, target: Thread, id: u64) -> Option<&Stored> {
        self.ready
            .iter()
            .find(|(t, k, _)| *t == target && *k == id)
            .map(|(_, _, s)| s)
    }
    fn insert(&mut self, t: Thread, id: u64, file: Stored) {
        self.revision = self.revision.wrapping_add(1);
        self.ready.retain(|(k, m, _)| *k != t || id != *m);
        let mut total = self.ready.iter().map(|(_, _, f)| f.size()).sum::<usize>() + file.size();
        while total > 96 * 1024 * 1024 || self.ready.len() >= 48 {
            if let Some((_, _, old)) = self.ready.pop_front() {
                total -= old.size()
            } else {
                break;
            }
        }
        self.ready.push_back((t, id, file));
    }
    pub(in crate::ui) fn forget(&mut self, t: Thread, id: Option<u64>) {
        if id.is_none() && self.recording.as_ref().is_some_and(|r| r.slot.thread == t) {
            self.recording = None;
        }
        if self
            .player
            .as_ref()
            .is_some_and(|p| p.slot.thread == t && (id.is_none() || p.id == id))
        {
            self.player = None;
        }
        self.prepared
            .retain(|slot, _| slot.thread != t || (id.is_some() && slot.topic != id));
        self.revision = self.revision.wrapping_add(1);
        self.ready
            .retain(|(k, m, _)| *k != t || id.is_some_and(|v| v != *m));
        if self.active.as_ref().is_some_and(|a| {
            a.target == t && (id.is_none() || matches!(a.action,Operation::Fetch(m) if id==Some(m)))
        }) {
            self.active = None;
        }
        if self
            .job
            .as_ref()
            .is_some_and(|j| j.target == t && (id.is_none() || j.message == id))
        {
            self.job = None;
        }
    }
    pub(in crate::ui) fn has_draft(&self, t: Thread) -> bool {
        self.prepared.keys().any(|slot| slot.thread == t)
    }
    pub(in crate::ui) fn draft_count(&self, t: DraftKey) -> usize {
        self.prepared.get(&t).map_or(0, |b| b.files.len())
    }
    pub(in crate::ui) fn attached(&self, t: DraftKey) -> bool {
        self.draft_count(t) > 0
    }
    pub(super) fn sending(&self, t: Thread) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| j.target == t && j.message.is_none() && !j.audio)
            || self
                .active
                .as_ref()
                .is_some_and(|a| a.target == t && matches!(a.action, Operation::Publish { .. }))
    }
    fn remaining(&self) -> usize {
        DRAFT_BUDGET.saturating_sub(
            self.prepared
                .values()
                .flat_map(|b| &b.files)
                .map(Stored::size)
                .sum::<usize>(),
        )
    }
    fn take(&mut self, t: DraftKey, index: usize) -> Option<Stored> {
        let batch = self.prepared.get_mut(&t)?;
        let taken = batch.remove(index)?;
        if batch.files.is_empty() {
            self.prepared.remove(&t);
        }
        Some(taken)
    }
    fn busy(&self) -> bool {
        self.job.is_some() || self.active.is_some()
    }
    #[cfg(debug_assertions)]
    pub(in crate::ui) fn observation(&self, t: DraftKey) -> (bool, usize, usize, bool) {
        let list = self.ready.iter().filter(|(k, _, _)| *k == t.thread);
        (
            self.attached(t),
            list.clone().count(),
            list.filter(|(_, _, s)| s.picture.is_some()).count(),
            self.busy(),
        )
    }
}

fn prepare(slot: DraftKey, files: Vec<File>, budget: usize) -> Work {
    // An oversized animation may still be shared even if there isn't
    // room to hold every frame in the draft.
    let mut left = budget.saturating_sub(files.iter().map(|f| f.info().size).sum());
    Work::Prepare(
        slot,
        files
            .into_iter()
            .map(|file| {
                let image = local::preview(&file).filter(|p| {
                    let size = p
                        .frames
                        .iter()
                        .map(|(im, _)| im.as_raw().len())
                        .sum::<usize>()
                        + p.frames[0].0.as_raw().len();
                    if size > left {
                        return false;
                    }
                    left -= size;
                    true
                });
                (file, image)
            })
            .collect(),
    )
}
pub(super) fn format_size(len: usize) -> String {
    if len >= 1024 * 1024 {
        format!("{:.1} MiB", len as f32 / 1048576.)
    } else if len >= 1024 {
        format!("{:.1} KiB", len as f32 / 1024.)
    } else {
        format!("{len} B")
    }
}
fn file_job(
    ctx: &Context,
    target: Thread,
    message: Option<u64>,
    f: impl FnOnce() -> Result<Work> + Send + 'static,
) -> Job {
    let wake = ctx.clone();
    let worker = std::thread::spawn(move || {
        let next = f();
        wake.request_repaint();
        next
    });
    Job {
        target,
        message,
        worker,
        audio: false,
    }
}

impl App {
    fn accept_file(
        &mut self,
        ctx: &Context,
        count: usize,
        load: impl FnOnce() -> Result<Option<Vec<File>>> + Send + 'static,
    ) {
        let slot = self.draft_key();
        let t = slot.thread;
        let drafts = &self.chat_ui.files;
        if self.editing.is_some() || drafts.busy() {
            self.notify(tr("Conclua o anexo ou a edição atual primeiro."));
            return;
        }
        if count > MAX_BATCH.saturating_sub(drafts.draft_count(slot)) {
            self.notify(tr("Você pode anexar até 4 arquivos por envio."));
            return;
        }
        let budget = drafts.remaining();
        if (!drafts.attached(slot) && drafts.prepared.len() >= 4) || budget == 0 {
            self.notify(tr("Envie ou remova um anexo de outro rascunho."));
            return;
        }
        self.chat_ui.files.job = Some(file_job(ctx, t, None, move || {
            Ok(match load()? {
                Some(files) => prepare(slot, files, budget),
                None => Work::Cancelled,
            })
        }));
        self.chat_ui.focus = true;
    }
    pub(super) fn pick_file(&mut self, ctx: &Context) {
        if self.thread().private() {
            self.private_files(Some(vec![]), None);
            return;
        }
        self.accept_file(ctx, 1, || match peers::choose_attachment()? {
            Some(path) => Ok(Some(vec![local::input(&path)?])),
            None => Ok(None),
        });
    }
    pub(super) fn file_input(&mut self, ui: &Ui, r: Rect, typing: bool) {
        if !ui.is_enabled() || self.dialog.is_some() || !self.foreground {
            return;
        }
        let ctx = ui.ctx();
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::U)) {
            self.pick_file(ctx);
            return;
        }
        let dropped = crate::ui::hub::file_drop(
            ui,
            r,
            if self.thread().private() {
                tr("Solte arquivos ou pastas para enviar no privado")
            } else {
                tr("Solte até 4 arquivos de 10 MiB cada")
            },
        );
        if !dropped.is_empty() && self.thread().private() {
            self.private_files(
                Some(dropped.iter().map(|item| item.path().to_owned()).collect()),
                None,
            );
        } else if !dropped.is_empty() {
            self.accept_file(ctx, dropped.len(), move || {
                let files = dropped
                    .iter()
                    .map(|item| local::input(item.path()))
                    .collect::<Result<Vec<_>>>()?;
                Ok(Some(files))
            });
        } else if typing && let Some(image) = pasted_image(ctx) {
            // Keep small inline previews. Store larger screenshots directly
            // on disk without making a second full-size pixel buffer.
            if self.thread().private()
                && self.needs_disk_paste(image.pixels().len().saturating_mul(4))
            {
                self.offer_private_paste(PrivatePaste::Image(image));
            } else {
                self.accept_file(ctx, 1, move || Ok(Some(vec![from_paste(image)?])));
            }
        }
    }

    fn transact(&mut self, t: Thread, action: Operation, request: Request) -> bool {
        if self.chat_ui.files.busy() {
            self.notify(tr("Aguarde a transferência atual."));
            return false;
        }
        let Some(mesh) = self.mesh.as_ref() else {
            return false;
        };
        match mesh.attachment(request) {
            Ok(transfer) => {
                self.chat_ui.files.active = Some(Active {
                    target: t,
                    action,
                    transfer,
                });
                true
            }
            Err(_) => {
                self.notify(tr("Não foi possível iniciar a transferência."));
                false
            }
        }
    }
    pub(super) fn post_file(
        &mut self,
        slot: DraftKey,
        caption: String,
        reference: Option<model::Reference>,
    ) -> bool {
        let draft = self.drafts.get(&slot).cloned().unwrap_or_default();
        self.publish_next(slot, caption, Some(draft), reference)
    }
    fn publish_next(
        &mut self,
        slot: DraftKey,
        caption: String,
        draft: Option<String>,
        reference: Option<model::Reference>,
    ) -> bool {
        let t = slot.thread;
        let Some(to) = self.destination(t) else {
            return false;
        };
        let Some(stored) = self
            .chat_ui
            .files
            .prepared
            .get(&slot)
            .and_then(|b| b.files.front())
        else {
            return false;
        };
        let file = stored.file.clone();
        let outgoing = file.info().message(&caption);
        if !model::valid(&outgoing) {
            self.notify(tr("Encurte a legenda para enviar o anexo."));
            return false;
        }
        self.transact(
            t,
            Operation::Publish {
                slot,
                draft,
                reference,
                silent: model::contents(&outgoing).1,
            },
            Request::Publish { to, caption, file },
        )
    }
    pub(super) fn forward_file(&self, id: u64, info: &Info) -> Option<ForwardFile> {
        // Edits or revocation may have replaced the original after the
        // menu was opened. Never substitute a different attachment.
        let stored = self.chat_ui.files.find(self.thread(), id)?;
        (stored.file.info() == info).then(|| ForwardFile {
            file: stored.file.clone(),
            frames: stored.picture.as_ref().map(|p| Arc::clone(&p.frames)),
        })
    }

    pub(in crate::ui) fn poll_chat_files(&mut self, ctx: &Context) {
        self.poll_chat_audio();
        self.poll_recording(ctx);
        if let Some(job) = &self.chat_ui.files.job {
            if !job.worker.is_finished() {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            let job = self.chat_ui.files.job.take().unwrap();
            let t = job.target;
            let result = job.worker.join().ok().and_then(Result::ok);
            match result {
                Some(Work::Audio(n, audio)) => self.finish_audio(Some((n, audio))),
                None if job.audio => self.finish_audio(None),
                Some(Work::Prepare(slot, files)) => {
                    let added = files
                        .into_iter()
                        .map(|(file, preview)| Stored {
                            file,
                            picture: preview.map(|p| Picture::new(ctx, p)),
                        })
                        .collect::<Vec<_>>();
                    if added.iter().map(Stored::size).sum::<usize>()
                        > self.chat_ui.files.remaining()
                    {
                        self.notify(tr("Envie ou remova um anexo de outro rascunho."));
                        return;
                    }
                    let batch = self.chat_ui.files.prepared.entry(slot).or_default();
                    batch.selected = batch.files.len();
                    batch.files.extend(added);
                    if slot == self.draft_key() {
                        self.chat_ui.focus = true;
                    }
                }
                Some(Work::Ready(id, file, preview)) => {
                    self.chat_ui.files.insert(
                        t,
                        id,
                        Stored {
                            file,
                            picture: preview.map(|p| Picture::new(ctx, p)),
                        },
                    );
                }
                Some(Work::Kept(id, enabled)) => {
                    let marks = self.chat_ui.marks.entry(t).or_default();
                    if enabled {
                        marks.kept.insert(id);
                    } else {
                        marks.kept.remove(&id);
                        if t != self.thread()
                            || !self
                                .thread_messages()
                                .iter()
                                .any(|m| m.id == id && self.live_attachment(m))
                        {
                            self.chat_ui
                                .files
                                .ready
                                .retain(|(thread, message, _)| *thread != t || *message != id);
                            self.chat_ui.files.revision =
                                self.chat_ui.files.revision.wrapping_add(1);
                        }
                    }
                    self.chat_ui.revision = self.chat_ui.revision.wrapping_add(1);
                    self.notify(if enabled {
                        tr("Anexo guardado no histórico local.")
                    } else {
                        tr("Cópia removida do histórico local.")
                    });
                }
                Some(Work::StorageError) => self.notify(tr(
                    "Confira o espaço e o limite de 128 arquivos ou 128 MiB por servidor.",
                )),
                Some(Work::Unavailable) => {
                    self.notify(tr("Não foi possível abrir esta cópia local."))
                }
                Some(Work::PrivatePaste(audience, path)) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    if self.thread() == t
                        && self.dialog.is_none()
                        && !self.hub.open
                        && self
                            .private_file_view()
                            .is_some_and(|v| v.audience.as_ref() == Some(&audience))
                    {
                        self.private_files(Some(vec![path]), None);
                    } else {
                        self.notify(interpolate("Arquivo salvo como {}.", &[&name]));
                    }
                }
                Some(Work::PasteFailed) => {
                    self.notify(tr("Não foi possível salvar o arquivo nesta pasta."))
                }
                Some(Work::Saved(name)) => {
                    self.notify(interpolate("Arquivo salvo como {}.", &[&name]))
                }
                Some(Work::Cancelled) => {}
                None => self.notify(if job.message.is_some() {
                    tr("Não foi possível salvar o arquivo nesta pasta.")
                } else {
                    tr("Escolha um arquivo local de 1 byte a 10 MiB.")
                }),
            }
        }
        let Some(active) = self.chat_ui.files.active.as_ref() else {
            return;
        };
        let result = match active.transfer.result.try_recv() {
            Ok(result) => result,
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("Arquivo indisponível."))
            }
            Err(crossbeam_channel::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(70));
                return;
            }
        };
        let active = self.chat_ui.files.active.take().unwrap();
        let t = active.target;
        match (active.action, result) {
            (
                Operation::Publish {
                    slot,
                    draft,
                    reference,
                    silent,
                },
                Ok(ResultFile::Published(id)),
            ) => {
                if let Some(file) = self.chat_ui.files.take(slot, 0) {
                    self.chat_ui.files.insert(t, id, file);
                }
                if let Some(draft) = draft {
                    self.retire_draft(slot, &draft, reference);
                }
                if slot == self.draft_key() {
                    if !matches!(self.chat_ui.filter, model::Filter::Topic(_)) {
                        self.end_search();
                    }
                    self.scroll_to_latest();
                    self.chat_ui.focus = true;
                }
                if self.chat_ui.files.attached(slot) {
                    let mut caption = reference.map(model::Reference::header).unwrap_or_default();
                    if silent {
                        caption.push_str(model::SILENT);
                    }
                    if !self.can_send_to(t) {
                        self.sending_offline(t);
                    } else {
                        self.publish_next(slot, caption, None, reference);
                    }
                }
            }
            (Operation::Fetch(id), Ok(ResultFile::Downloaded(file))) => {
                self.chat_ui.files.job = Some(file_job(ctx, t, Some(id), move || {
                    let preview = local::preview(&file);
                    Ok(Work::Ready(id, file, preview))
                }));
            }
            (_, Err(err))
                if err.to_string()
                    == "Este contato ainda não oferece transferência de arquivos." =>
            {
                self.notify(tr(
                    "Este contato ainda não oferece transferência de arquivos.",
                ))
            }
            _ => self.notify(tr(
                "Arquivo indisponível. O autor precisa estar conectado com o arquivo.",
            )),
        }
    }
}
