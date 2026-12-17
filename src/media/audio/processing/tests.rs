use super::*;
use std::f32::consts::TAU;

fn energy(samples: &Block) -> f64 {
    samples.iter().map(|&x| f64::from(x).powi(2)).sum()
}

#[test]
fn reference_handles_partial_packets_clipping_device_switches_and_stale_data() {
    let tap = Reference::default();
    let mut block = [1.; FRAMES];
    let reader = tap.subscribe();
    assert_eq!(reader.read(&mut block), None);
    assert_eq!(block, [0.; FRAMES]);
    tap.connect(1);
    tap.push(1, &[[2., 0.]; 137]);
    assert_eq!(reader.read(&mut block), Some(1));
    assert_eq!(block, [0.; FRAMES]);
    tap.push(1, &[[0., -2.]; FRAMES]);
    reader.read(&mut block);
    assert_eq!(block[..137], [0.5; 137]);
    assert!(block[137..].iter().all(|&x| x == -0.5));
    tap.connect(2);
    tap.disconnect(1);
    tap.push(1, &[[1., 1.]; FRAMES]);
    assert_eq!(reader.read(&mut block), Some(2));
    assert_eq!(block, [0.; FRAMES]);
    tap.push(2, &[[1., 1.]; CAPACITY + 120]);
    assert_eq!(tap.0.lock().samples.len(), CAPACITY);
    tap.0.lock().updated = Some(Instant::now() - Duration::from_secs(1));
    reader.read(&mut block);
    assert_eq!(block, [0.; FRAMES]);
    tap.disconnect(2);
    assert_eq!(reader.read(&mut block), None);
}

#[test]
fn reopening_a_microphone_never_replays_muted_or_previous_device_audio() {
    let tap = Reference::default();
    tap.connect(1);
    tap.push(1, &[[0.7; 2]; FRAMES]);
    assert!(tap.0.lock().samples.is_empty());
    let old = tap.subscribe();
    tap.push(1, &[[0.8; 2]; FRAMES]);
    let new = tap.subscribe();
    let mut block = [0.; FRAMES];
    assert_eq!(new.read(&mut block), Some(1));
    assert_eq!(block, [0.; FRAMES]);
    tap.push(1, &[[0.4; 2]; FRAMES]);
    assert_eq!(old.read(&mut block), None);
    drop(old);
    assert_eq!(new.read(&mut block), Some(1));
    assert_eq!(block, [0.4; FRAMES]);
    tap.push(1, &[[0.3; 2]; FRAMES]);
    drop(new);
    assert_eq!(tap.0.lock().samples.capacity(), 0);
}

#[test]
fn echo_reduces_delayed_playback_and_leaves_independent_speech_audible() {
    let tap = Reference::default();
    tap.connect(1);
    let mut echo = Echo::default();
    let mut history = VecDeque::from(vec![0.; 2167]);
    let mut seed = 84_u32;
    let mut far = 0.;
    let (mut before, mut after, mut local, mut transmitted) = (0., 0., 0., 0.);
    for i in 0..650 {
        let mut mic = [0.; FRAMES];
        let mut speaker = [[0.; 2]; FRAMES];
        let mut near = [0.; FRAMES];
        for j in 0..FRAMES {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            far = far * 0.84 + seed as i32 as f32 / i32::MAX as f32 * 0.13;
            let sample = if i < 470 { far } else { 0. };
            speaker[j] = [sample; 2];
            history.push_back(sample);
            if i >= 475 {
                let phase = TAU * (i * FRAMES + j) as f32 / RATE as f32;
                near[j] = 0.1 * (205. * phase).sin() + 0.03 * (810. * phase).cos();
            }
            mic[j] = history.pop_front().unwrap() * 0.42 + near[j];
        }
        let input = energy(&mic);
        tap.push(1, &speaker);
        echo.apply(&mut mic, &tap, true);
        if (260..470).contains(&i) {
            before += input;
            after += energy(&mic);
        }
        if i > 540 {
            local += energy(&near);
            transmitted += energy(&mic);
        }
    }
    eprintln!(
        "echo reduction {:.1} dB, near end change {:.1} dB",
        10. * (before / after).log10(),
        10. * (transmitted / local).log10()
    );
    assert!(after < before * 0.1);
    assert!(transmitted > local * 0.25 && transmitted < local * 2.);
    tap.disconnect(1);
    let mut dry = [0.13; FRAMES];
    echo.apply(&mut dry, &tap, true);
    assert_eq!(dry, [0.13; FRAMES]);
}

#[test]
fn adaptive_gain_lifts_quiet_input_limits_peaks_and_bypasses_cleanly() {
    let mut agc = Gain::default();
    let mut quiet = 0.;
    let mut boosted = 0.;
    let mut peak = 0f32;
    for i in 0..540 {
        let mut block: Block = std::array::from_fn(|j| {
            if i >= 500 {
                return if j % 2 == 0 { 1. } else { -1. };
            }
            // Alternating voiced syllables and breaks. A continuous tone
            // is correctly classified as stationary noise by AGC2.
            let t = (i * FRAMES + j) as f32 / RATE as f32;
            let envelope = (TAU * 3.1 * t).sin().max(0.);
            let phase = TAU * 150. * t + 5.5 * (TAU * 4. * t).sin();
            0.026
                * envelope
                * (0.6 * phase.sin() + 0.25 * (3. * phase).sin() + 0.15 * (7. * phase).sin())
        });
        let input = energy(&block);
        agc.apply(&mut block, true);
        if (150..500).contains(&i) {
            quiet += input;
            boosted += energy(&block);
        }
        for x in block {
            assert!(x.is_finite());
            peak = peak.max(x.abs());
        }
    }
    eprintln!(
        "quiet gain {:.1} dB, peak {peak}",
        10. * (boosted / quiet).log10()
    );
    assert!(boosted > quiet * 1.25 && peak <= 1.);
    let mut dry = [0.4; FRAMES];
    agc.apply(&mut dry, false);
    assert_eq!(dry, [0.4; FRAMES]);
    assert!(agc.0.is_none());
}

#[test]
fn direct_mode_keeps_samples_and_never_starts_any_model() {
    let control = VoiceControl::new(Processing::DIRECT, Reference::default());
    let mut pipeline = Pipeline::new(control.clone());
    let input = std::array::from_fn(|i| (i as f32 * 0.025).sin());
    pipeline.process(&input, |out, _| assert_eq!(out, &[0.; FRAMES]));
    pipeline.process(&[0.; FRAMES], |out, _| assert_eq!(out, &input));
    assert!(pipeline.noise.is_none() && pipeline.gain.0.is_none() && pipeline.echo.apm.is_none());
    control.reference.connect(1);
    control.set(Processing::FOCUSED);
    pipeline.process(&input, |out, _| assert!(out.iter().all(|x| x.is_finite())));
    assert!(pipeline.noise.is_some() && pipeline.gain.0.is_some() && pipeline.echo.apm.is_some());
    pipeline.reset();
    control.set(Processing::DIRECT);
    pipeline.process(&input, |out, _| assert_eq!(out, &[0.; FRAMES]));
    pipeline.process(&input, |out, _| assert_eq!(out, &input));
}

fn speech() -> Vec<f32> {
    let command = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
$audio = New-Object IO.MemoryStream
try {
    $format = [System.Speech.AudioFormat.SpeechAudioFormatInfo]::new(48000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
    $voice.SetOutputToAudioStream($audio, $format)
    $voice.Speak('This is a microphone test. Can you hear my voice clearly? We are about to join a game together. I will be speaking quietly for a while. Listen to the volume of these words. Now I am much closer to the microphone.')
    $voice.SetOutputToNull()
    $audio.WriteTo([Console]::OpenStandardOutput())
} finally {
    $voice.Dispose()
    $audio.Dispose()
}
"#;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", command])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let samples = output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(|p| i16::from_le_bytes(p) as f32 / 32768.)
        .collect::<Vec<_>>();
    assert!(samples.len() > RATE * 3);
    let peak = samples.iter().map(|x| x.abs()).fold(0., f32::max);
    samples.into_iter().map(|x| x / peak).collect()
}

#[test]
#[ignore = "Uses Windows offline speech synthesis. No audio device is opened."]
fn speech_gain_is_adaptive() {
    let samples = speech();
    let measure = |level: f32| {
        let mut gain = Gain::default();
        let (mut before, mut after) = (0., 0.);
        for raw in samples.as_chunks::<FRAMES>().0 {
            let mut block = raw.map(|x| x * level);
            before += energy(&block);
            gain.apply(&mut block, true);
            assert!(block.iter().all(|s| s.is_finite() && s.abs() <= 1.));
            after += energy(&block);
        }
        10. * (after / before).log10()
    };
    let quiet = measure(0.055);
    let loud = measure(0.98);
    eprintln!("speech boost: quiet {quiet:.1} dB, loud {loud:.1} dB");
    assert!(quiet > loud + 2.);
}

#[test]
#[ignore = "Uses Windows offline speech synthesis and the packaged noise model."]
fn profiles_handle_speech_at_different_levels_and_speaker_delays() {
    let source = speech();
    let words = source.as_chunks::<FRAMES>().0;
    // Model two microphone sensitivities and two speaker paths. First
    // listen to remote speech alone, then speak into a quiet headset.
    for (level, delay) in [(0.07, 1577), (0.51, 4173)] {
        let levels = |settings| {
            let reference = Reference::default();
            reference.connect(1);
            let control = VoiceControl::new(settings, reference.clone());
            let mut pipeline = Pipeline::new(control);
            let mut room = VecDeque::from(vec![0.; delay]);
            let mut power = [0.; 2];
            let start = Instant::now();
            for (phase, result) in power.iter_mut().enumerate() {
                for (index, word) in words.iter().enumerate() {
                    let far = word.map(|s| if phase == 0 { s * 0.56 } else { 0. });
                    let input = std::array::from_fn(|j| {
                        room.push_back(far[j]);
                        let echo = room.pop_front().unwrap() * 0.42;
                        if phase == 0 { echo } else { word[j] * level }
                    });
                    reference.push(1, &far.map(|s| [s; 2]));
                    pipeline.process(&input, |out, _| {
                        assert!(out.iter().all(|s| s.is_finite()));
                        if index >= 150 {
                            *result += out.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
                        }
                    });
                }
            }
            eprintln!(
                "level {level}, delay {delay}, {settings:?}: {:?} for {} frames",
                start.elapsed(),
                words.len() * 2
            );
            power
        };
        let direct = levels(Processing::DIRECT);
        let custom = levels(Processing {
            echo: true,
            ..Processing::DIRECT
        });
        let focused = levels(Processing::FOCUSED);
        for [echo, voice] in [custom, focused] {
            let reduction = 10. * (direct[0] / echo).log10();
            let gain = 10. * (voice / direct[1]).log10();
            eprintln!("echo reduction {reduction:.1} dB, voice change {gain:.1} dB");
            assert!(reduction > 6. && gain > -8. && gain < 20.);
        }
    }
}
