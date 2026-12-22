"""Rebuild the public JSON Schema from the draft's control and document types."""

import argparse
import json
from pathlib import Path

TARGET = Path(__file__).resolve().parents[1] / "docs/protocol/schema.json"


def ref(name):
    return {"$ref": "#/$defs/" + name}


def choice(*items):
    return {"oneOf": list(items)}


def array(item, maximum, minimum=0):
    return {"type": "array", "minItems": minimum, "maxItems": maximum, "items": item}


def obj(**fields):
    return {
        "type": "object", "required": list(fields),
        "additionalProperties": False, "properties": fields,
    }


def string(limit, pattern=None):
    spec = {"type": "string", "minLength": 1, "maxLength": limit}
    if pattern:
        spec["pattern"] = pattern
    return spec


def number(high, low=0):
    return {"type": "integer", "minimum": low, "maximum": high}


def operation(tag, **fields):
    return obj(t={"const": tag}, **fields)


def document(limit):
    return obj(data=string((4 * limit + 2) // 3, "^[A-Za-z0-9_-]+$"),
               sig=string(86, "^[A-Za-z0-9_-]{86}$"))


def schema():
    u32, u64 = 2**32 - 1, 2**64 - 1
    scope, room, seq = number(u32), number(u32, 1), number(u64, 1)
    flag, null = {"type": "boolean"}, {"type": "null"}
    name, body, icon = string(24), string(1500), number(7)
    key, digest = ref("Key"), ref("Digest")
    policy = {"enum": ["isolated", "hybrid", "community"]}
    reaction = number(95)
    lan = string(21, r"^(?:[0-9]{1,3}\.){3}[0-9]{1,3}:[0-9]{4,5}$")
    package = dict(server=key, edit=seq, details=ref("HubDetails"), by=name, when=seq,
                   count=number(4096, 1), length=number(1048576, 1), digest=digest)
    public_package = obj(id=ref("HubId"), **package)
    public_package["properties"]["retired"] = document(2048)
    private_id = dict(author=key, slot=number(u64, 256), revision={"const": 1})
    audience = ref("HubAudience")
    tag = string(22, "^[A-Za-z0-9_-]{22}$")
    envelope = obj(data=string(16384, "^[A-Za-z0-9_-]+$"), tags=array(choice(tag, null), 9, 2))
    receipts = dict(array(obj(by=key, tags=array(tag, 9, 2)), 9), uniqueItems=True)
    members = dict(array(key, 10, 3), uniqueItems=True)
    group_post = dict(server=key, group=digest, by=key, id=seq, time=seq)
    definitions = {
        "Key": string(64, "^[a-f0-9]{64}$"),
        "Digest": string(43, "^[A-Za-z0-9_-]{43}$"),
        "Route": choice(obj(lan=lan), obj(quic=string(11, "^[A-Za-z0-9_-]{11}$"))),
        "Profile": obj(name=name, avatar=icon),
        "GroupLetter": choice(
            obj(**group_post, version=seq, body=obj(kind={"const": "message"}, profile=ref("Profile"), text=body)),
            obj(**group_post, version=number(u64, 2), body=obj(kind={"const": "remove"})),
            obj(**group_post, version=seq, body=obj(kind={"const": "reactions"}, owner=key,
                                                 icons=dict(array(reaction, 14), uniqueItems=True)))),
        "GroupFrame": choice(
            obj(kind={"const": "deliver"}, message=envelope, receipts=receipts),
            obj(kind={"const": "confirm"}, token=digest, receipts=receipts)),
        "SoundLabels": obj(name=string(32), category=string(36),
                           icon=choice(obj(emoji=number(15)),
                                       obj(photo=string(21846, "^[A-Za-z0-9_-]{21846}$")))),
        "SoundTrack": obj(labels=ref("SoundLabels"), frames=number(2880000, 1), hash=digest),
        "SoundUpdate": obj(server=key, author=key, revision=seq, change=choice(
            obj(kind={"const": "rules"}, permissions=obj(edit=flag, broadcast=flag)),
            obj(kind={"const": "category"}, name=string(36)),
            obj(kind={"const": "slot"}, slot=number(127), sound=choice(ref("SoundTrack"), null)))),
        "PhotoUpdate": obj(server=key, device=key, version=seq,
                           photo=choice({"const": "removed"}, obj(png=digest))),
        "ServerPicture": obj(charter_signature=string(86, "^[A-Za-z0-9_-]{86}$"),
                             image=string(12288, "^[A-Za-z0-9_-]{12288}$")),
        "WallFile": obj(hash=digest, size=number(1024 * 1024, 1)),
        "WallDisplay": obj(slides=array(choice(digest, {"enum": ["manga", "aurora", "farol", "vale"]}), 12, 1),
                           seconds={"enum": [5, 10, 30, 60, 300]}, since=seq, shade=number(70)),
        "WallGallery": obj(server=key, revision=seq, images=array(ref("WallFile"), 24),
                           display=choice(ref("WallDisplay"), null)),
        "HubId": obj(author=key, slot=number(255), revision=seq),
        "HubAudience": dict(array(key, 10, 2), uniqueItems=True),
        "HubPrivateId": obj(**private_id),
        "HubMemberId": choice(obj(author=key, slot=number(255), revision=seq, file=number(4096, 1)),
                              obj(**private_id, file=number(4096, 1))),
        "HubDetails": obj(title=string(80), description=dict(string(300), minLength=0),
                          category={"enum": ["games", "video", "audio", "documents", "other"]},
                          tags=dict(string(60), minLength=0)),
        "HubPackage": choice(public_package, obj(id=ref("HubPrivateId"), audience=audience, **package)),
        "HubIndex": array(obj(path=string(1024), size=number(u64), root=digest), 4096, 1),
        "HubFile": obj(name=string(255), size=number(u64), by=name, when=seq, root=digest),
        "HubListing": choice(
            obj(server=key, id=ref("HubId"), file=choice(ref("HubFile"), null)),
            obj(server=key, id=obj(author=key, slot=number(u64, 256), revision={"const": 2}),
                audience=audience, file=null)),
        "HubParts": obj(front=number(2**45), back=number(2**45), seed=flag),
        "HubFrame": choice(
            obj(kind={"const": "announce"}, permit=document(512), update=document(2048)),
            obj(kind={"const": "package"}, permit=document(512), update=document(4096)),
            obj(kind={"const": "index"}, id=choice(ref("HubId"), ref("HubPrivateId")), page=number(21),
                data=string(65536, "^[A-Za-z0-9_-]+$")),
            obj(kind={"const": "coverage"}, id=ref("HubMemberId"),
                parts=array(choice(ref("HubParts"), null), 128, 1)),
            obj(kind={"const": "have"}, id=ref("HubId"), parts=choice(ref("HubParts"), null)),
            obj(kind={"const": "get"}, id=choice(ref("HubId"), ref("HubMemberId")),
                request=seq, piece=number(2**45 - 1)),
            obj(kind={"const": "cancel"}, request=seq),
            obj(kind={"const": "reject"}, request=seq),
            obj(kind={"const": "data"}, request=seq, offset={"const": 0},
                proof=dict(string(1920, "^[A-Za-z0-9_-]*$"), minLength=0),
                data=dict(string(87382, "^[A-Za-z0-9_-]*$"), minLength=0)),
            obj(kind={"const": "data"}, request=seq,
                offset=dict(number(458752, 65536), multipleOf=65536), proof=null,
                data=string(87382, "^[A-Za-z0-9_-]+$"))),
        "AttachmentFrame": choice(
            obj(kind={"const": "get"}, room=scope, message=seq, request=seq),
            obj(kind={"const": "get"}, group=digest, room={"const": 0}, message=seq, request=seq),
            obj(kind={"const": "data"}, request=seq, offset=number(10 * 1024 * 1024 - 1),
                data=string(65536, "^[A-Za-z0-9_-]+$")),
            obj(kind={"const": "cancel"}, request=seq),
            obj(kind={"const": "missing"}, request=seq)),
        "WallFrame": choice(
            obj(kind={"const": "catalog"}, update=document(8192)),
            obj(kind={"const": "have"}, revision=seq, available=number(2**24 - 1)),
            obj(kind={"const": "propose"}, serial=seq, image=ref("WallFile")),
            obj(kind={"const": "withdraw"}, serial=seq),
            obj(kind={"const": "review"}, seen=number(u64), pending=array(seq, 12)),
            obj(kind={"const": "get"}, request=seq, hash=digest, serial=number(u64)),
            obj(kind={"const": "chunk"}, request=seq, offset=number(1024 * 1024 - 1),
                data=string(16384, "^[A-Za-z0-9_-]+$"))),
        "Offer": obj(server=key, name=name, policy=policy, route=ref("Route"),
                     token=digest, expires=number(u64), single=flag, scope=scope),
        "SignedOffer": document(920),
        "Permit": obj(server=key, device=key, scope=scope),
        "Advert": obj(server=key, device=key, counter=seq, route=ref("Route")),
        "Card": obj(proof=document(512), route=document(512)),
        "Channel": obj(id=room, name=name, icon=icon,
                       kind={"enum": ["voice", "text"]}, generation=seq),
        "Charter": obj(server=key, revision=seq, name=name, icon=icon, policy=policy,
                       channels=array(obj(id=room, hash=digest), 24, 1), banned=array(key, 256)),
        "Catalog": obj(seal=document(32768), entries=array(string(512), 24)),
        "Quality": obj(height={"enum": [720, 1080, 1440]}, fps={"enum": [30, 60]}),
        "Broadcast": obj(user=room, quality=ref("Quality"), audio=flag,
                         demo=flag, since=number(u64), stream=seq),
        "Screen": obj(user=room, stream=seq),
        "Listing": obj(device=key, scope=scope, profile=ref("Profile"),
                       status={"enum": ["online", "away", "offline"]}),
        "Presence": obj(profile=ref("Profile"), room=scope, mic=flag, deaf=flag, watching=flag,
                        help={"enum": ["never", "viewing", "blind"]},
                        mbps=number(200), live=choice(ref("Broadcast"), null)),
        "Note": obj(server=key, room=room, generation=seq, author=key, nonce=seq,
                    created=seq, revision=number(u32, 1), change=ref("Change")),
        "Change": choice(obj(post=obj(profile=ref("Profile"), text=body)),
                         {"const": "erase"}, obj(vote=obj(mask=number(63))),
                         obj(feedback=obj(icons=dict(array(number(95, 6), 8), uniqueItems=True),
                                          pinned=flag))),
        "FeedbackFrame": choice(
            obj(kind={"const": "have"}, generation=seq, fingerprints=array(number(u64), 256)),
            obj(kind={"const": "update"}, events=array(ref("Event"), 3, 1)),
        ),
        "Event": obj(proof=document(512), body=document(7168)),
        "Whisper": choice(
            obj(say=obj(id=seq, text=body)), obj(edit=obj(id=seq, text=body)),
            obj(react=obj(id=seq, icon=reaction)), obj(remove=obj(id=seq)), {"const": "typing"}
        ),
        "Assignment": obj(room=room, stream=seq, epoch=seq, first_seq=seq,
                          via=key, forward=array(key, 3), secret=choice(digest, null)),
    }
    # Draft-1 peers never see the extension unless they offer it first.
    presence = definitions["Presence"]
    presence["properties"]["screen"] = ref("Screen")
    presence["if"] = {"required": ["screen"]}
    presence["then"] = {"properties": {"room": room, "watching": {"const": True}}}
    ops = [
        operation("enroll", token=digest),
        operation("grant", owner=ref("Card"), proof=document(512), catalog=ref("Catalog")),
        operation("refuse"), operation("hello", card=ref("Card")),
        operation("welcome", card=ref("Card")),
        operation("directory", catalog=ref("Catalog")),
        operation("presence", state=ref("Presence")),
        operation("away", away=flag), operation("roster", members=array(ref("Listing"), 95)),
        operation("sound_update", update=document(23 * 1024)),
        operation("sound_edit", slot=number(127), revision=seq, labels=ref("SoundLabels")),
        operation("sound_get", slot=number(127), revision=seq, request=seq),
        operation("sound_cached", author=key, update=document(23 * 1024), available=flag),
        operation("sound_shared", proof=document(512), update=document(23 * 1024), available=flag),
        operation("sound_miss", request=seq),
        operation("sound_cancel", request=seq),
        operation("sound_cache_get", author=key, slot=number(127), revision=seq, request=seq),
        operation("sound_play", room=room, author=key, slot=number(127), revision=seq),
        operation("sound_pause", room=room, author=key, slot=number(127), revision=seq, paused=flag),
        operation("sound_chunk", request=seq, offset=number(720243),
                  data=string(16384, "^[A-Za-z0-9_-]+$")),
        operation("server_image", proof=document(13 * 1024)),
        operation("photo_update", update=document(384)),
        operation("hub", frame=ref("HubFrame")),
        operation("attachment", frame=ref("AttachmentFrame")),
        operation("feedback", room=room, frame=ref("FeedbackFrame")),
        operation("wall", frame=ref("WallFrame")),
        operation("photo_get", version=seq),
        operation("photo_data", version=seq, png=string(98304, "^[A-Za-z0-9_-]+$")),
        operation("photo_cached", author=key, update=document(384), available=flag),
        operation("photo_cache_get", author=key, version=seq),
        operation("photo_cache_data", author=key, version=seq,
                  png=string(98304, "^[A-Za-z0-9_-]+$")),
        operation("find", target=key), operation("peers", cards=array(ref("Card"), 11)),
        operation("have", room=room, generation=seq, fingerprints=array(number(u64), 456)),
        operation("history", room=room, events=array(ref("Event"), 3), fresh=flag),
        operation("typing", room=room), operation("direct", note=ref("Whisper")),
        operation("group", members=members, note=ref("Whisper")),
        operation("group_sync", members=members, frame=ref("GroupFrame")),
        operation("ping", nonce=number(u64)), operation("pong", nonce=number(u64), clock=number(u64)),
        operation("plan", assignment=ref("Assignment")),
        operation("fallback", stream=seq, epoch=seq), operation("cut", stream=seq),
    ]
    return {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "dTalk Draft 2 control object",
        "description": ("Structural checks only. Apply the specification's byte lengths, "
                        "canonical encodings, cryptographic checks and authorization separately."),
        "$defs": definitions,
        "oneOf": ops,
    }


def render():
    # Keep each independently generated production on its own line.
    value = schema()
    prod = value.pop("oneOf")
    defs = value.pop("$defs")
    return (
        json.dumps(value, indent=2)[:-2] + ',\n  "$defs": {\n'
        + ",\n".join(f'    "{k}": {json.dumps(v)}' for k, v in defs.items())
        + '\n  },\n  "oneOf": [\n'
        + ",\n".join("    " + json.dumps(op) for op in prod)
        + "\n  ]\n}\n"
    ).encode("utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    if args.write:
        TARGET.write_bytes(render())
    if TARGET.read_bytes().replace(b"\r\n", b"\n") != render():
        raise SystemExit("Stale protocol schema")
    print("OK: schema matches the draft definitions")
