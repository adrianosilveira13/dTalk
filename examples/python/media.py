"""Two-way media interop with the isolated Rust media_echo fixture.

No audio device, decoder process or file output. Keys and stream identifiers are
fresh. Only the known black H.264 keyframe and the 10 ms test tone are reused.
"""

import socket
from hashlib import sha256
from secrets import randbits, token_bytes
from struct import Struct, pack

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305

from interop import PROFILE, enroll, identify, invitation, now, run
from vectors import INIT, OPUS, PICTURE
from wire import Link, check, decode, encode, message, parse

VOICE = Struct(">BIQQQ")
VIDEO = Struct(">BIQQQQ")
QUALITY = {"height": 720, "fps": 30}


def keyframe():
    init = decode(INIT)
    return pack(">BI", 1, len(init)) + init + decode(PICTURE)


def signed_input(server, packet):
    return message("video", sha256(bytes.fromhex(server) + packet).digest())


def publish(link, key, server, device, room, stream):
    secret, epoch, seq = token_bytes(32), randbits(64) or 1, 1
    link.send("plan", assignment=dict(room=room, stream=stream, epoch=epoch, first_seq=seq,
                                      via=device, forward=[], secret=encode(secret)))
    link.send_frame(VOICE.pack(1, room, 0, seq, now()) + decode(OPUS))
    header = VIDEO.pack(2, room, stream, epoch, seq, now())
    nonce = pack(">IQ", 0, seq)
    packet = header + ChaCha20Poly1305(secret).encrypt(nonce, keyframe(), header)
    link.send_frame(packet + key.sign(signed_input(server, packet)))


def presence(link, room, live=None, mic=True, screen=None):
    state = dict(profile=PROFILE, room=room, mic=mic, deaf=False, watching=screen is not None,
                 help="never", mbps=0, live=live)
    if screen is not None:
        state["screen"] = screen
    link.send("presence", state=state)


def verify_audio(frame, room):
    check(30 <= len(frame) <= 429)
    kind, channel, stream, seq, sent = VOICE.unpack_from(frame)
    check((kind, channel, stream, seq) == (1, room, 0, 1) and sent > 0)
    # This fixture re-encodes at 48 kbit/s. Expect one mono 10 ms CELT
    # frame (Opus config 18, 22, 26 or 30, count code 0).
    opus = frame[VOICE.size:]
    check(len(opus) == 60 and opus[0] & 7 == 0 and opus[0] >> 3 in (18, 22, 26, 30))


def verify_video(frame, server, plan):
    check(len(frame) == VIDEO.size + len(keyframe()) + 16 + 64)
    kind, room, stream, epoch, seq, sent = VIDEO.unpack_from(frame)
    check((kind, room, stream) == (2, plan["room"], plan["stream"]))
    check(epoch == plan["epoch"] and seq == plan["first_seq"] and sent > 0)
    packet, signature = frame[:-64], frame[-64:]
    origin = Ed25519PublicKey.from_public_bytes(bytes.fromhex(server))
    origin.verify(signature, signed_input(server, packet))
    cipher = ChaCha20Poly1305(decode(plan["secret"]))
    nonce = pack(">IQ", 0, seq)
    clear = cipher.decrypt(nonce, packet[VIDEO.size:], packet[:VIDEO.size])
    # Require the exact known plaintext. A general decoder also needs size,
    # codec, rate and FLV tag validation before rendering arbitrary frames.
    check(clear == keyframe())


def exchange(link, key, server, device, room):
    ours = randbits(64) or 1
    started = sent = stopped = audio = video = offered = False
    user = max(2, int.from_bytes(sha256(bytes.fromhex(device)).digest()[:4], "big"))
    offer = int.from_bytes(b"dTview01", "big")
    link.send("ping", nonce=offer)
    remote = plan = None
    for _ in range(64):
        frame = link.receive_frame()
        if frame[0] == 0:
            msg = parse(frame[1:])
            if msg["t"] == "ping":
                link.send("pong", nonce=msg["nonce"], clock=now())
                offered |= msg["nonce"] == offer
            elif msg["t"] == "presence":
                state = msg["state"]
                if not started and (state["room"] == 0 or not state["mic"]):
                    continue
                check(state["room"] == room and state["mic"] and not state["deaf"])
                check(offered and state["watching"] == ("screen" in state))
                live = state["live"]
                if not started:
                    check(live is None and not state["watching"])
                    ours_live = dict(user=user, quality=QUALITY, audio=False, demo=True,
                                     since=now(), stream=ours)
                    presence(link, room, live=ours_live)
                    started = True
                elif state["watching"] and not sent:
                    check(state["screen"] == dict(user=user, stream=ours))
                    publish(link, key, server, device, room, ours)
                    sent = True
                elif live:
                    check(stopped and live["user"] == 1 and live["stream"] not in (0, ours))
                    check(live["quality"] == QUALITY and live["demo"] and not live["audio"])
                    remote = live["stream"]
                    presence(link, room, screen=dict(user=1, stream=remote))
            elif msg["t"] == "cut":
                check(sent and not stopped and msg["stream"] == ours)
                stopped = True
                presence(link, room)
            elif msg["t"] == "plan":
                check(remote and not plan)
                plan = msg["assignment"]
                check(plan["stream"] == remote and plan["room"] == room)
                check(plan["first_seq"] == 1 and plan["epoch"] > 0)
                check(plan["via"] == server and plan["forward"] == [])
                check(len(decode(plan["secret"])) == 32)
                presence(link, room, mic=False, screen=dict(user=1, stream=remote))
        elif frame[0] == 1:
            check(plan and not audio)
            verify_audio(frame, room)
            audio = True
        else:
            check(plan and not video)
            verify_video(frame, server, plan)
            video = True
        if audio and video:
            presence(link, room, mic=False)
            return
    raise TimeoutError("expected echoed audio and video")


def exercise(code, port):
    offer, addr = invitation(code)
    server = offer["server"]
    key = Ed25519PrivateKey.generate()
    device = key.public_key().public_bytes_raw().hex()
    with socket.create_connection(addr, timeout=5) as stream:
        link = Link(stream, server, key)
        proof, room = enroll(link, offer, device, "voice")
        identify(link, offer, key, proof, port)
        exchange(link, key, server, device, room["id"])
        stream.shutdown(socket.SHUT_WR)


if __name__ == "__main__":
    run("media_echo", exercise, __doc__)
    print("OK: two-way Opus, signed and encrypted H.264, owner stop and role change")
