//! Loopback only. Feed synthetic input to the actual microphone pipeline
//! and measure the decoded Opus signal on another device in the same room.
use super::*;
use crate::media::call_test_utils::{command, converge, create, invite, profile};
use peer_rooms::{Channel, Device, Ephemeral, Policy, model::*};
use std::time::{Duration, Instant};

#[test]
#[ignore = "Runs two isolated peers and switches the live filter. No hardware capture."]
fn isolation_changes_the_received_voice_without_rejoining() -> Result<()> {
    // Concentrate the noise in the lower frequencies like a desk fan.
    // This runs both with the packaged model and the RNNoise fallback.
    transmit(0.9)
}

#[test]
#[ignore = "Requires the packaged DeepFilterNet3 model. No hardware capture."]
fn packaged_model_reduces_broadband_white_noise_after_opus() -> Result<()> {
    // Full-band white noise is a harder case for the smaller fallback.
    transmit(0.)
}

fn transmit(smoothing: f32) -> Result<()> {
    let channel = Channel::new("Talk", Kind::Voice, 0);
    let room = channel.id;
    let host = create(Policy::Isolated, vec![channel])?.start(Ephemeral)?;
    let other = Device::join(invite(&host, room, true)?, profile(1))?.start(Ephemeral)?;
    let pair = [host, other];
    converge(&pair, false, 10)?;
    for node in &pair {
        command(node, Client::Join { room })?;
    }
    converge(&pair, true, 10)?;
    command(
        &pair[0],
        Client::Status {
            room,
            mic: true,
            deaf: false,
        },
    )?;
    let enabled = VoiceControl::new(Processing::DIRECT, Reference::default());
    let mut frames = Blocks::new(Some(enabled.clone()));
    let mut packets = Packets::new(0);
    let mut energy = [0_f64; 3];
    for (phase, isolate) in [false, true, false].into_iter().enumerate() {
        enabled.set(Processing {
            isolation: isolate,
            ..Processing::DIRECT
        });
        let mut seed = 1_u32;
        let mut sample = 0_f32;
        let start = Instant::now();
        let mut received = 0;
        for i in 0..170 {
            let input = std::array::from_fn::<_, FRAMES, _>(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let white = seed as i32 as f32 / i32::MAX as f32 * 0.1;
                sample = smoothing * sample + (1. - smoothing) * white;
                sample.to_le_bytes()
            });
            frames.feed(input.as_flattened(), Default::default(), |block, _| {
                if let Some(packet) = packets.encode(block) {
                    pair[0].tx.send(Packet::Audio(packet)).unwrap();
                }
            });
            let next = start + Duration::from_millis((i + 1) * 10);
            thread::sleep(next.saturating_duration_since(Instant::now()));
            for packet in pair[1].rx.try_iter() {
                if let Packet::Audio(audio) = packet {
                    ensure!(audio.stream == 0 && audio.data.len() == 2 * FRAMES);
                    // Exclude warm-up, the transition and in-flight frames.
                    if i >= 70 {
                        received += 1;
                        for s in audio.data.as_chunks::<2>().0 {
                            energy[phase] += f64::from(i16::from_le_bytes(*s)).powi(2);
                        }
                    }
                }
            }
        }
        // The transmitter may suppress long runs of digital silence.
        if !isolate {
            ensure!(received >= 80 && energy[phase] > 0.);
        }
        let view = pair[1].control.view();
        ensure!(view.gauges.voice == 2 && view.totals.reconnects == 0);
    }
    for node in pair {
        node.control.shutdown();
    }
    println!("Received noise energy (off, on, off) {energy:?}");
    ensure!(energy[1] < 0.25 * energy[0].min(energy[2]));
    Ok(())
}
