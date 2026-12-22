"""Exchange synthetic files on the Rust hub fixture's isolated loopback link."""

import json
import socket
from hashlib import sha256

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from interop import PROFILE, enroll, identify, invitation, now, run
from wire import Link, check, decode, encode, sign, verify

OFFER = int.from_bytes(b"dThub001", "big")
PACKAGES = int.from_bytes(b"dThub002", "big")
PIECE, BLOCK = 512 * 1024, 65536


def leaf(data):
    return sha256(b"\x00" + data).digest()


def frames(link):
    negotiated = packages = False
    for _ in range(128):
        msg = link.receive()
        if msg["t"] == "ping":
            link.send("pong", nonce=msg["nonce"], clock=now())
            if msg["nonce"] == OFFER:
                negotiated = True
            if msg["nonce"] == PACKAGES:
                packages = True
        elif msg["t"] == "hub":
            check(negotiated)
            if msg["frame"]["kind"] in ("package", "index", "coverage"):
                check(packages)
            yield msg["frame"]
    raise TimeoutError("too many messages")


def download(link, stream, server):
    listing = None
    for frame in stream:
        check(frame["kind"] not in ("package", "index", "coverage"))
        if frame["kind"] == "announce":
            permit = verify(server, "permit", frame["permit"], 512)
            check(permit == dict(server=server, device=server, scope=0))
            listing = verify(server, "hub-file", frame["update"], 2048)
            check(listing["server"] == server and listing["id"]["author"] == server)
            info = listing["file"]
            check(info["name"] == "Rust.bin" and info["size"] == PIECE + 7)
        elif frame["kind"] == "have":
            check(listing and frame["id"] == listing["id"])
            if frame["parts"] == dict(front=2, back=0, seed=True):
                break
    for piece in (1, 0):
        request = piece + 1
        link.send("hub", frame=dict(kind="get", id=listing["id"], request=request, piece=piece))
        received = bytearray()
        expected = b"fixture" if piece else bytes(PIECE)
        for frame in stream:
            if frame["kind"] != "data":
                continue
            check(frame["request"] == request and frame["offset"] == len(received))
            if not received:
                witness = decode(frame["proof"])
                check(len(witness) == 32)
            else:
                check(frame["proof"] is None)
            block = decode(frame["data"])
            check(len(block) == min(BLOCK, len(expected) - len(received)))
            received.extend(block)
            if len(received) == len(expected):
                siblings = witness + leaf(received) if piece else leaf(received) + witness
                check(sha256(b"\x01" + siblings).digest() == decode(info["root"]))
                check(received == expected)
                break


def package(link, stream, server):
    # Withhold the extension until the v1 transfer has finished.
    link.send("ping", nonce=PACKAGES)
    header, index = None, bytearray()
    for frame in stream:
        if frame["kind"] == "package":
            permit = verify(server, "permit", frame["permit"], 512)
            check(permit == dict(server=server, device=server, scope=0))
            header = verify(server, "hub-package", frame["update"], 4096)
            check(header["server"] == server and header["id"]["author"] == server)
            check(header["details"]["title"] == "Samples" and header["count"] == 2)
            check(0 < header["length"] <= 1048576)
        elif frame["kind"] == "index":
            check(header and frame["id"] == header["id"])
            check(frame["page"] * 49152 == len(index))
            index.extend(decode(frame["data"]))
            if len(index) == header["length"]:
                check(sha256(index).digest() == decode(header["digest"]))
                files = json.loads(index)
                check([item["path"] for item in files] == ["Samples/A.bin", "Samples/B.bin"])
                check(files[1]["size"] == 6)
        elif frame["kind"] == "coverage":
            check(frame["id"] == dict(header["id"], file=1))
            check(len(index) == header["length"] and frame["parts"][1]["seed"])
            break
    member = dict(header["id"], file=2)
    link.send("hub", frame=dict(kind="get", id=member, request=77, piece=0))
    for frame in stream:
        if frame["kind"] == "data":
            check(frame["request"] == 77 and frame["offset"] == 0 and frame["proof"] == "")
            data = decode(frame["data"])
            check(data == b"chosen" and leaf(data) == decode(files[1]["root"]))
            return


def upload(link, stream, server, key, permit):
    device = key.public_key().public_bytes_raw().hex()
    identifier = dict(author=device, slot=0, revision=1)
    data = b"M" * BLOCK + b"Python"
    metadata = dict(name="Python.bin", size=len(data), by=PROFILE["name"],
                    when=now(), root=encode(leaf(data)))

    def announce(file_id, file):
        update = sign(key, "hub-file", dict(server=server, id=file_id, file=file))
        link.send("hub", frame=dict(kind="announce", permit=permit, update=update))

    announce(identifier, metadata)
    link.send("hub", frame=dict(kind="have", id=identifier, parts=dict(front=1, back=0, seed=True)))
    served = False
    for frame in stream:
        if frame["kind"] == "get":
            check(frame["id"] == identifier and frame["piece"] == 0)
            for offset in range(0, len(data), BLOCK):
                chunk = encode(data[offset:offset + BLOCK])
                link.send("hub", frame=dict(kind="data", request=frame["request"], offset=offset,
                                            proof="" if offset == 0 else None, data=chunk))
            served = True
        elif frame["kind"] == "have" and frame["id"] == identifier:
            if frame["parts"] == dict(front=1, back=0, seed=True):
                check(served)
                announce(dict(identifier, revision=2), None)
                return


def exercise(code, port):
    offer, address = invitation(code)
    server = offer["server"]
    key = Ed25519PrivateKey.generate()
    with socket.create_connection(address, timeout=5) as sock:
        link = Link(sock, server, key, server)
        permit, _ = enroll(link, offer, key.public_key().public_bytes_raw().hex(), "text")
        identify(link, offer, key, permit, port)
        link.send("presence", state=dict(profile=PROFILE, room=0, mic=False, deaf=False,
                                         watching=False, help="never", mbps=0, live=None))
        link.send("ping", nonce=OFFER)
        stream = frames(link)
        download(link, stream, server)
        package(link, stream, server)
        upload(link, stream, server, key, permit)
        # Wait for the host to observe the signed withdrawal before closing.
        while sock.recv(8192):
            pass


if __name__ == "__main__":
    run("hub", exercise, __doc__)
    print("OK: v1 files, signed package index, selective download, automatic seeding and withdrawal")
