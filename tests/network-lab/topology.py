"""Three synthetic homes behind independent home and carrier NATs on Linux."""

import contextlib
import json
import os
import shutil
import socket
import subprocess as sp
import sys
from pathlib import Path

# Drop new WAN traffic addressed to a router itself. Keeping unsolicited
# probes in conntrack can cause a later outbound mapping to change ports.
NAT = """table ip home {
    chain input {
        type filter hook input priority filter; policy accept;
        iifname "wan" ct state new counter drop
    }
    chain filter {
        type filter hook forward priority filter; policy drop;
        iifname "lan" oifname "wan" accept
        iifname "wan" oifname "lan" ct state established,related accept
    }
    chain nat {
        type nat hook postrouting priority srcnat; policy accept;
        oifname "wan" counter masquerade
    }
}
"""
FORWARD = """table ip lab {
    counter discovery {}
    counter interhome {}
    counter direct {}
    counter blocked {}
    counter relay {}
    chain observe {
        type filter hook input priority filter; policy accept;
        udp dport 7842 counter name discovery
        tcp dport 8443 counter name relay
    }
    chain gate {
        type filter hook forward priority filter; policy accept;
    }
}
"""
LOOPBACK = "192.0.2.1"


def launch():
    """Every trial starts without access to any existing network interfaces."""
    for tool in ("ip", "nft", "tc", "unshare", "nsenter"):
        if not shutil.which(tool):
            raise SystemExit(f"Missing {tool}. Install iproute2, nftables and util-linux.")
    if sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Start from an unprivileged Linux account with user namespaces.")
    # A separate PID 1 ensures all child processes die even if the runner is killed.
    os.execvp("unshare", [
        "unshare", "--user", "--map-root-user", "--net", "--mount", "--pid",
        "--mount-proc", "--fork", "--kill-child", sys.executable, "-B", "-c",
        "import runpy,sys,os; sys.argv.pop(0); sys.path.insert(0, os.path.dirname(sys.argv[0])); "
        "runpy.run_path(sys.argv[0])['isolated']()",
        str(Path(sys.argv[0]).resolve()), *sys.argv[1:],
    ])


def check_isolation():
    if (os.getuid() != 0 or os.getpid() != 1 or socket.if_nameindex() != [(1, "lo")]
            or Path("/proc/self/uid_map").read_text().split()[2:] != ["1"]):
        raise SystemExit("Refusing to configure a network outside a new sandbox.")


class Network:
    def __init__(self, stack):
        self.stack = stack
        self.nodes = {}
        self.routers = []
        self.link_no = 0

    def prefix(self, node):
        if node is None:
            return []
        proc = self.nodes[node]
        if proc.poll() is not None:
            raise RuntimeError("Lost network namespace")
        return ["nsenter", "--net", f"--target={proc.pid}", "--"]

    def run(self, node, *args, data=None):
        return sp.run([*self.prefix(node), *args], text=True, input=data,
                      stdout=sp.PIPE, check=True).stdout

    def new_node(self, name):
        proc = sp.Popen(["unshare", "--net", "sh", "-c", "echo ready; exec cat"],
                        stdin=sp.PIPE, stdout=sp.PIPE, text=True)
        self.stack.callback(self.stop_node, proc)
        if proc.stdout.readline() != "ready\n":
            raise RuntimeError("Failed to create network namespace")
        self.nodes[name] = proc
        self.run(name, "ip", "link", "set", "lo", "up")

    @staticmethod
    def stop_node(proc):
        proc.stdin.close()
        proc.wait(timeout=3)
        proc.stdout.close()

    def link(self, left, right):
        self.link_no += 1
        names = [f"v{self.link_no}{side}" for side in "ab"]
        self.run(None, "ip", "link", "add", names[0], "type", "veth",
                 "peer", "name", names[1])
        for old, (node, name, addr) in zip(names, [left, right]):
            if node is not None:
                self.run(None, "ip", "link", "set", old,
                         "netns", str(self.nodes[node].pid))
            self.run(node, "ip", "link", "set", old, "name", name)
            self.run(node, "ip", "addr", "add", addr, "dev", name)
            self.run(node, "ip", "link", "set", name, "up")

    def build(self, delay_ms=8):
        check_isolation()
        self.run(None, "ip", "link", "set", "lo", "up")
        self.run(None, "ip", "addr", "add", LOOPBACK + "/32", "dev", "lo")
        self.run(None, "nft", "-f", "-", data=FORWARD)
        for n, home in enumerate(("owner", "source", "viewer"), 1):
            cgn, cpe, edge = f"carrier{n}", f"cpe{n}", f"edge{n}"
            for name in (cgn, cpe, home):
                self.new_node(name)
            gw, pub = (f"192.0.2.{4 * n + i}" for i in (1, 2))
            up, down = (f"100.64.{n}.{i}" for i in (1, 2))
            self.link((None, edge, gw + "/30"), (cgn, "wan", pub + "/30"))
            self.link((cgn, "lan", up + "/30"), (cpe, "wan", down + "/30"))
            self.link((cpe, "lan", "192.168.1.1/24"), (home, "eth0", "192.168.1.2/24"))
            for node, via in ((cgn, gw), (cpe, up), (home, "192.168.1.1")):
                self.run(node, "ip", "route", "add", "default", "via", via)
            for node in (cgn, cpe):
                self.run(node, "nft", "-f", "-", data=NAT)
                self.routers.append(node)
            # Add delay both ways between the carrier and the lab Internet.
            for node, interface in ((cgn, "wan"), (None, edge)):
                self.run(node, "tc", "qdisc", "add", "dev", interface,
                         "root", "netem", "delay", f"{delay_ms}ms")
        for node in [None, *self.routers]:
            self.run(node, "sh", "-ec", "echo 1 > /proc/sys/net/ipv4/ip_forward")

    def random_ports(self, enabled):
        # Change the carrier's public source port for each new flow.
        flags = " fully-random" if enabled else ""
        for node in self.routers:
            if node.startswith("carrier"):
                self.run(node, "nft", "-f", "-", data=(
                    "flush chain ip home nat\n"
                    f'add rule ip home nat oifname "wan" counter masquerade{flags}\n'
                ))

    def block_udp(self, enabled):
        # Only inter-home UDP is affected. Traffic to the relay terminates locally.
        action = "blocked drop" if enabled else "direct"
        self.run(None, "nft", "-f", "-", data=(
            "flush chain ip lab gate\n"
            "add rule ip lab gate counter name interhome\n"
            f"add rule ip lab gate meta l4proto udp counter name {action}\n"
        ))

    def traffic(self):
        data = self.run(None, "nft", "-j", "list", "counters", "ip")
        counters = [v["counter"] for v in json.loads(data)["nftables"] if "counter" in v]
        return {c["name"]: c["bytes"] for c in counters}

    def check_nat(self):
        for router in self.routers:
            table = self.run(router, "nft", "-n", "list", "chain", "ip", "home", "nat")
            if "counter packets " not in table or "counter packets 0 " in table:
                raise RuntimeError("Missing NAT translations in " + router)


def isolated():
    with contextlib.ExitStack() as cleanup:
        net = Network(cleanup)
        net.build()
        net.block_udp(True)
        net.block_udp(False)
        print("Built three private networks, each with two NAT routers.", net.traffic())


if __name__ == "__main__":
    launch()
