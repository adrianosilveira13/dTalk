# Internet transport laboratory

Exercise the draft 2 Rust engine with real QUIC, an Iroh relay running in the test, synthetic Opus and optional H.264. Everything runs on one Linux host. No public relay or endpoint lookup is needed during a trial. The simulated networks are useful for reproducing problems. They cannot predict a particular home router, provider, game or public relay's capacity.

## Run

Use an ordinary account on a Linux system with unprivileged user, network, PID and mount namespaces. The kernel needs veth, IPv4 forwarding, nftables with NAT and the netem queue discipline. The command line tools come from iproute2, util-linux and nftables. Use Python 3.10 or later and the Rust toolchain from the SDK. The test crate is a separate workspace so that the relay server and certificate generator stay out of the client. Cargo can download dependencies on the first build.

Run these commands from the top of the SDK or dTalk repository.

```sh
cargo build --locked --manifest-path tests/network-lab/Cargo.toml --target-dir target
python3 -B tests/network-lab/lab.py
```

To include a video, generate a three-second sample with FFmpeg and libx264. Use an unused file name. The test reads at most 180 frames and repeats them at 60 FPS. Use synthetic content only.

```sh
ffmpeg -n -f lavfi -i testsrc2=size=1920x1080:rate=60 -frames:v 180 -an \
  -pix_fmt yuv420p -c:v libx264 -threads 4 -preset veryfast -tune zerolatency \
  -g 60 -keyint_min 60 -sc_threshold 0 -b:v 12M -maxrate 16M -bufsize 8M \
  -flvflags no_duration_filesize -f flv network-test.flv
python3 -B tests/network-lab/lab.py --video network-test.flv
python3 -B tests/network-lab/lab.py --mode switch --delay-ms 30 --video network-test.flv
```

To test a specific Linux [room-relay](../../mesh/relay/README.md) binary with the same scenarios, use the optional `--operator` argument. Supply only a trusted executable. For example, build the operator from this checkout or substitute the extracted static executable from the operator archive.

```sh
cargo build --locked --release --manifest-path mesh/relay/Cargo.toml --target-dir target
python3 -B tests/network-lab/lab.py --operator target/release/room-relay --video network-test.flv
```

Each trial initializes and checks a new temporary network, starts that operator in the isolated namespace with a 160 Mbit/s limit per connection, and passes its credential to the clients through private pipes. The driver removes its state on normal exit. The default built-in test relay uses a fresh trust root without a bearer credential.

The script refuses to run as root. It re-executes in a new namespace with loopback only and checks isolation before enabling forwarding. There is no attachment to an existing network. Each simulated home, router and carrier also has its own namespace. The ephemeral TLS certificate and invitation travel through subprocess pipes. The clients keep state and metric observations in memory and never open real capture devices. The process tree ends with the trial.

If `unshare` is denied, use a disposable Linux VM with the required features. Do not remove the isolation check or run the component commands against a workstation's network. `python3 -B tests/network-lab/topology.py` tests namespace setup by itself.

## Topology

All three homes have the same LAN addresses. Each client sits behind a stateful home router and a carrier router. Both use source NAT. Each carrier has its own simulated public address.

```text
192.168.1.2 → 192.168.1.1 → 100.64.N.2 → 100.64.N.1 → 192.0.2.X
                                                             ↕
                                               test Internet and relay
```

The simulated Internet hosts the private HTTPS relay at `192.0.2.1:8443` and QUIC address discovery at UDP port 7842. Test clients trust only this relay and the certificate generated for this run. Each direction between a carrier and the simulated Internet adds `--delay-ms`, default 8 ms. Allow approximately four legs per inter-home round trip. The delay setting accepts 1 through 100 ms per leg.

## Scenarios

Choose `--mode`. The default `all` runs the five routing trials below. Each trial starts a new relay and fresh clients. The upload and impaired-path tests require separate commands. Every trial requires three members in voice and matching route observations. A guest starts a microphone tone and optional video. The driver terminates the owner's process without a leave message. Both guests must keep the same channel and agree on a different coordinator. The viewer must receive the publisher's new signed chat message and media.

| Mode | Fault | Additional assertions |
| --- | --- | --- |
| `direct` | Two levels of NAT per home, ordinary port allocation | Each pair selects a direct path. Inter-home UDP carries most sample bytes. |
| `relay` | Drop forwarded UDP between homes before enrollment | Both surviving endpoints use the relay. No direct UDP crosses the gate. |
| `switch` | Block forwarded UDP during active media, then restore it | Direct → relay → direct without another connection or coordinator change. Compare the viewer's opt-in report with the observed interruption. |
| `offline` | Stop the relay after the direct paths are up, then stop the owner | The direct path stays selected and carries media and chat. The experiment makes no claim about fresh dials. |
| `random` | Allocate random public ports independently per flow at every carrier | Direct probes cross the gate, yet application traffic uses the relay. Randomized ports make the route expectation probabilistic. |

Run `python3 -B tests/network-lab/lab.py --mode relay-only` separately to check the privacy setting. All three peers require a relay while the firewall permits inter-home UDP. After the owner leaves and the two guests exchange chat and media, the driver terminates the relay. Both peers must keep their preference, report the outage and remain alone. Packet counters cover enrollment through the final retry interval. A single inter-home packet or UDP address-discovery probe fails this trial.

## Forwarding during a call

```sh
python3 -B tests/network-lab/lab.py --mode forwarding --video network-test.flv
```

This separate trial keeps the owner connected as a watching helper. It runs a 1080p60 H.264 stream, synthetic Opus voice and a small UDP echo workload at 60 Hz on the helper's path. The UDP workload simulates game input and responses. The helper starts with an estimated 40 Mbps and the default 50% ceiling. The estimate stays constant while `tc netem` limits its real upstream queue to 7 Mbps with 85 ms of extra delay.

The driver checks that forwarding backs off and pauses, that voice and direct video continue during the pause, and that the helper resumes gradually without reconnecting. It prints the median UDP round-trip time before, during and after the impairment, plus voice and frame counts during the pause. The observed traffic and timings apply to this isolated simulation.

## Constrained upload

After the initial tests with `network-test.flv`, create a second rendition and run both of the following trials. These require the Linux token bucket filter and `tc`. Only `limited` needs the second file.

```sh
ffmpeg -n -f lavfi -i testsrc2=size=1280x720:rate=30 -frames:v 90 -an \
  -pix_fmt yuv420p -c:v libx264 -threads 4 -preset veryfast -tune zerolatency \
  -g 30 -keyint_min 30 -sc_threshold 0 -b:v 750k -maxrate 750k -bufsize 187k \
  -flvflags no_duration_filesize -f flv reduced.flv
python3 -B tests/network-lab/lab.py --mode fixed --video network-test.flv --seconds 20
python3 -B tests/network-lab/lab.py --mode limited --video network-test.flv \
  --reduced-video reduced.flv --seconds 20
```

The publisher starts at 1080p60. Once the owner has exited and two guests have exchanged chat, the test limits the publisher's egress to 2 Mbit/s, including voice and transport traffic. Both clients stay on the direct path. The publisher polls for queue pressure. The `fixed` control keeps the first rendition. In `limited` the publisher replaces it with the 720p30, 750 kbit/s sample on the first recommendation. The replacement has a new stream ID. It tests the recommendation and signaling with prerecorded video. A live encoder can choose a different bitrate according to `lower_target`.

Compare `Uplink` across the two runs. Measurements begin at least 15 seconds after the rate limit takes effect. `frames` counts received video frames, `produced` counts frames submitted, `audio` counts played voice blocks, `concealed` counts substitutions and `rtt` is the final round-trip sample in milliseconds. `dropped` counts application queue drops at the sender. The test rejects a reconnect in either mode. The reduced stream must deliver at least 27 frames and 95 voice blocks per second on average over the measured interval.

## Loss and jitter

Use `impaired` after generating the samples above. The examples test voice alone, voice with the original video, and voice with a fallback rendition. They run in separate, disposable networks.

```sh
python3 -B tests/network-lab/lab.py --mode impaired --seconds 60
python3 -B tests/network-lab/lab.py --mode impaired --seconds 60 --video network-test.flv
python3 -B tests/network-lab/lab.py --mode impaired --seconds 60 --video network-test.flv \
  --reduced-video reduced.flv
```

After the owner leaves, Linux netem adds 18 ms of delay with 14 ms of variation and 1% random packet loss to the publisher's egress. This affects the entire connection and can reorder packets. Measurement starts at least 15 seconds after adding the impairment. With a second rendition, the sample starts at least five seconds after the receiver has seen 90 frames of the fallback. The lab uses the same two fixed files as in the preceding section. A real encoder can choose intermediate steps.

`Impaired sample` separates the counters measured during the timed sample from the final session report. The timed counts include `original` decoded Opus blocks, `synthesized` replacements, `played` output blocks and video frames delivered before decoding. The differences between published counter snapshots are in `sample_late` and `sample_reordered`. The snapshots can lag by a second. The other fields cover a longer period. In particular, `network_drops` is the qdisc's total dropped packets since loss was enabled, including warmup and non-media packets. `recorded` contains session-wide totals and the maximum of the per-sample jitter percentiles. After pausing input and draining delivery, the program compares its count of audio blocks with and without original Opus data against the recorded session totals. The lab requires observed drops, at least 85 original blocks per second on average, continued video delivery when enabled, and no reconnect. Mode `impaired` also checks for reordering and measured jitter. For a control with a constant 18 ms delay and the same random loss probability, substitute `--mode loss` in the same commands. Rerun several times and compare distributions. Packet loss and thread scheduling vary between runs.

## Read the result

`--seconds` sets the steady-state sample length, from 3 to 300 seconds. Each switch trial takes three samples and waits separately for route changes. Reported path changes can lag packet delivery. Time spent returning to a direct path can include successful delivery over the relay. Exit status zero means the checks passed. A timeout or assertion prints aggregate counters and exits with an error.

- `Sample bytes` compares forwarded inter-home UDP, filtered UDP, TCP entering the relay and UDP reaching address discovery. These totals include packet headers, probes and control. A stopped relay can still receive connection attempts at its former port.
- `played` counts voice blocks delivered by the engine, including any Opus concealment. `input` counts decoded originals in the most recent engine snapshot. `concealed` counts substitutions separately. `received` counts structurally valid decrypted FLV frames. The test requires at least 90 voice blocks and, with video, 50 frames per requested second in the stable sample. Those are test thresholds.
- `voice_ms` and `frame_ms` are the longest observed times between outputs in this process. Video timing ends before H.264 decoding. `drops` on the publisher can include data queued toward the terminated owner. Check the surviving viewer separately.
- `Viewer report` comes from a connection issue mark after the switches. The interruption at the viewer and the longest interval in its diagnostic report must agree within 100 ms. Individual route counts can include links to the departed owner.

The desktop recording setting is unchanged. This laboratory and the example clients are distributed under the [MIT license](../../licenses/Protocolo.txt). Dependencies have their own terms.
