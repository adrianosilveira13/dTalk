"""Independent sample implementation of the isolated draft-1 client transport."""

import base64
import json
from socket import socket

from cryptography.hazmat.primitives.asymmetric.ed25519 import (
    Ed25519PrivateKey,
    Ed25519PublicKey,
)
from noise.connection import NoiseConnection

CHUNK = 60_000
MAX_FRAME = {0: 128 * 1024, 1: 448, 2: 2 * 1024 * 1024 + 192}


def check(valid):
    if not valid:
        raise ValueError("invalid or unexpected peer data")


def unique_pairs(pairs):
    obj = dict(pairs)
    check(len(obj) == len(pairs))
    return obj


def parse(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_pairs)


def pack(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode()


def encode(raw):
    return base64.urlsafe_b64encode(raw).decode().rstrip("=")


def decode(word):
    raw = base64.b64decode(word + "=" * (-len(word) % 4), altchars=b"-_", validate=True)
    check(encode(raw) == word)
    return raw


def message(label, raw):
    return b"p2p-room/1/" + label.encode("ascii") + b"\x00" + raw


def sign(key, label, obj):
    raw = pack(obj)
    return {"data": encode(raw), "sig": encode(key.sign(message(label, raw)))}


def verify(key_hex, label, doc, limit):
    check(doc.keys() == {"data", "sig"} and len(doc["sig"]) == 86)
    public = bytes.fromhex(key_hex)
    check(public.hex() == key_hex)
    raw = decode(doc["data"])
    check(len(raw) <= limit)
    key = Ed25519PublicKey.from_public_bytes(public)
    key.verify(decode(doc["sig"]), message(label, raw))
    return parse(raw)


class Link:
    """Initiator only. 'expected' comes from an authenticated invitation."""

    def __init__(self, sock: socket, expected: str, key: Ed25519PrivateKey):
        self.sock = sock
        self.noise = NoiseConnection.from_name(b"Noise_NN_25519_ChaChaPoly_BLAKE2s")
        self.noise.set_as_initiator()
        self.noise.set_prologue(b"p2p-room/1")
        self.noise.start_handshake()
        self.write(self.noise.write_message())
        check(not self.noise.read_message(self.read(48, 48)))
        digest = self.noise.get_handshake_hash()
        proof = self.noise.decrypt(self.read(112, 112))
        own = key.public_key().public_bytes_raw()
        check(proof[:32].hex() == expected and proof[:32] != own)
        peer = Ed25519PublicKey.from_public_bytes(proof[:32])
        peer.verify(proof[32:], message("lan-responder", digest))
        self.write(self.noise.encrypt(own + key.sign(message("lan-initiator", digest))))

    def exact(self, size):
        raw = bytearray()
        while len(raw) < size:
            part = self.sock.recv(size - len(raw))
            if not part:
                raise EOFError("unexpected peer shutdown")
            raw.extend(part)
        return bytes(raw)

    def read(self, low, high):
        n = int.from_bytes(self.exact(2), "big")
        check(low <= n <= high)
        return self.exact(n)

    def write(self, data):
        self.sock.sendall(len(data).to_bytes(2, "big") + data)

    def send(self, kind, **fields):
        self.send_frame(b"\x00" + pack({"t": kind, **fields}))

    def send_frame(self, frame):
        check(2 <= len(frame) <= MAX_FRAME.get(frame[0], 0))
        buf = len(frame).to_bytes(4, "big") + frame
        for offset in range(0, len(buf), CHUNK):
            self.write(self.noise.encrypt(buf[offset : offset + CHUNK]))

    def receive(self):
        frame = self.receive_frame()
        check(frame[0] == 0)
        return parse(frame[1:])

    def receive_frame(self):
        first = self.noise.decrypt(self.read(21, CHUNK + 16))
        n = int.from_bytes(first[:4], "big")
        check(2 <= n <= MAX_FRAME.get(first[4], 0))
        check(len(first) == min(n + 4, CHUNK))
        data = bytearray(first[4:])
        while len(data) < n:
            size = min(n - len(data), CHUNK) + 16
            data += self.noise.decrypt(self.read(size, size))
        return bytes(data)
