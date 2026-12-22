//! Loopback peer for examples/python/media.py. The only media is a synthetic
//! tone and a single video keyframe supplied by the client over an authenticated
//! loopback session. No device capture or playback is involved.
mod common;
use anyhow::{Result, bail, ensure};
use peer_rooms::{Node, flv, model::*};
use std::time::Duration;

fn send(node: &Node, command: impl Into<Packet<Client>>) -> Result<()> {
    ensure!(
        node.tx.try_send(command.into()).is_ok(),
        "Server unavailable"
    );
    Ok(())
}

fn main() -> Result<()> {
    let (host, room, started) = common::launch(Kind::Voice, peer_rooms::Ephemeral)?;
    send(&host, Client::Join { room })?;
    send(
        &host,
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;

    // Use state transitions for synchronization. There are no timing assumptions
    // about the relative priority of voice, control and video.
    let mut tone = None;
    let mut picture = None;
    let mut requested_stop = false;
    let mut echo = None;
    let mut replied = false;
    while started.elapsed() < common::TIMEOUT {
        let Ok(item) = host.rx.recv_timeout(Duration::from_millis(100)) else {
            continue;
        };
        match item {
            Packet::Audio(audio) => {
                ensure!(audio.stream == 0 && audio.data.len() == 960 && audio.user > 1);
                ensure!(audio.data.iter().any(|&byte| byte != 0), "Silent test tone");
                ensure!(tone.is_none() && !requested_stop);
                tone = Some(Audio::pcm(0, 0, audio.data));
            }
            Packet::Video(video) => {
                ensure!(video.key && flv::valid(&video) && video.stream != 0);
                ensure!(picture.is_none() && !requested_stop);
                picture = Some(video);
            }
            Packet::Control(Server::State { rooms, .. }) => {
                let Some(shared) = rooms.iter().find(|r| r.id == room) else {
                    bail!("Missing voice channel");
                };
                let Some(guest) = shared.members.iter().find(|p| !p.host) else {
                    continue;
                };
                if !requested_stop {
                    if shared.watching.is_none()
                        && let Some(b) = shared.broadcast(guest.id)
                    {
                        send(
                            &host,
                            Client::SelectScreen {
                                room,
                                screen: Some(b.screen()),
                            },
                        )?;
                    }
                    continue;
                }
                if echo.is_none() && shared.broadcasts.is_empty() {
                    let stream = loop {
                        let candidate = getrandom::u64()?;
                        if candidate != 0 && candidate != picture.as_ref().unwrap().stream {
                            break candidate;
                        }
                    };
                    send(
                        &host,
                        Client::Start {
                            room,
                            replace: None,
                            quality: Quality {
                                height: 720,
                                fps: 30,
                            },
                            audio: false,
                            demo: true,
                            stream,
                        },
                    )?;
                    echo = Some(stream);
                } else if let Some(stream) = echo
                    && shared
                        .broadcast(1)
                        .is_some_and(|live| live.user == 1 && live.stream == stream)
                {
                    if !replied && !guest.mic && guest.watching {
                        // The guest mutes its test generator after accepting our plan.
                        let mut video = picture.take().unwrap();
                        video.stream = stream;
                        send(&host, Packet::Audio(tone.take().unwrap()))?;
                        send(&host, Packet::Video(video))?;
                        replied = true;
                    } else if replied && !guest.watching {
                        host.control.shutdown();
                        return Ok(());
                    }
                }
            }
            Packet::Control(Server::Denied { .. } | Server::OffAir { .. } | Server::Ending) => {
                bail!("Media session interrupted");
            }
            _ => {}
        }
        if !requested_stop
            && tone.is_some()
            && let Some(frame) = &picture
        {
            send(
                &host,
                Client::Stop {
                    stream: frame.stream,
                },
            )?;
            requested_stop = true;
        }
    }
    bail!("No complete audio/video round trip")
}
