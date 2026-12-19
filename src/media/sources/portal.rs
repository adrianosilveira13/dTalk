//! Ask the compositor before advertising a stream. A grant lives for one
//! broadcast, including encoder restarts, and never contains a restore token.
use super::Target;
use anyhow::{Context, Result, ensure};
use ashpd::desktop::{
    PersistMode, Session,
    screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
};
use futures_util::StreamExt;
use std::{os::fd::OwnedFd, sync::mpsc, time::Duration};
use tokio::sync::{mpsc as channel, oneshot};

#[derive(Clone)]
pub struct Grant {
    pub(crate) node: u32,
    pub(crate) serial: Option<u64>,
    pub(crate) target: Target,
    /// Logical dimensions, if supplied by the compositor.
    pub size: Option<(i32, i32)>,
    request: channel::Sender<mpsc::Sender<Result<OwnedFd>>>,
}

impl Grant {
    pub fn closed(&self) -> bool {
        self.request.is_closed()
    }

    pub(crate) fn remote(&self) -> Result<OwnedFd> {
        let (tx, rx) = mpsc::channel();
        self.request
            .try_send(tx)
            .map_err(|_| anyhow::anyhow!("O compartilhamento de tela foi encerrado."))?;
        rx.recv_timeout(Duration::from_secs(4))
            .context("O portal não respondeu.")?
    }
}

pub struct Selection {
    ready: oneshot::Receiver<Result<Grant>>,
}

impl Selection {
    pub fn start(target: Target, cursor: bool) -> Result<Self> {
        let (mut tx, ready) = oneshot::channel();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("manga-portal".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let start = async {
                        // Each portal worker owns its D-Bus connection. A cached connection
                        // would outlive the Tokio runtime driving it after the first request.
                        let connection = ashpd::zbus::Connection::session().await?;
                        let portal = Screencast::with_connection(connection).await?;
                        let session = portal.create_session(Default::default()).await?;
                        Ok::<_, ashpd::Error>((portal, session))
                    };
                    let (portal, session) = match start.await {
                        Ok(pair) => pair,
                        Err(e) => {
                            let _ =
                                tx.send(Err(e).context("Portal de captura de tela indisponível."));
                            return;
                        }
                    };
                    let mut closed = match session.receive_closed().await {
                        Ok(stream) => stream,
                        Err(e) => {
                            let _ =
                                tx.send(Err(e).context("Falha ao acompanhar a captura de tela."));
                            let _ = session.close().await;
                            return;
                        }
                    };
                    let chosen = tokio::select! {
                        _ = tx.closed() => None,
                        _ = closed.next() => return,
                        result = select(&portal, &session, target, cursor) => Some(result),
                    };
                    if let Some(result) = chosen {
                        let (request, mut next) = channel::channel(1);
                        let grant = result.map(|stream| Grant {
                            node: stream.node,
                            serial: stream.serial,
                            size: stream.size,
                            target,
                            request,
                        });
                        if tx.send(grant).is_ok() {
                            // Closing a session from Plasma must also stop the separately
                            // captured audio, even if an encoder is still draining video.
                            tokio::select! {
                                _ = closed.next() => return,
                                _ = async {
                                    while let Some(out) = next.recv().await {
                                        // Each encoder needs a fresh PipeWire socket.
                                        let fd = portal
                                            .open_pipe_wire_remote(&session, Default::default())
                                            .await
                                            .context("Não foi possível abrir o vídeo do PipeWire.");
                                        let _ = out.send(fd);
                                    }
                                } => ()
                            }
                        }
                    }
                    let _ = session.close().await;
                });
            })?;
        Ok(Self { ready })
    }

    pub fn poll(&mut self) -> Option<Result<Grant>> {
        match self.ready.try_recv() {
            Ok(result) => Some(result),
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(_) => Some(Err(anyhow::anyhow!("Seleção de tela interrompida."))),
        }
    }
}

struct SelectedStream {
    node: u32,
    serial: Option<u64>,
    size: Option<(i32, i32)>,
}

async fn select(
    portal: &Screencast,
    session: &Session<Screencast>,
    target: Target,
    cursor: bool,
) -> Result<SelectedStream> {
    let source = match target {
        Target::Monitor { .. } => SourceType::MONITOR,
        Target::Window { .. } => SourceType::WINDOW,
        Target::Demo => anyhow::bail!("O teste não usa a tela."),
    };
    let mode = if cursor {
        CursorMode::EMBEDDED
    } else {
        CursorMode::HIDDEN
    };
    let options = SelectSourcesOptions::default()
        .set_sources(source)
        .set_multiple(false)
        .set_cursor_mode(mode)
        .set_persist_mode(PersistMode::DoNot);
    portal.select_sources(session, options).await?.response()?;
    let result = portal
        .start(session, None, Default::default())
        .await?
        .response()
        .context("O compartilhamento foi cancelado ou não foi autorizado.")?;
    let stream = result
        .streams()
        .first()
        .context("O portal não retornou uma fonte de vídeo.")?;
    ensure!(
        result.streams().len() == 1 && stream.source_type().is_none_or(|chosen| chosen == source),
        "Escolha apenas uma fonte do tipo indicado."
    );
    Ok(SelectedStream {
        node: stream.pipe_wire_node_id(),
        serial: stream.pipewire_serial(),
        size: stream.size().filter(|&(w, h)| w > 0 && h > 0),
    })
}
