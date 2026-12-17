//! Start FFmpeg off the audio and control path. Never restart a healthy
//! decoder just because starting it took longer than one media queue.
use crate::{
    core::{Broadcast, Id, Quality, Video},
    media::video::{Decoder, Latest, Wake},
};
use anyhow::{Context, Result, bail, ensure};
use crossbeam_channel::{Receiver, TryRecvError, bounded};
use std::{path::PathBuf, sync::atomic::Ordering, thread};

/// A stream number is only meaningful for its publisher in its channel.
/// Changing audio availability alone does not invalidate the video decoder.
pub(super) fn source(room: Id, live: Option<&Broadcast>) -> Option<(Id, Id, u64, Quality)> {
    live.map(|l| (room, l.user, l.stream, l.quality))
}

const START_FRAMES: usize = 10;
const START_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct Backlog {
    frames: Vec<Video>,
    bytes: usize,
    synced: bool,
}

impl Backlog {
    // A gap invalidates all dependent frames until the next IDR. Never
    // deliver a stale partial sequence to a new decoder on slow machines.
    fn accept(&mut self, frame: Video, output: Option<&Decoder>) {
        if frame.key {
            self.frames.clear();
            self.bytes = 0;
            self.synced = true;
        }
        if !self.synced {
            return;
        }
        if let Some(decoder) = output {
            self.synced = decoder.push(frame);
            return;
        }
        self.bytes += frame.init.len() + frame.frame.len();
        if self.frames.len() == START_FRAMES || self.bytes > START_BYTES {
            self.frames.clear();
            self.bytes = 0;
            self.synced = false;
        } else {
            self.frames.push(frame);
        }
    }

    fn drain(&mut self, mut send: impl FnMut(Video) -> bool) {
        self.bytes = 0;
        for frame in self.frames.drain(..) {
            if !send(frame) {
                self.synced = false;
                break;
            }
        }
    }
}

pub(super) struct Player {
    opening: Receiver<Result<Decoder>>,
    active: Option<Decoder>,
    queue: Backlog,
}

impl Player {
    pub(super) fn start(
        path: PathBuf,
        quality: Quality,
        preview: bool,
        latest: Latest,
        wake: Wake,
    ) -> Result<Self> {
        let (tx, opening) = bounded(1);
        thread::Builder::new()
            .name("fluxo-decoder".into())
            .spawn(move || {
                // Dropping the player cancels the delivery. A late result is
                // dropped with its process guard and never sees another stream.
                let _ = tx.send(Decoder::new(&path, quality, preview, latest, wake));
            })?;
        Ok(Self {
            opening,
            active: None,
            queue: Backlog::default(),
        })
    }

    fn ready(&mut self) -> Result<()> {
        if self.active.is_none() {
            match self.opening.try_recv() {
                Ok(result) => {
                    let decoder = result.context("Não foi possível abrir o decodificador.")?;
                    self.queue.drain(|frame| decoder.push(frame));
                    self.active = Some(decoder);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => bail!("Inicialização do vídeo interrompida."),
            }
        }
        Ok(())
    }

    pub(super) fn check(&mut self) -> Result<()> {
        self.ready()?;
        ensure!(
            !self.active.as_mut().is_some_and(Decoder::exited),
            "Decodificação interrompida. Reconecte a transmissão."
        );
        Ok(())
    }

    pub(super) fn push(&mut self, frame: Video) -> Result<()> {
        self.ready()?;
        self.queue.accept(frame, self.active.as_ref());
        Ok(())
    }

    pub(super) fn count(&self) -> u64 {
        self.active
            .as_ref()
            .map_or(0, |d| d.count.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reused_stream_number_does_not_keep_the_old_decoder() {
        let mut live = Broadcast {
            user: 7,
            stream: 123,
            quality: Quality::default(),
            audio: false,
            demo: true,
            since: 10,
        };
        let first = source(2, Some(&live));
        live.audio = true;
        assert_eq!(first, source(2, Some(&live)));
        assert_ne!(first, source(3, Some(&live)));
        assert_ne!(first, source(2, None));
        live.user = 9;
        assert_ne!(first, source(2, Some(&live)));
        live.user = 7;
        live.quality.height = 720;
        assert_ne!(first, source(2, Some(&live)));
    }

    fn sample(key: bool, number: u8, len: usize) -> Video {
        Video {
            key,
            stream: 1,
            init: vec![].into(),
            frame: vec![number; len].into(),
        }
    }

    fn collect(queue: &mut Backlog) -> Vec<u8> {
        let mut seen = Vec::new();
        queue.drain(|frame| {
            seen.push(frame.frame[0]);
            true
        });
        seen
    }

    #[test]
    fn keep_only_the_latest_decodable_sequence_while_starting() {
        let mut q = Backlog::default();
        for i in 0..9 {
            q.accept(sample(i == 1 || i == 5, i, 24), None);
        }
        assert_eq!(collect(&mut q), [5, 6, 7, 8]);
        assert_eq!(q.bytes, 0);
        assert!(q.synced);
    }

    #[test]
    fn slow_start_and_backpressure_wait_for_the_next_keyframe() {
        let mut q = Backlog::default();
        for i in 0..60 {
            q.accept(sample(i == 0, i, 24), None);
            assert!(q.frames.len() <= START_FRAMES);
        }
        assert!(collect(&mut q).is_empty());
        assert!(!q.synced);
        q.accept(sample(true, 60, 128), None);
        q.accept(sample(false, 61, 24), None);
        q.drain(|_| false);
        q.accept(sample(false, 62, 24), None);
        assert!(collect(&mut q).is_empty());
        q.accept(sample(true, 120, 128), None);
        q.accept(sample(false, 121, 24), None);
        assert_eq!(collect(&mut q), [120, 121]);
        assert!(q.synced);
    }

    #[test]
    fn large_gops_are_bounded_in_bytes_even_before_the_frame_limit() {
        let mut q = Backlog::default();
        q.accept(sample(true, 0, START_BYTES / 2), None);
        q.accept(sample(false, 1, START_BYTES / 2), None);
        assert_eq!(q.bytes, START_BYTES);
        q.accept(sample(false, 2, 1), None);
        assert!(!q.synced && q.frames.is_empty() && q.bytes == 0);
    }
}
