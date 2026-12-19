use super::{MAX_AUDIO, MAX_FRAME, check_size};
use crate::policy::Route;
use anyhow::{Context, Result, ensure};
use crossbeam_channel::Sender;
use iroh::PublicKey;
use std::{
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

pub(crate) enum Event {
    Ready(Route),
    Unavailable(&'static str),
    Opened(Pipe),
    Packet {
        id: u64,
        bytes: Vec<u8>,
        _budget: OwnedSemaphorePermit,
    },
    Path {
        id: u64,
        relay: bool,
        sent: u64,
        lost: u64,
    },
    Gone {
        id: u64,
    },
    DialFailed(PublicKey),
}

const AUDIO_DEPTH: usize = 16;
const VOICE_BYTES: usize = MAX_AUDIO * (AUDIO_DEPTH + 1);
const CONTROL_BYTES: usize = MAX_FRAME / 2 - VOICE_BYTES;
pub(super) const INBOX_EVENTS: usize = 768;

pub(crate) struct Pipe {
    pub id: u64,
    pub peer: PublicKey,
    pub outgoing: bool,
    pub observed_ip: Option<Ipv4Addr>,
    control: mpsc::Sender<Outbound>,
    audio: mpsc::Sender<Outbound>,
    video: mpsc::Sender<Outbound>,
    budgets: [Arc<Semaphore>; 3],
}
impl Pipe {
    /// Optional file transfers can wait for a later tick. Leave headroom
    /// for chat, calls and control messages even when a reader is slow.
    pub fn bulk_ready(&self) -> bool {
        self.audio.capacity() >= AUDIO_DEPTH - 1
            && self.control.capacity() > self.control.max_capacity() / 2
            && self.budgets[0].available_permits() >= CONTROL_BYTES - 64 * 1024
    }
    pub fn offer(&self, bytes: Arc<[u8]>) -> bool {
        if check_size(bytes.len(), bytes.first().copied()).is_err() {
            return false;
        }
        let queue = match bytes[0] {
            0 => &self.control,
            1 => &self.audio,
            _ => &self.video,
        };
        let Ok(permit) = self.budgets[usize::from(bytes[0])]
            .clone()
            .try_acquire_many_owned(bytes.len() as u32)
        else {
            return false;
        };
        queue
            .try_send(Outbound {
                bytes,
                _budget: permit,
            })
            .is_ok()
    }
    pub fn closed(&self) -> bool {
        self.control.is_closed()
    }
}

pub(super) struct Outbound {
    pub bytes: Arc<[u8]>,
    _budget: OwnedSemaphorePermit,
}

pub(super) struct Lanes {
    pub control: mpsc::Receiver<Outbound>,
    pub audio: mpsc::Receiver<Outbound>,
    pub video: mpsc::Receiver<Outbound>,
}

impl Lanes {
    pub async fn next(&mut self) -> Result<Outbound> {
        tokio::select! {
            biased;
            value=self.audio.recv()=>value,
            value=self.control.recv()=>value,
            value=self.video.recv()=>value,
        }
        .context("Link closed")
    }
}

#[derive(Clone)]
pub(super) struct Sink {
    tx: Sender<Event>,
    budgets: [Arc<Semaphore>; 3],
    pub(super) dropped: Arc<AtomicU64>,
}

impl Sink {
    pub fn new(tx: Sender<Event>) -> Self {
        let voice = INBOX_EVENTS * MAX_AUDIO;
        Self {
            tx,
            budgets: [MAX_FRAME * 2 - voice, voice, MAX_FRAME * 8]
                .map(|n| Arc::new(Semaphore::new(n))),
            dropped: Arc::default(),
        }
    }
    pub fn emit(&self, event: Event) -> Result<()> {
        ensure!(self.tx.try_send(event).is_ok(), "Network queue full");
        Ok(())
    }
    pub fn packet(&self, id: u64, bytes: Vec<u8>) -> Result<()> {
        check_size(bytes.len(), bytes.first().copied())?;
        let tag = bytes[0];
        // Reliable control cannot skip a message. Media can recover from a
        // gap. Leave room for control and speech even with tiny video frames.
        let queued = self.tx.len();
        if (tag == 2 && queued >= INBOX_EVENTS * 3 / 4) || (tag == 1 && queued >= INBOX_EVENTS - 64)
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        let permit = match self.budgets[usize::from(tag)]
            .clone()
            .try_acquire_many_owned(bytes.len() as u32)
        {
            Ok(permit) => permit,
            Err(_) if tag != 0 => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        self.emit(Event::Packet {
            id,
            bytes,
            _budget: permit,
        })
    }
    pub fn open(
        &self,
        id: u64,
        peer: PublicKey,
        outgoing: bool,
        observed_ip: Option<Ipv4Addr>,
    ) -> Result<Lanes> {
        let (control, c) = mpsc::channel(96);
        let (audio, a) = mpsc::channel(AUDIO_DEPTH);
        let (video, v) = mpsc::channel(4);
        // Keep the previous per-link cap. Neither two large keyframes nor a
        // full history queue can consume the audio allowance. Include the
        // block in the writer as well as all the blocks in its channel.
        let budgets =
            [CONTROL_BYTES, VOICE_BYTES, MAX_FRAME * 2].map(|n| Arc::new(Semaphore::new(n)));
        let pipe = Pipe {
            id,
            peer,
            outgoing,
            observed_ip,
            control,
            audio,
            video,
            budgets,
        };
        self.emit(Event::Opened(pipe))?;
        Ok(Lanes {
            control: c,
            audio: a,
            video: v,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::MAX_CONTROL;

    #[test]
    fn file_transfers_yield_to_pending_voice_and_control() -> Result<()> {
        let (tx, rx) = crossbeam_channel::bounded(4);
        let sink = Sink::new(tx);
        let mut lanes = sink.open(1, iroh::SecretKey::generate().public(), true, None)?;
        let Event::Opened(pipe) = rx.recv()? else {
            anyhow::bail!("Missing pipe");
        };
        assert!(pipe.bulk_ready());
        assert!(pipe.offer(vec![1; MAX_AUDIO].into()));
        assert!(pipe.offer(vec![1; MAX_AUDIO].into()));
        assert!(!pipe.bulk_ready());
        drop(lanes.audio.try_recv()?);
        assert!(pipe.bulk_ready());
        assert!(pipe.offer(vec![0; MAX_CONTROL].into()));
        let writing = lanes.control.try_recv()?;
        assert!(!pipe.bulk_ready());
        assert!(pipe.offer(vec![0; MAX_CONTROL].into()));
        drop(writing);
        drop(lanes.control.try_recv()?);
        assert!(pipe.bulk_ready());
        Ok(())
    }

    #[test]
    fn saturated_video_receive_queue_keeps_the_link_usable() -> Result<()> {
        let (tx, rx) = crossbeam_channel::bounded(INBOX_EVENTS);
        let sink = Sink::new(tx);
        // Exercise both the byte limit and the number of pending messages.
        for (frames, size) in [(11, MAX_FRAME), (800, 32)] {
            for _ in 0..frames {
                sink.packet(1, vec![2; size])?;
            }
            sink.packet(2, vec![1; MAX_AUDIO])?;
            sink.packet(1, vec![0; MAX_CONTROL])?;
            let mut delivered = [0; 3];
            for event in rx.try_iter() {
                if let Event::Packet { bytes, .. } = event {
                    delivered[usize::from(bytes[0])] += 1;
                }
            }
            assert_eq!(&delivered[..2], &[1, 1]);
            assert!(delivered[2] > 0 && delivered[2] < frames);
            assert_eq!(
                sink.dropped.swap(0, Ordering::Relaxed),
                frames - delivered[2]
            );
            sink.packet(1, vec![2; MAX_FRAME])?;
            assert!(matches!(rx.try_recv(), Ok(Event::Packet { .. })));
        }
        Ok(())
    }

    #[tokio::test]
    async fn queued_video_cannot_block_outgoing_voice_or_control() -> Result<()> {
        let (tx, rx) = crossbeam_channel::bounded(4);
        let sink = Sink::new(tx);
        let mut lanes = sink.open(1, iroh::SecretKey::generate().public(), true, None)?;
        let Event::Opened(pipe) = rx.recv()? else {
            anyhow::bail!("Missing pipe");
        };
        let v: Arc<[u8]> = vec![2; MAX_FRAME].into();
        assert!(pipe.offer(v.clone()));
        assert!(pipe.offer(v.clone()));
        // Try to consume the remaining non-video capacity with one more frame.
        let extra = pipe.offer(vec![2; MAX_FRAME / 2].into());
        let voice: Arc<[u8]> = vec![1; MAX_AUDIO].into();
        let control: Arc<[u8]> = vec![0; MAX_CONTROL].into();
        assert!(pipe.offer(voice.clone()), "Voice cannot get a slot");
        assert!(pipe.offer(control.clone()), "Control cannot get a slot");
        assert!(!extra, "Video must leave capacity for the other lanes");
        assert_eq!(lanes.next().await?.bytes, voice);
        assert_eq!(lanes.next().await?.bytes, control);
        assert_eq!(lanes.next().await?.bytes, v);
        assert!(pipe.offer(v));
        Ok(())
    }
}
