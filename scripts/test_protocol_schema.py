"""Validate structural grammar using the public vectors. Requires jsonschema 4."""

import base64
import json
import unittest

from jsonschema import Draft202012Validator, ValidationError
from protocol_schema import TARGET, schema


def decode(value):
    return json.loads(base64.urlsafe_b64decode(value + "=" * (-len(value) % 4)))


class SchemaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.public = json.loads(TARGET.read_bytes())
        cls.fixtures = json.loads((TARGET.parents[2] / "mesh/tests/vectors.json").read_bytes())
        cls.validator = Draft202012Validator(cls.public)

    def document(self, name, obj):
        # Reuse the same local $defs for independent document validation.
        self.validator.evolve(schema={"$defs": self.public["$defs"],
                                      "$ref": "#/$defs/" + name}).validate(obj)

    def test_operations(self):
        self.assertEqual(schema(), self.public)
        self.validator.check_schema(self.public)
        ops = self.fixtures["control"]
        tags = {spec["properties"]["t"]["const"] for spec in self.public["oneOf"]}
        self.assertEqual(tags, {op["t"] for op in ops})
        for op in ops:
            self.validator.validate(op)
            self.assertFalse(self.validator.is_valid(dict(op, unsupported=1)))

    def test_feedback(self):
        frames = [op["frame"] for op in self.fixtures["control"] if op["t"] == "feedback"]
        self.assertEqual([f["kind"] for f in frames], ["have", "update"])
        for event in frames[1]["events"]:
            self.document("Note", decode(event["body"]["data"]))
        for icons in ([-1], [0], [5], [96], [7, 7], list(range(6, 15))):
            with self.assertRaises(ValidationError):
                self.document("Change", dict(feedback=dict(icons=icons, pinned=False)))
        for bad in (dict(frames[0], fingerprints=[1]*257), dict(frames[0], generation=0),
                    dict(frames[1], events=[]), dict(frames[1], events=frames[1]["events"]*2)):
            self.assertFalse(self.validator.is_valid(dict(t="feedback", room=1, frame=bad)))

    def test_private_group(self):
        group = next(op for op in self.fixtures["control"] if op["t"] == "group")
        keys = group["members"]
        self.assertEqual(keys, sorted(keys))
        for members in [keys[:2], keys + keys[:1], ["a" * 63] + keys,
                        [format(i, "064x") for i in range(11)]]:
            self.assertFalse(self.validator.is_valid(dict(group, members=members)))
        for note in [None, "unknown", dict(say=dict(id=0, text="Hi"))]:
            self.assertFalse(self.validator.is_valid(dict(group, note=note)))
        frame = next(op["frame"] for op in self.fixtures["control"]
                     if op["t"] == "attachment" and "group" in op["frame"])
        for invalid in (dict(frame, room=1), dict(frame, group=None), dict(frame, group=keys[0]),
                        dict(frame, group="A"*42), dict(frame, group="!"*43)):
            self.assertFalse(self.validator.is_valid(dict(t="attachment", frame=invalid)))

    def test_group_delivery(self):
        post, confirmation = (op for op in self.fixtures["control"] if op["t"] == "group_sync")
        letter = decode(post["frame"]["message"]["data"])
        self.document("GroupLetter", letter)
        remove = dict(letter, body={"kind": "remove"})
        self.document("GroupLetter", dict(remove, version=2))
        reaction = dict(kind="reactions", owner=letter["by"], icons=[1, 48])
        self.document("GroupLetter", dict(letter, body=reaction))
        for bad in (dict(letter, version=0), remove, dict(letter, by=None), dict(letter, group=""),
                    dict(letter, body=dict(reaction, icons=[1, 1])), dict(letter, body=dict(reaction, icons=[96]))):
            with self.assertRaises(ValidationError):
                self.document("GroupLetter", bad)
        envelope = post["frame"]["message"]
        pruned = dict(envelope, tags=[None, None])
        self.document("GroupFrame", dict(post["frame"], message=pruned))
        for invalid in (dict(envelope, tags=[]), dict(envelope, tags=["x", None]),
                        dict(envelope, sig="x"*86), dict(envelope, tags=[None]*10)):
            with self.assertRaises(ValidationError):
                self.document("GroupFrame", dict(post["frame"], message=invalid))
        frame = confirmation["frame"]
        for bad in (dict(frame, token="!"), dict(frame, receipts=frame["receipts"] * 2),
                    dict(frame, receipts=[dict(frame["receipts"][0], by="")]),
                    dict(frame, receipts=[dict(frame["receipts"][0], tags=[None, None])]), dict(frame, message={})):
            self.assertFalse(self.validator.is_valid(dict(confirmation, frame=bad)))
        self.assertFalse(self.validator.is_valid(dict(post, members=post["members"][:2])))

    def test_hub(self):
        frames = [item["frame"] for item in self.fixtures["control"] if item["t"] == "hub"]
        self.assertEqual({item["kind"] for item in frames},
                         {"announce", "have", "get", "data", "cancel", "reject"})
        listing = decode(frames[0]["update"]["data"])
        self.document("HubListing", listing)
        self.document("HubListing", decode(frames[-1]["update"]["data"]))
        file = listing["file"]
        self.document("HubListing", dict(listing, file=dict(file, size=2**64 - 1)))
        self.document("HubListing", dict(listing, file=dict(file, size=0)))
        for bad in [dict(file, size=-1), dict(file, size=2**64), dict(file, path="/tmp/file"),
                    dict(file, root="short"), dict(file, name="x" * 256)]:
            with self.assertRaises(ValidationError):
                self.document("HubListing", dict(listing, file=bad))
        get = next(f for f in frames if f["kind"] == "get")
        data = next(f for f in frames if f["kind"] == "data")
        self.document("HubFrame", dict(data, data="", proof=""))
        self.document("HubFrame", dict(data, offset=65536, proof=None))
        for bad in [dict(get, request=0), dict(get, piece=2**45), dict(get, path="/tmp/file"),
                    dict(get, id=dict(get["id"], slot=256)), dict(data, offset=1, proof=None),
                    dict(data, offset=65536), dict(data, proof=None), dict(data, data="*" * 2),
                    dict(data, data="A" * 87383), dict(data, proof="A" * 1921)]:
            with self.assertRaises(ValidationError):
                self.document("HubFrame", bad)

    def test_hub_packages(self):
        announcement = next(item["frame"] for item in self.fixtures["control"]
                            if item["t"] == "hub" and item["frame"]["kind"] == "announce")
        listing = decode(announcement["update"]["data"])
        base = listing["id"]
        member = dict(base, file=1)
        meta = dict(title="Mix", description="", category="audio", tags="live")
        header = dict(server=listing["server"], id=base, edit=1, details=meta, by="DJ",
                      when=1, count=2, length=98, digest="A" * 43)
        self.document("HubPackage", header)
        self.document("HubIndex", [dict(path="mix/0.wav", size=2**64 - 1, root="A" * 43)])
        page = dict(kind="index", id=base, page=0, data="A"*65536)
        coverage = dict(kind="coverage", id=member, parts=[dict(front=1, back=0, seed=True), None])
        get = dict(kind="get", id=member, request=2, piece=0)
        for valid in [dict(announcement, kind="package"), page, coverage, get]:
            self.document("HubFrame", valid)
        for bad in [dict(page, page=22), dict(page, data="A"*65537), dict(page, id=member),
                    dict(coverage, id=base), dict(coverage, parts=[None]*129), dict(coverage, parts=[]),
                    dict(get, id=dict(base, file=0)), dict(get, id=dict(base, file=4097))]:
            with self.assertRaises(ValidationError):
                self.document("HubFrame", bad)
        for bad in [dict(header, count=4097), dict(header, edit=0), dict(header, id=member),
                    dict(header, details=dict(meta, title="")), dict(header, length=1048577)]:
            with self.assertRaises(ValidationError):
                self.document("HubPackage", bad)

    def test_private_packages(self):
        sender, other = "1" * 64, "2" * 64
        audience = [sender, other]
        private = dict(author=sender, revision=1, slot=2**64 - 1)
        header = dict(server="0" * 64, id=private, audience=audience, edit=3, by="DJ",
                      details=dict(title="Private", description="", category="audio", tags=""),
                      when=1, count=1, length=100, digest="A" * 43)
        self.document("HubPackage", header)
        member = dict(private, file=1)
        for frame in [dict(kind="index", id=private, page=0, data="AA"),
                      dict(kind="get", id=member, request=1, piece=0),
                      dict(kind="coverage", id=member, parts=[None])]:
            self.document("HubFrame", frame)
        withdrawal = dict(server="0" * 64, id=dict(private, revision=2), audience=audience, file=None)
        self.document("HubListing", withdrawal)
        for bad in [dict(header, id=dict(private, slot=255)), dict(header, audience=[sender]*2),
                    dict(header, id=dict(private, revision=2)), dict(header, audience=[sender]),
                    dict(header, retired=dict(data="A", sig="B" * 86)),
                    {k: v for k, v in header.items() if k != "audience"}]:
            with self.assertRaises(ValidationError):
                self.document("HubPackage", bad)
        for bad in [dict(withdrawal, id=private), dict(withdrawal, audience=[]),
                    dict(withdrawal, id=dict(private, slot=0)),
                    {k: v for k, v in withdrawal.items() if k != "audience"}]:
            with self.assertRaises(ValidationError):
                self.document("HubListing", bad)
        for bad in [dict(kind="have", id=private, parts=None),
                    dict(kind="get", id=private, request=1, piece=0),
                    dict(kind="coverage", id=dict(member, revision=2), parts=[None])]:
            with self.assertRaises(ValidationError):
                self.document("HubFrame", bad)

    def test_attachments(self):
        frames = [op["frame"] for op in self.fixtures["control"] if op["t"] == "attachment"]
        self.assertEqual([f["kind"] for f in frames], ["get", "data", "get", "missing", "cancel", "get"])
        self.assertEqual(frames[2]["room"], 0)
        self.assertEqual(base64.urlsafe_b64decode(frames[1]["data"] + "=="), b"fixture")
        for invalid in [dict(frames[0], message=0), dict(frames[0], request=0),
                        dict(frames[1], offset=10485760), dict(frames[1], data="A"*65537),
                        dict(frames[1], data="="), dict(frames[2], path="/tmp"),
                        dict(frames[3], request=0), dict(frames[4], request=0)]:
            self.assertFalse(self.validator.is_valid(dict(t="attachment", frame=invalid)))

    def test_optional_screen_selection(self):
        original = next(op for op in self.fixtures["control"] if op["t"] == "presence")
        state = dict(original["state"], room=1, watching=True, screen={"user": 17, "stream": 43})
        self.validator.validate(dict(original, state=state))
        for invalid in (dict(state, room=0), dict(state, watching=False),
                        dict(state, screen={"user": 17, "stream": 0}),
                        dict(state, screen={"user": 0, "stream": 43}),
                        dict(state, screen={"user": 17, "stream": 43, "title": "hidden"})):
            self.assertFalse(self.validator.is_valid(dict(original, state=invalid)))

    def test_signed_objects(self):
        outer = decode(self.fixtures["invitation"][5:])
        self.document("SignedOffer", outer)
        self.document("Offer", decode(outer["data"]))
        ops = {op["t"]: op for op in self.fixtures["control"]}
        card = ops["hello"]["card"]
        self.document("Permit", decode(card["proof"]["data"]))
        self.document("Advert", decode(card["route"]["data"]))
        catalog = ops["directory"]["catalog"]
        self.document("Charter", decode(catalog["seal"]["data"]))
        self.document("Channel", json.loads(catalog["entries"][0]))
        self.document("Note", decode(ops["history"]["events"][0]["body"]["data"]))

    def test_server_picture_is_fixed_size_and_binds_the_charter(self):
        ops = {op["t"]: op for op in self.fixtures["control"]}
        image = decode(ops["server_image"]["proof"]["data"])
        self.document("ServerPicture", image)
        self.assertEqual(image["charter_signature"], ops["directory"]["catalog"]["seal"]["sig"])
        for value in ("", image["image"][:-1], image["image"] + "B", "=" * 12288):
            with self.assertRaises(ValidationError):
                self.document("ServerPicture", dict(image, image=value))

    def test_server_gallery_and_preview(self):
        frames = [op["frame"] for op in self.fixtures["control"] if op["t"] == "wall"]
        self.assertEqual({f["kind"] for f in frames},
                         {"catalog", "have", "propose", "withdraw", "review", "get", "chunk"})
        cancel = next(f for f in frames if f["kind"] == "withdraw")
        self.document("WallFrame", cancel)
        for invalid in (dict(cancel, serial=0), dict(cancel, author=self.fixtures["device"]),
                        dict(cancel, serial=-1), {"kind": "withdraw"}):
            with self.assertRaises(ValidationError):
                self.document("WallFrame", invalid)
        rec = next(f for f in frames if f["kind"] == "catalog")
        gallery = decode(rec["update"]["data"])
        self.document("WallGallery", gallery)
        for invalid in [dict(gallery, display=dict(gallery["display"], slides=[])),
                        dict(gallery, images=gallery["images"] * 25),
                        dict(gallery, display=dict(gallery["display"], seconds=0))]:
            with self.assertRaises(ValidationError):
                self.document("WallGallery", invalid)

    def test_photo_versions_and_deletion(self):
        changes = [decode(op["update"]["data"]) for op in self.fixtures["control"]
                   if op["t"] == "photo_update"]
        self.assertEqual(len(changes), 2)
        for change in changes:
            self.document("PhotoUpdate", change)
        self.assertLess(changes[0]["version"], changes[1]["version"])
        self.assertEqual(changes[1]["photo"], "removed")
        cached = [op for op in self.fixtures["control"] if op["t"] == "photo_cached"]
        self.assertEqual([decode(op["update"]["data"]) for op in cached], changes)
        self.assertEqual([op["available"] for op in cached], [True, False])
        for op in cached:
            self.assertEqual(op["author"], changes[0]["device"])
            self.assertFalse(self.validator.is_valid(dict(op, available=1)))
            self.assertFalse(self.validator.is_valid(dict(op, author="unknown")))
        for value in ({"png": "A" * 42}, {"url": "private"}, None, "delete"):
            with self.assertRaises(ValidationError):
                self.document("PhotoUpdate", dict(changes[0], photo=value))

    def test_signed_sound_slots_and_permissions(self):
        changes = [decode(op["update"]["data"]) for op in self.fixtures["control"]
                   if op["t"] == "sound_update"]
        self.assertEqual(len(changes), 4)
        for item in changes:
            self.document("SoundUpdate", item)
        self.assertEqual(changes[0]["server"], changes[0]["author"])
        self.assertEqual(changes[2]["author"], changes[3]["author"])
        self.assertIsNone(changes[3]["change"]["sound"])
        cached = [op for op in self.fixtures["control"] if op["t"] == "sound_cached"]
        self.assertEqual([c["available"] for c in cached], [True, False])
        self.assertEqual([decode(c["update"]["data"]) for c in cached], changes[2:])
        shared = [op for op in self.fixtures["control"] if op["t"] == "sound_shared"]
        self.assertEqual([c["available"] for c in shared], [True, False])
        self.assertEqual([c["update"] for c in shared], [c["update"] for c in cached])
        paused = [op for op in self.fixtures["control"] if op["t"] == "sound_pause"]
        self.assertEqual([p["paused"] for p in paused], [True, False])
        for msg in shared:
            permit = decode(msg["proof"]["data"])
            self.document("Permit", permit)
            self.assertEqual(permit["device"], changes[2]["author"])
            self.assertEqual(permit["server"], changes[2]["server"])
            self.assertFalse(self.validator.is_valid(dict(msg, route=msg["proof"])))
            self.assertFalse(self.validator.is_valid(dict(msg, proof=None)))
        track = changes[2]["change"]["sound"]
        self.document("SoundTrack", dict(track, frames=2880000))
        for frames in (0, 2880001):
            with self.assertRaises(ValidationError):
                self.document("SoundTrack", dict(track, frames=frames))
        for icon in ({"emoji": 16}, {"photo": "bad"}, {}, {"emoji": 2, "photo": ""}):
            with self.assertRaises(ValidationError):
                self.document("SoundLabels", dict(track["labels"], icon=icon))

    def test_limits(self):
        for op in [
            {"t": "ping", "nonce": 2**64},
            {"t": "typing", "room": 0},
            {"t": "direct", "note": {"react": {"id": 1, "icon": 96}}},
            {"t": "have", "room": 1, "generation": 3, "fingerprints": [1] * 457},
            {"t": "enroll", "token": "A" * 42},
            {"t": "admin"},
            {"t": "sound_play", "slot": 0},
            {"t": "sound_pause", "slot": 0, "room": 1, "revision": 1, "author": "1" * 64},
            {"t": "sound_pause", "slot": 0, "room": 1, "revision": 1, "author": "1" * 64,
             "paused": True, "sender": "2" * 64},
            {"t": "sound_play", "slot": 0, "room": 0, "revision": 1, "author": "1" * 64},
            {"t": "sound_play", "slot": 0, "room": 1, "revision": 1, "author": "1" * 64,
             "sender": "2" * 64},
            {"t": "sound_cache_get", "slot": 128, "revision": 1, "request": 45, "author": "1" * 64},
            {"t": "sound_cache_get", "slot": 0, "revision": 1, "request": 0, "author": "1" * 64},
            {"t": "sound_get", "slot": 128, "revision": 1, "request": 44},
            {"t": "sound_miss", "request": 0},
            {"t": "sound_cancel", "request": 0},
            {"t": "sound_chunk", "request": 44, "offset": 0, "data": "A" * 16385},
            {"t": "sound_chunk", "request": 0, "offset": 0, "data": "AA"},
            {"t": "photo_update", "update": {"data": "A" * 513, "sig": "A" * 86}},
            {"t": "photo_cache_get", "version": 1},
            {"t": "photo_cache_get", "version": 0, "author": "1" * 64},
            {"t": "photo_cache_data", "version": 1, "author": "1" * 64, "png": "A" * 98305},
            {"t": "photo_get", "version": 0},
            {"t": "photo_get", "version": 2**64},
            {"t": "photo_data", "version": 1, "png": "A" * 98305},
            {"t": "photo_data", "version": 1, "png": "abc="},
            {"t": "away", "away": 1},
            {"t": "roster", "members": [{"status": "away"}]},
            {"t": "roster", "members": next(op["members"] for op in self.fixtures["control"]
                                              if op["t"] == "roster") * 96},
        ]:
            self.assertFalse(self.validator.is_valid(op))


if __name__ == "__main__":
    unittest.main()
