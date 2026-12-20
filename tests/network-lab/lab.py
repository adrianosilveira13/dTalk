"""Run signed chat, Opus and optional H.264 over two NAT layers per home."""

import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import select
import subprocess as sp
import tempfile
import time

from topology import LOOPBACK, Network, launch

ROOT = Path(__file__).resolve().parents[2]


class Service:
    def __init__(self, stack, net, binary, home=None, video=None, reduced=None, relay_only=False):
        args = [*net.prefix(home), binary, "peer" if home else "relay"]
        if video:
            args.append(video)
            if reduced:
                args.append(reduced)
        self.role = home or "relay"
        self.proc = sp.Popen(args, env={**os.environ, "ROOM_LAB": "isolated",
                                       "ROOM_LAB_RELAY_ONLY": "1" if relay_only else "0"},
                             text=True, stdin=sp.PIPE, stdout=sp.PIPE)
        stack.callback(self.close)

    def send(self, message):
        print(message, file=self.proc.stdin, flush=True)

    def read(self, timeout=45):
        if not select.select([self.proc.stdout], [], [], timeout)[0]:
            raise TimeoutError("Waiting for " + self.role)
        line = self.proc.stdout.readline()
        if not line:
            raise RuntimeError(self.role + " exited")
        return json.loads(line)

    def start(self, network, invitation=None):
        self.send(json.dumps([network, self.role, invitation]))
        response = self.read()
        if invitation is None:
            return response["ticket"]
        if not response.get("joined"):
            raise RuntimeError(self.role + " failed to join")

    def close(self):
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=4)
            except (BrokenPipeError, sp.TimeoutExpired):
                self.proc.kill()
                self.proc.wait()
        self.proc.stdin.close()
        self.proc.stdout.close()


def stop_operator(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except sp.TimeoutExpired:
            proc.kill()
            proc.wait()
    proc.stdout.close()


def start_relay(stack, net, args):
    if not args.operator:
        built_in = Service(stack, net, args.binary)
        return built_in.proc, built_in.read()
    # The executable uses the same isolated Internet namespace as the built-in
    # relay. Generate disposable state here, never load an existing credential.
    root = stack.enter_context(tempfile.TemporaryDirectory(prefix="room-network-lab-"))
    directory = Path(root) / "state"
    operator = args.operator.resolve()
    net.run(None, operator, "init", directory, LOOPBACK, "8443")
    net.run(None, operator, "check", directory)
    proc = sp.Popen([operator, "serve", directory, LOOPBACK, "160", "32"], text=True,
                    stdin=sp.DEVNULL, stdout=sp.PIPE)
    stack.callback(stop_operator, proc)
    if (not select.select([proc.stdout], [], [], 10)[0] or
            not proc.stdout.readline().startswith("Ready https://" + LOOPBACK + ":8443/ ")):
        raise RuntimeError("Private relay did not become ready")
    return proc, (directory / "network.txt").read_text(encoding="ascii").strip()


def stats(peers):
    for peer in peers:
        peer.send("stats")
    return [peer.read(timeout=5) for peer in peers]


def wait_for(label, peers, condition, timeout=40):
    start = time.monotonic()
    while True:
        states = stats(peers)
        elapsed = time.monotonic() - start
        if condition(states):
            print(label, f"{elapsed:.2f}s", json.dumps(states, separators=(",", ":")),
                  flush=True)
            return states
        if elapsed > timeout:
            raise TimeoutError(f"{label} failed. Last aggregate counters {states}")
        time.sleep(0.2)


def connected(states, route):
    return (all(s["online"] == s["voice"] == len(states) and
                s[route] == len(states) - 1 for s in states)
            and len({s["coordinator"] for s in states}) == 1)


def test(stack, net, args, mode):
    print("Mode", mode, flush=True)
    private = mode == "relay-only"
    route = "relay" if mode in ("relay", "random", "relay-only") else "direct"
    net.random_ports(mode == "random")
    net.block_udp(mode == "relay")
    before_dial = net.traffic()
    relay, network = start_relay(stack, net, args)
    owner = Service(stack, net, args.binary, "owner", relay_only=private)
    ticket = owner.start(network)
    fallback = args.reduced_video if mode in ("limited", "impaired", "loss") else None
    source = Service(stack, net, args.binary, "source", args.video, fallback, relay_only=private)
    source.start(network, ticket)
    viewer = Service(stack, net, args.binary, "viewer", relay_only=private)
    viewer.start(network, ticket)
    peers = [owner, source, viewer]
    attempts = net.traffic()
    try:
        initial = wait_for("joined", peers, lambda s: connected(s, route))
    finally:
        print("Join bytes", net.traffic(), flush=True)
    net.check_nat()
    if mode == "random":
        # Confirm that the lab allowed direct probes, and that the relay
        # remained selected once each client had time to try UDP.
        time.sleep(5)
        now = net.traffic()
        if (now["direct"] <= attempts["direct"] or now["blocked"] != attempts["blocked"]
                or not connected(stats(peers), "relay")):
            raise RuntimeError("Random NAT trial did not exercise direct probes")
    if mode == "forwarding":
        from forwarding import trial
        return trial(net, peers, wait_for, stats)
    source.send("go")
    wait_for("playing", peers, lambda s: s[-1]["tone"] and s[-1]["input"] >= 100
             and (not args.video or s[-1]["received"] >= 60))
    if mode == "offline":
        # Only pre-existing direct paths are expected to survive this fault.
        relay.terminate()
        relay.wait(timeout=5)
        print("Stopped the lab relay before owner loss", flush=True)
    owner.proc.terminate()
    owner.proc.wait(timeout=3)
    peers = [source, viewer]
    handover = wait_for("handover", peers, lambda s: connected(s, route)
                        and s[0]["coordinator"] != initial[0]["coordinator"])
    source.send("text")
    wait_for("chat", peers, lambda s: s[-1]["chat"] and
             s[-1]["input"] > handover[-1]["input"] and
             (not args.video or s[-1]["received"] > handover[-1]["received"]))
    if mode in ("impaired", "loss"):
        impaired(net, args, peers)
        return
    if mode in ("fixed", "limited"):
        limited(net, args.seconds, peers, mode == "limited")
        return
    if mode == "switch":
        before = sample(net, args, peers, "direct")
        net.block_udp(True)
        wait_for("fallback", peers, lambda s: connected(s, "relay"))
        route = "relay"
    sample(net, args, peers, route, udp_blocked=mode in ("relay", "switch"))
    if private:
        # Keep the inter-home UDP gate open for the entire trial. A route
        # downgrade, including a short-lived probe, leaves a packet counter.
        source.send("pause")
        relay.terminate()
        relay.wait(timeout=5)

        def unavailable(states):
            return all(s["relay_only"] and s["relay_down"] and s["online"] == 1
                       and s["direct"] == s["relay"] == 0 for s in states)

        wait_for("relay offline", peers, unavailable)
        time.sleep(3)
        if not unavailable(stats(peers)):
            raise RuntimeError("The relay preference changed after the outage")
        change = {k: v - before_dial[k] for k, v in net.traffic().items()}
        print("Relay-only trial bytes", change, flush=True)
        if change["interhome"] or change["discovery"] or not change["relay"]:
            raise RuntimeError("Unexpected direct or UDP discovery path with relay-only enabled")
    if mode == "switch":
        net.block_udp(False)
        wait_for("restored", peers, lambda s: connected(s, "direct"))
        after = sample(net, args, peers, "direct")
        for first, last in zip(before, after):
            if (last["reconnects"] != first["reconnects"] or
                    last["handovers"] != first["handovers"] or
                    last["path_to_relay"] <= first["path_to_relay"] or
                    last["path_to_direct"] <= first["path_to_direct"]):
                raise RuntimeError("Expected in-place path migration on both peers")
        viewer.send("measure")
        report = viewer.read(timeout=5)
        print("Viewer report", report, flush=True)
        if (not report["relay"] or not report["direct"] or report["voice_ms"] < 500 or
                abs(report["voice_ms"] - after[-1]["voice_ms"]) > 100):
            raise RuntimeError("Marked report missed the observed voice interruption")


def impaired(net, args, peers):
    # Introduce loss and jitter on just the synthetic publisher's uplink.
    # A report must count original and synthesized blocks separately, even
    # when a real QUIC packet is lost or arrives after its successor.
    source, viewer = peers
    initial = stats(peers)
    variation = ["14ms"] if args.mode == "impaired" else []
    net.run("source", "tc", "qdisc", "add", "dev", "eth0", "root", "netem",
            "delay", "18ms", *variation, "loss", "1%")
    try:
        start = time.monotonic()
        if args.reduced_video:
            source.send("adaptive")
            wait_for("reduced", peers, lambda s: s[-1]["reduced_received"] >= 90, timeout=25)
        # Give the queue time to drain after switching streams. Otherwise
        # the sample can include a burst of frames from before it began.
        time.sleep(max(5, 15 - (time.monotonic() - start)))
        before = stats(peers)
        time.sleep(args.seconds)
        after = stats(peers)
        source.send("pause")
        qdisc = json.loads(net.run("source", "tc", "-s", "-j", "qdisc", "show",
                                   "dev", "eth0"))
        dropped = next(q["drops"] for q in qdisc if q["kind"] == "netem")
        # Wait for in-flight blocks and the once-per-second public totals to settle.
        time.sleep(2)
        final = stats(peers)
    finally:
        net.run("source", "tc", "qdisc", "del", "dev", "eth0", "root")
    viewer.send("measure")
    report = viewer.read(timeout=5)
    out = final[-1]
    if (report["concealed"] != out["synthesized"] or
            report["original"] + report["concealed"] != out["played"] or
            report["reordered"] != out["reordered"]):
        raise RuntimeError(f"Report disagrees with decoder output {report} {out}")
    a, b = before[-1], after[-1]
    played = b["played"] - a["played"]
    concealed = b["synthesized"] - a["synthesized"]
    frames = b["received"] - a["received"]
    print("Impaired sample", {
        "seconds": args.seconds, "network_drops": dropped, "played": played,
        "original": played - concealed, "synthesized": concealed,
        "frames": frames, "produced": after[0]["images"] - before[0]["images"],
        "reduced": b["reduced_received"] - a["reduced_received"],
        "longest_voice_ms": out["voice_ms"], "longest_frame_ms": out["frame_ms"],
        "late": out["late"], "gaps": out["gaps"], "recorded": report,
        "sample_late": b["late"] - a["late"], "sample_reordered": b["reordered"] - a["reordered"],
    }, flush=True)
    if (not connected(final, "direct") or
            any(end["reconnects"] != start["reconnects"] for start, end in zip(initial, final)) or
            not dropped or (variation and (not report["reordered"] or not report["max_sample_jitter_p95_ms"])) or
            played - concealed < args.seconds * 85 or (args.video and not frames)):
        raise RuntimeError("Impaired path did not exercise continuous voice and recovery")


def limited(net, seconds, peers, adaptive):
    first = stats(peers)
    if first[0]["advised_kbps"] is not None:
        raise RuntimeError("Unexpected reduction on owner exit")
    net.run("source", "tc", "qdisc", "add", "dev", "eth0", "root", "tbf",
            "rate", "2mbit", "burst", "68kb", "latency", "96ms")
    try:
        if adaptive:
            peers[0].send("adaptive")
        start = time.monotonic()
        suggestion = wait_for("pressure", peers, lambda s: s[0]["advised_kbps"] is not None,
                              timeout=12)
        if adaptive:
            wait_for("reduced", peers, lambda s: s[-1]["reduced_received"] >= 90, timeout=15)
        elif suggestion[-1]["reduced_received"]:
            raise RuntimeError("The manual setting changed")
        # Compare once both the old encoder backlog and the new keyframe had
        # a chance to traverse the narrow link. Keep the two windows equal.
        time.sleep(max(0, 15 - (time.monotonic() - start)))
        before = stats(peers)
        time.sleep(seconds)
        after = stats(peers)
        sent = after[0]["images"] - before[0]["images"]
        a, b = before[-1], after[-1]
        audio = b["played"] - a["played"]
        images = b["received"] - a["received"]
        print("Uplink", "adaptive" if adaptive else "fixed", {
            "frames": images, "produced": sent, "audio": audio, "gaps": b["gaps"] - a["gaps"],
            "concealed": b["concealed"] - a["concealed"], "rtt": b["rtt"],
            "dropped": after[0]["drops"] - before[0]["drops"],
        }, flush=True)
        if not connected(after, "direct") or any(
            end["reconnects"] != initial["reconnects"] for initial, end in zip(first, after)
        ):
            raise RuntimeError("The limited link disconnected")
        if adaptive and (images < seconds * 27 or audio < seconds * 95 or
                         b["reduced_received"] - a["reduced_received"] != images):
            raise RuntimeError("Fallback rendition failed to sustain delivery")
    finally:
        net.run("source", "tc", "qdisc", "del", "dev", "eth0", "root")


def sample(net, args, peers, route, udp_blocked=False):
    start = stats(peers)[-1]
    before = wait_for("flow", peers, lambda s:
                      connected(s, route) and s[-1]["input"] >= start["input"] + 50
                      and (not args.video or s[-1]["received"] >= start["received"] + 30))
    counts = net.traffic()
    at = time.monotonic()
    time.sleep(args.seconds)
    after = stats(peers)
    elapsed = time.monotonic() - at
    if not connected(after, route):
        raise RuntimeError("Selected path did not remain available")
    print("stable", f"{elapsed:.3f}s", json.dumps(after, separators=(",", ":")), flush=True)
    delta = {k: v - counts[k] for k, v in net.traffic().items()}
    print("Sample bytes", delta, flush=True)
    other = "direct" if route == "relay" else "relay"
    if delta[route] <= delta[other] or (udp_blocked and delta["direct"]):
        raise RuntimeError("Network counters disagree with the selected path")
    # The public View may be up to a second old. Count the decoder's actual
    # output here and check its separate loss and concealment counters as well.
    audio = after[-1]["played"] - before[-1]["played"]
    images = after[-1]["received"] - before[-1]["received"]
    if (audio < args.seconds * 90 or (args.video and images < args.seconds * 50)):
        raise RuntimeError("Media delivery below test thresholds")
    print(f"Delivered {audio} voice blocks and {images} frames during the sample.",
          flush=True)
    return after


def isolated():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path,
                        default=ROOT / "target/debug/room-network-lab")
    parser.add_argument("--mode", choices=["direct", "relay", "relay-only", "switch", "offline", "random",
                                             "fixed", "limited", "impaired", "loss", "forwarding", "all"],
                        default="all")
    parser.add_argument("--operator", type=Path, help="Test a trusted room-relay executable")
    parser.add_argument("--seconds", type=int, default=10)
    parser.add_argument("--delay-ms", type=int, default=8, help="One leg, RTT is about 4× this value")
    parser.add_argument("--video", type=Path, help="Optional synthetic FLV with H.264")
    parser.add_argument("--reduced-video", type=Path, help="Synthetic 720p30 750 kbps rendition")
    args = parser.parse_args()
    if args.mode in ("limited", "fixed", "forwarding") and not args.video:
        parser.error("Provide --video at 1080p60 and 12 Mbps")
    if args.mode in ("impaired", "loss") and args.reduced_video and not args.video:
        parser.error("Provide --video to compare the two video renditions")
    if (args.mode == "limited" or args.reduced_video) and (
            not args.reduced_video or not args.reduced_video.is_file()):
        parser.error("Provide --reduced-video at 720p30 and 750 kbps")
    if not 3 <= args.seconds <= 300:
        parser.error("Use a 3 to 300 second media sample")
    if not 1 <= args.delay_ms <= 100:
        parser.error("Use 1 to 100 ms per leg")
    if not args.binary.is_file():
        parser.error("Build room-network-lab first")
    if args.operator and not (args.operator.is_file() and os.access(args.operator, os.X_OK)):
        parser.error("Provide an executable Linux room-relay with --operator")
    if args.video and not args.video.is_file():
        parser.error("Synthetic FLV file missing")
    modes = ("direct", "relay", "switch", "offline", "random") if args.mode == "all" else (args.mode,)
    with ExitStack() as lab:
        net = Network(lab)
        net.build(args.delay_ms)
        for mode in modes:
            with ExitStack() as processes:
                test(processes, net, args, mode)


if __name__ == "__main__":
    launch()
