"""Reproduce the public, deliberately deterministic draft 2 conformance data.

These fixed test seeds, timestamps, nonces and keys are never valid for real use.
Run with --write to refresh the fixture after a deliberate wire version change.
"""

import argparse
import json
import struct
import warnings
from hashlib import sha256, sha512
import hmac
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from pathlib import Path

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
from noise.connection import Keypair, NoiseConnection
from wire import check, decode, encode, message, pack, sign, device_proof
from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey

TARGET = Path(__file__).resolve().parents[2] / "mesh/tests/vectors.json"
# One synthetic black 1280x720 H.264 IDR, FLV configuration and 10 ms mono tone.
INIT = "RkxWAQEAAAAJAAAAAAkAADIAAAAAAAAAFwAAAAABZAAf_-EAGGdkAB-ssgCgC3YCIAAAAwAgAAAHkeMGSQEABmjrw8siwP34-AAAAAA9"
PICTURE = (
    "CQABDgAAAAAAAAAXAQAAAAAAAIFliIQEr_73rd-BTcMrNWu6Vzi0y6uUND1R9pSmeLZIAAADAAADAAADAAAD"
    "AMYmtDm1EcOH-g8AAAMAAAMB8gABjAACKgAELAANQAAyQADiAAP4ABMgAIaAA-wAGKAA6wAAAwAAAwAAAwAA"
    "AwAAAwAAAwAAAwAAAwAAAwAAAwAAW8EAAACAZQA5iIhASv_-963fgU3DKzVrulc4tMurlDQ9UfaUpni2SAAA"
    "AwAAAwAAAwAAAwDGJrQ5tRHDh_oPAAADAAADAfIAAYwAAioABCwADUAAMkAA4gAD-AATIACGgAPsABigAOsA"
    "AAMAAAMAAAMAAAMAAAMAAAMAAAMAAAMAAAMACAkAAAEZ"
)
# A 128 by 128 RGBA8 swatch. Pin bytes to avoid encoder-dependent digests.
PHOTO = (
    "iVBORw0KGgoAAAANSUhEUgAAAIAAAACACAYAAADDPmHLAAAA8klEQVR42u3SMQ0AAAjAMAzhBJn4BBsk9JiBpVHZ"
    "o7-FCQAYAYAAEAACQAAIAAEgAASAABAAAkAACAABIAAEgAAQAAJAAAgAASAABIAAEAACQAAIAAEgAASAABAAAkAA"
    "CAABIAAEgAAQAAJAAAgAASAABIAAEAACQAAIAAEgAASAABAAAkAACAABIAAEgAAQAAJAAAgAASAABIAAEAACQAAI"
    "AAEgAASAABAAAgAAEwAwAgABIAAEgAAQAAJAAAgAASAABIAAEAACQAAIAAEgAASAABAAAkAACAABIAAEgAAQAAJA"
    "AAgAASAABIAAEAACQDdasWsH6pOnG6MAAAAASUVORK5CYII"
)
OPUS = "8LTNZszLqOSkS3cqcJweBjdIeka5TZcyxn0nzWIS8uz7ucyesyOzlLnBwzHNMteMlkZJQNCLjOaBOZtt"


def repeated(value):
    return bytes([value]) * 32


def digest(data):
    return sha256(data).digest()


def prefix(raw):
    return int.from_bytes(digest(raw)[:8], "big")


def noise_fixture(owner, guest, enroll, quic=False, voice=None, video=None):
    server = owner.public_key().public_bytes_raw()
    domain = b"p2p-room/2/quic\0" if quic else b"p2p-room/2/tcp\0"

    def channel(client, value):
        static = X25519PrivateKey.from_private_bytes(repeated(value + 2))
        conn = NoiseConnection.from_name(b"Noise_XX_25519_ChaChaPoly_BLAKE2s")
        if client:
            conn.set_as_initiator()
        else:
            conn.set_as_responder()
        conn.set_prologue(domain + server)
        conn.set_keypair_from_private_bytes(Keypair.STATIC, static.private_bytes_raw())
        conn.set_keypair_from_private_bytes(Keypair.EPHEMERAL, repeated(value))
        with warnings.catch_warnings():
            # Fixed keys are only for these public interoperability vectors.
            warnings.simplefilter("ignore", UserWarning)
            conn.start_handshake()
        return conn, static

    def record(raw):
        return encode(len(raw).to_bytes(2, "big") + raw)

    a, first_key = channel(True, 11 if quic else 5)
    b, second_key = channel(False, 12 if quic else 6)
    hello = a.write_message()
    check(not b.read_message(hello))
    answer = b.write_message(device_proof(owner, second_key))
    check(a.read_message(answer) == device_proof(owner, second_key))
    finish = a.write_message(device_proof(guest, first_key))
    check(b.read_message(finish) == device_proof(guest, first_key))
    h = a.get_handshake_hash()
    check(h == b.get_handshake_hash())
    payload = b"\x00" + pack(enroll)
    frame = a.encrypt(len(payload).to_bytes(4, "big") + payload)
    result = dict(
        initiator_hello=record(hello), responder_identity=record(answer),
        initiator_identity=record(finish), handshake_hash=encode(h),
        initiator_static=encode(first_key.public_key().public_bytes_raw()),
        responder_static=encode(second_key.public_key().public_bytes_raw()),
        enroll=record(frame),
    )
    if quic:
        seq = 11
        a.noise_protocol.cipher_state_encrypt.set_nonce((1 << 62) + seq)
        result["voice"] = encode(seq.to_bytes(8, "big") + a.encrypt(voice))
        a.noise_protocol.cipher_state_encrypt.set_nonce(2 << 62)
        result["video"] = record(a.encrypt(len(video).to_bytes(4, "big") + video))
    return result


def group_delivery(server, identities, controls, profile, clock):
    # All test seeds are public. Derive X25519 public keys independently
    # from those fixtures so the Rust vector also checks public conversion.
    keys = {}
    for identity in identities:
        public = identity.public_key().public_bytes_raw().hex()
        scalar = sha512(identity.private_bytes_raw()).digest()[:32]
        keys[public] = X25519PrivateKey.from_private_bytes(scalar)
    a, b, c = keys
    members = sorted(keys)
    group = digest(b"Manga/private/group/1/" + bytes.fromhex(server + "".join(members)))

    def pair(sender, recipient):
        secret = keys[sender].exchange(keys[recipient].public_key())
        first, last = sorted((sender, recipient))
        info = bytes.fromhex(server) + group + bytes.fromhex(first + last)
        return HKDF(algorithm=hashes.SHA256(), length=32,
                    salt=b"dTalk/private-group/pair/1", info=info).derive(secret)

    def tag(kind, sender, recipient, payload):
        data = kind + b"\0" + bytes.fromhex(sender + recipient) + payload
        return hmac.digest(pair(sender, recipient), data, "sha256")[:16]

    def tags(kind, sender, payload):
        return [encode(tag(kind, sender, recipient, payload))
                for recipient in members if recipient != sender]

    def token(raw):
        return digest(b"private-group-token\0" + raw)

    raw = pack(dict(server=server, group=encode(group), by=a, id=83, time=clock, version=1,
                    body=dict(kind="message", profile=profile, text="Até amanhã!")))
    pending = dict(data=encode(raw), tags=tags(b"message", a, raw))
    receipt = dict(by=b, tags=tags(b"receipt", b, token(raw)))
    controls += [
        dict(t="ping", nonce=int.from_bytes(b"dTgrp002", "big")),
        dict(t="group_sync", members=members, frame=dict(kind="deliver", message=pending, receipts=[])),
        dict(t="group_sync", members=members, frame=dict(kind="confirm", token=encode(token(raw)), receipts=[receipt])),
    ]
    check(pair(a, b) == pair(b, a))
    return dict(server=server, a=a, b=b, c=c, members=members, group=group.hex(),
                pair_ab=pair(a, b).hex(), token=token(b"exemplo").hex(),
                message_ab=tag(b"message", a, b, b"exemplo").hex(),
                receipt_ba=tag(b"receipt", b, a, token(b"exemplo")).hex())


def vectors():
    owner, guest = (Ed25519PrivateKey.from_private_bytes(repeated(i)) for i in (1, 2))
    server, device = (key.public_key().public_bytes_raw().hex() for key in (owner, guest))
    user = max(2, int.from_bytes(digest(bytes.fromhex(device))[:4], "big"))
    room, generation = 81, 0xF001020304050607
    clock, seq, nonce = 1_700_000_000_000, 1, 0xEEAABBCCDDEEFF00
    stream, epoch = 0xCC21222324252627, 0xDD10111213141516
    server_addr, guest_addr = {"lan": "127.0.0.1:45000"}, {"lan": "127.0.0.1:45001"}
    secret = repeated(4)
    offer = dict(server=server, name="Arcade", policy="isolated", route=server_addr,
                 token=encode(repeated(3)), expires=0, single=True, scope=room)
    invite = "P2P2-" + encode(pack(sign(owner, "invite", offer)))

    def card(key, address, scope):
        subject = dict(server=server, device=key.public_key().public_bytes_raw().hex())
        return dict(
            proof=sign(owner, "permit", dict(**subject, scope=scope)),
            route=sign(key, "route", dict(**subject, counter=1, route=address)),
        )

    host_card = card(owner, server_addr, 0)
    guest_card = card(guest, guest_addr, room)
    entry = pack(dict(id=room, name="Jogo", icon=1, kind="voice", generation=generation))
    charter = dict(server=server, revision=1, name="Arcade", icon=0, policy="isolated",
                   channels=[dict(id=room, hash=encode(digest(entry)))], banned=[])
    catalog = dict(seal=sign(owner, "charter", charter), entries=[entry.decode()])
    profile = dict(name="João", avatar=3)
    video = dict(user=user, quality=dict(height=720, fps=30), audio=False,
                 demo=True, since=clock, stream=stream)
    presence = dict(profile=profile, room=room, mic=True, deaf=False, watching=False,
                    help="never", mbps=0, live=video)
    post = dict(post=dict(profile=profile, text="Olá 🌙"))
    note = dict(server=server, room=room, generation=generation, author=device,
                nonce=nonce, created=clock, revision=1, change=post)
    event = dict(proof=guest_card["proof"], body=sign(guest, "history", note))
    mid = max(1, prefix(bytes.fromhex(device) + struct.pack(">QQQ", generation, nonce, clock)))
    fingerprint = prefix(event["body"]["sig"].encode())
    plan = dict(room=room, stream=stream, epoch=epoch, first_seq=seq,
                via=device, forward=[], secret=encode(secret))
    enroll = dict(t="enroll", token=offer["token"])
    def photo_update(version, photo):
        body = dict(server=server, device=device, version=version, photo=photo)
        return dict(t="photo_update", update=sign(guest, "profile-photo", body))

    def sound_update(key, revision, **change):
        author = key.public_key().public_bytes_raw().hex()
        body = dict(server=server, author=author, revision=revision, change=change)
        return dict(t="sound_update", update=sign(key, "soundboard", body))

    # One padded 20 ms stereo Opus silence packet with 480 audible frames.
    clip = struct.pack("<I", 480) + bytes([0xff, 0x41, 235, 0xff, 0xfe]) + bytes(235)
    labels = dict(name="Rufar", category="Trilha", icon=dict(emoji=3))
    sound = dict(labels=labels, frames=480, hash=encode(digest(clip)))
    controls = [
        enroll, dict(t="grant", owner=host_card, proof=guest_card["proof"], catalog=catalog),
        dict(t="refuse"), dict(t="hello", card=guest_card), dict(t="welcome", card=host_card),
        dict(t="directory", catalog=catalog), dict(t="presence", state=presence),
        dict(t="find", target=device), dict(t="peers", cards=[guest_card]),
        dict(t="have", room=room, generation=generation, fingerprints=[fingerprint]),
        dict(t="history", room=room, events=[event], fresh=True),
        dict(t="typing", room=room), dict(t="direct", note=dict(say=dict(id=7, text="OK"))),
        dict(t="ping", nonce=nonce), dict(t="pong", nonce=nonce, clock=clock),
        dict(t="plan", assignment=plan), dict(t="fallback", stream=stream, epoch=epoch),
        dict(t="cut", stream=stream),
        dict(t="away", away=True),
        dict(t="roster", members=[dict(device=device, scope=0, profile=profile, status="offline")]),
        dict(t="ping", nonce=int.from_bytes(b"dTpic001", "big")),
        photo_update(clock, dict(png=encode(digest(decode(PHOTO))))),
        dict(t="photo_get", version=clock),
        dict(t="photo_data", version=clock, png=PHOTO),
        photo_update(clock + 1, "removed"),
        dict(t="ping", nonce=int.from_bytes(b"dTpic002", "big")),
        dict(t="photo_cached", author=device, available=True,
             update=photo_update(clock, dict(png=encode(digest(decode(PHOTO)))))["update"]),
        dict(t="photo_cache_get", author=device, version=clock),
        dict(t="photo_cache_data", author=device, version=clock, png=PHOTO),
        dict(t="photo_cached", author=device, available=False,
             update=photo_update(clock + 1, "removed")["update"]),
        dict(t="ping", nonce=int.from_bytes(b"dTsnd001", "big")),
        sound_update(owner, clock, kind="rules", permissions=dict(edit=False, broadcast=True)),
        sound_update(guest, clock, kind="category", name="Trilha"),
        sound_update(guest, clock + 1, kind="slot", slot=0, sound=sound),
        dict(t="sound_get", slot=0, revision=clock + 1, request=44),
        dict(t="sound_chunk", request=44, offset=0, data=encode(clip)),
        dict(t="sound_edit", slot=0, revision=clock + 1, labels=dict(labels, name="Tambor")),
        dict(t="ping", nonce=int.from_bytes(b"dTsnd002", "big")),
        dict(t="sound_cached", author=device, available=True,
             update=sound_update(guest, clock + 1, kind="slot", slot=0, sound=sound)["update"]),
        dict(t="sound_cache_get", author=device, slot=0, revision=clock + 1, request=45),
        dict(t="sound_chunk", request=45, offset=0, data=encode(clip)),
        dict(t="sound_play", room=room, author=device, slot=0, revision=clock + 1),
        sound_update(guest, clock + 2, kind="slot", slot=0, sound=None),
        dict(t="sound_cached", author=device, available=False,
             update=sound_update(guest, clock + 2, kind="slot", slot=0, sound=None)["update"]),
        dict(t="ping", nonce=int.from_bytes(b"dTsnd003", "big")),
        dict(t="sound_shared", proof=guest_card["proof"], available=True,
             update=sound_update(guest, clock + 1, kind="slot", slot=0, sound=sound)["update"]),
        dict(t="sound_miss", request=46),
        dict(t="sound_cancel", request=48),
        dict(t="sound_pause", room=room, author=device, slot=0, revision=clock + 1, paused=True),
        dict(t="sound_pause", room=room, author=device, slot=0, revision=clock + 1, paused=False),
        dict(t="sound_shared", proof=guest_card["proof"], available=False,
             update=sound_update(guest, clock + 2, kind="slot", slot=0, sound=None)["update"]),
    ]
    # A 4 x 3 violet baseline JPEG with no private metadata.
    jpg = (
        "_9j_4AAQSkZJRgABAQAAAQABAAD_2wBDAAUDBAQEAwUEBAQFBQUGBwwIBwcHBw8LCwkMEQ8SEhEPERETFhwX"
        "ExQaFRERGCEYGh0dHx8fExciJCIeJBweHx7_2wBDAQUFBQcGBw4ICA4eFBEUHh4eHh4eHh4eHh4eHh4eHh4e"
        "Hh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh7_wAARCAADAAQDASIAAhEBAxEB_8QAFQABAQAAAAAA"
        "AAAAAAAAAAAAAAX_xAAUEAEAAAAAAAAAAAAAAAAAAAAA_8QAFQEBAQAAAAAAAAAAAAAAAAAAAwf_xAAUEQEA"
        "AAAAAAAAAAAAAAAAAAAA_9oADAMBAAIRAxEAPwCEAuBn_9k"
    )
    image = dict(hash=encode(digest(decode(jpg))), size=len(decode(jpg)))
    gallery = dict(server=server, revision=1, images=[image],
                   display=dict(slides=[image["hash"], "aurora"], seconds=30, since=clock, shade=10))
    controls += [
        dict(t="ping", nonce=int.from_bytes(b"dTwal002", "big")),
        dict(t="wall", frame=dict(kind="propose", serial=8, image=image)),
        dict(t="wall", frame=dict(kind="withdraw", serial=8)),
        dict(t="wall", frame=dict(kind="review", seen=8, pending=[])),
        dict(t="wall", frame=dict(kind="propose", serial=9, image=image)),
        dict(t="wall", frame=dict(kind="get", request=47, hash=image["hash"], serial=9)),
        dict(t="wall", frame=dict(kind="chunk", request=47, offset=0, data=jpg)),
        dict(t="wall", frame=dict(kind="review", seen=9, pending=[9])),
        dict(t="wall", frame=dict(kind="catalog", update=sign(owner, "wall-gallery", gallery))),
        dict(t="wall", frame=dict(kind="have", revision=1, available=1)),
        dict(t="wall", frame=dict(kind="review", seen=9, pending=[])),
        dict(t="ping", nonce=int.from_bytes(b"dTsrv001", "big")),
        dict(t="server_image", proof=sign(owner, "server-image", dict(
            charter_signature=catalog["seal"]["sig"], image=encode(bytes([146, 102, 255, 255]) * 48 * 48)))),
    ]
    # The file feature is offered on the authenticated link. Pin only
    # synthetic data and leave all earlier documents byte-identical.
    controls += [
        dict(t="ping", nonce=int.from_bytes(b"dTatt001", "big")),
        dict(t="attachment", frame=dict(kind="get", room=room, message=mid, request=53)),
        dict(t="attachment", frame=dict(kind="data", request=53, offset=0, data=encode(b"fixture"))),
        dict(t="attachment", frame=dict(kind="get", room=0, message=81, request=54)),
        dict(t="attachment", frame=dict(kind="missing", request=54)),
        dict(t="attachment", frame=dict(kind="cancel", request=53)),
    ]
    def feedback(key, card, icons, pinned):
        change = dict(feedback=dict(icons=icons, pinned=pinned))
        return dict(proof=card["proof"], body=sign(key, "history", dict(note, change=change)))

    controls += [
        dict(t="ping", nonce=int.from_bytes(b"dTfdb001", "big")),
        dict(t="feedback", room=room, frame=dict(kind="have", generation=generation, fingerprints=[])),
        dict(t="feedback", room=room, frame=dict(kind="update", events=[
            feedback(owner, host_card, [6, 95], True),
            feedback(guest, guest_card, [95], False),
        ])),
        dict(t="direct", note=dict(react=dict(id=81, icon=95))),
    ]
    third = Ed25519PrivateKey.from_private_bytes(repeated(3))
    members = sorted([server, device, third.public_key().public_bytes_raw().hex()])
    group = encode(digest(b"Manga/private/group/1/" + bytes.fromhex(server + "".join(members))))
    controls += [
        dict(t="ping", nonce=int.from_bytes(b"dTgrp001", "big")),
        dict(t="group", members=members, note=dict(say=dict(id=82, text="Olá, grupo!"))),
        dict(t="attachment", frame=dict(kind="get", group=group, room=0, message=82, request=55)),
    ]
    fourth = Ed25519PrivateKey.from_private_bytes(repeated(4))
    group_sample = group_delivery(server, (guest, third, fourth), controls, profile, clock)
    # The two-piece fixture carries only the last piece and its witness.
    # The first piece is 512 KiB of zeros.
    file_id = dict(author=device, slot=3, revision=clock)
    left = digest(bytes(1 + 512 * 1024))
    tail = b"fixture"
    root = digest(bytes([1]) + left + digest(bytes([0]) + tail))
    metadata = dict(name="Ícone.bin", size=512 * 1024 + len(tail), by=profile["name"],
                    when=clock, root=encode(root))

    def announcement(identifier, file):
        listing = dict(server=server, id=identifier, file=file)
        return dict(kind="announce", permit=guest_card["proof"], update=sign(guest, "hub-file", listing))

    controls.append(dict(t="ping", nonce=int.from_bytes(b"dThub001", "big")))
    controls.extend(dict(t="hub", frame=frame) for frame in [
        announcement(file_id, metadata),
        dict(kind="have", id=file_id, parts=dict(front=2, back=0, seed=True)),
        dict(kind="have", id=file_id, parts=dict(front=0, back=1, seed=False)),
        dict(kind="get", id=file_id, request=56, piece=1),
        dict(kind="data", request=56, offset=0, proof=encode(left), data=encode(tail)),
        dict(kind="cancel", request=57),
        dict(kind="reject", request=58),
        dict(kind="have", id=file_id, parts=None),
        announcement(dict(file_id, revision=clock + 1), None),
    ])
    voice = struct.pack(">BIQQQ", 1, room, 0, seq, clock) + decode(OPUS)
    header = struct.pack(">BIQQQQ", 2, room, stream, epoch, seq, clock)
    clear = struct.pack(">BI", 1, len(decode(INIT))) + decode(INIT) + decode(PICTURE)
    iv = struct.pack(">IQ", 0, seq)
    packet = header + ChaCha20Poly1305(secret).encrypt(iv, clear, header)
    signed = guest.sign(message("video", digest(bytes.fromhex(server) + packet)))
    return dict(
        draft=2, warning="Public test keys. Never deploy or reuse.",
        server=server, device=device, short_id=user, message_id=mid,
        fingerprint=fingerprint, invitation=invite,
        noise=noise_fixture(owner, guest, enroll),
        noise_quic=noise_fixture(owner, guest, enroll, True, voice, packet + signed),
        group_delivery=group_sample, control=controls,
        voice=encode(voice), video=encode(packet + signed),
        flv_init=INIT, flv_frame=PICTURE,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    raw = (json.dumps(vectors(), ensure_ascii=False, indent=2) + "\n").encode()
    if args.write:
        TARGET.write_bytes(raw)
    check(TARGET.read_bytes() == raw)
    print("OK: identical draft 2 test vectors")
