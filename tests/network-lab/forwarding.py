"""One helper with a real Opus microphone stream and 60 Hz game-like UDP traffic."""

from contextlib import contextmanager
from pathlib import Path
import json
import select
import socket
import statistics
import subprocess
import sys
import threading
import time

from topology import LOOPBACK


def player(port):
    """Send small input packets and time state updates on the helper's path."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
        client.bind(("192.168.1.2", 0))
        client.connect((LOOPBACK, port))
        start = time.monotonic()
        tick = 0
        while True:
            now = time.monotonic()
            if now >= start + tick / 60:
                client.send(tick.to_bytes(8, "big") + bytes(88))
                tick += 1
            ready = select.select([client], [], [], max(0, start + tick / 60 - now))[0]
            if ready:
                seq = int.from_bytes(client.recv(512)[:8], "big")
                print((time.monotonic() - start - seq / 60) * 1000, flush=True)


@contextmanager
def playing(net):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as server:
        server.bind((LOOPBACK, 0))
        server.settimeout(0.2)
        stop = threading.Event()

        def respond():
            while not stop.is_set():
                try:
                    payload, peer = server.recvfrom(128)
                    server.sendto(payload[:8] + bytes(248), peer)
                except TimeoutError:
                    pass

        # All pre-exec work and both sockets stay inside the private lab.
        port = server.getsockname()[1]
        command = [*net.prefix("owner"), sys.executable, "-B", "-c",
                   "from forwarding import player; player(" + str(port) + ")"]
        with subprocess.Popen(command, cwd=Path(__file__).parent, text=True,
                              stdout=subprocess.PIPE) as proc:
            thread = threading.Thread(target=respond)
            thread.start()
            samples = []
            reader = threading.Thread(target=lambda: samples.extend(map(float, proc.stdout)))
            reader.start()
            try:
                yield samples
            finally:
                stop.set()
                proc.terminate()
                proc.wait(timeout=3)
                thread.join()
                reader.join()


def trial(net, peers, wait_for, stats):
    helper, source, _ = peers
    helper.send("volunteer")
    helper.send("go")
    source.send("go")
    with playing(net) as rtt:
        wait_for("forwarding", peers,
                 lambda s: s[0]["forwarded"] > 2_000_000 and s[1]["tone"] and s[2]["tone"])
        time.sleep(2)
        before = stats(peers)
        if before[0]["allowed"] != 20_000 or before[0]["forwarding"] <= 0:
            raise RuntimeError("The helper was not active before congestion")
        first = len(rtt)
        # Keep the client's estimate at 40 Mbps. Only the real packets see
        # this change to the upstream queue in the helper's namespace.
        net.run("owner", "tc", "qdisc", "add", "dev", "eth0", "root", "netem",
                "delay", "85ms", "rate", "7mbit", "limit", "110")
        try:
            wait_for("backoff", peers, lambda s: s[0]["allowed"] < 18_000, timeout=8)
            paused = wait_for("paused", peers,
                              lambda s: s[0]["allowed"] == 0 and not s[0]["forwarding"], timeout=8)
            time.sleep(2)
            low = stats(peers)
            if (low[0]["forwarded"] != paused[0]["forwarded"]
                    or low[1]["input"] - paused[1]["input"] < 140
                    or low[2]["received"] - paused[2]["received"] < 60):
                raise RuntimeError("Expected paused copies, continued voice and direct video")
        finally:
            net.run("owner", "tc", "qdisc", "del", "dev", "eth0", "root")
        second = len(rtt)
        wait_for("ramping", peers, lambda s: 0 < s[0]["allowed"] < 18_000, timeout=10)
        after = wait_for("resumed", peers,
                         lambda s: s[0]["forwarded"] > low[0]["forwarded"] + 2_000_000
                         and s[0]["allowed"] == 20_000, timeout=30)
        for a, b in zip(before, after):
            if a["reconnects"] != b["reconnects"] or a["handovers"] != b["handovers"]:
                raise RuntimeError("Membership changed during congestion")
        points = [rtt[:first], rtt[first:second], rtt[second:]]
        if min(map(len, points)) < 60:
            raise RuntimeError("Insufficient UDP traffic")
        medians = [round(statistics.median(series), 2) for series in points]
        if medians[1] < max(medians[0], medians[2]) + 40:
            raise RuntimeError("The game traffic did not see the induced delay")
        print("Game simulation", json.dumps({"median_ms": medians, "updates": list(map(len, points)),
              "voice_blocks_during_pause": low[1]["input"] - paused[1]["input"],
              "frames_during_pause": low[2]["received"] - paused[2]["received"]}), flush=True)
