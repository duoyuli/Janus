#!/usr/bin/env python3
"""Tests of `frontend/windows/scripts/update_signing.py`: what gets a signature an installed Janus for Windows takes, and where the keys end up.
Every key here is made for the test and gone after. Run: `python3 -I backend/e2e/test_update_signing.py`.
"""

import contextlib
import io
import json
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "frontend", "windows", "scripts"))
import update_signing as u  # noqa: E402
import release_files  # noqa: E402  (update_signing says where it is)

TAG = "v2026.12.30"


class Signing(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-signing-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.keys, self.out = self.tmp / "keys", self.tmp / "out"
        u.trial(self.keys)
        self.out.mkdir()
        change = mock.patch.object(u, "KEYS", self.keys / "keys.json")
        change.start()
        self.addCleanup(change.stop)
        self.pack()

    def pack(self, version="2026.12.30", app=None):
        """A release as package.py leaves it; `app` is what is in its Janus.dll."""
        for old in self.out.iterdir():
            old.unlink()
        self.name = release_files.names("windows", version)["full"]
        with zipfile.ZipFile(self.out / self.name, "w") as z:
            z.writestr("lib/app/Janus.dll", app if app is not None else "MZ" + "\0".join(u.public_keys()))
        self.part = release_files.part("windows", version, "10.0.22000", self.out, {"full": {}})
        [said] = json.loads(self.part["manifest"])["files"]
        self.old = {"Assets": [{"PackageId": "Janus", "Version": "2026.1230.0", "Type": "Full", "FileName": self.name, "Size": said["size"], "SHA256": said["sha256"].upper()}]}
        self.write()

    def write(self):
        release_files.write(self.out / u.MANIFEST, {"windows": self.part})
        (self.out / u.OLD_MANIFEST).write_text(json.dumps(self.old), encoding="utf-8")

    def says(self, old, new):
        """Changes the part, keeping its signature."""
        parts = release_files.read((self.out / u.MANIFEST).read_text(encoding="utf-8"))
        self.assertIn(old, parts["windows"]["manifest"])
        parts["windows"]["manifest"] = parts["windows"]["manifest"].replace(old, new)
        release_files.write(self.out / u.MANIFEST, parts)

    def sign(self, key="in-use.pem", tag=TAG):
        with contextlib.redirect_stdout(io.StringIO()):
            u.sign(self.out, tag, self.keys / key)

    def refused(self, why, does, *args):
        with self.assertRaises(SystemExit) as e:
            does(*args)
        self.assertIn(why, str(e.exception))

    def test_either_key_signs(self):
        for key in ("in-use.pem", "spare.pem"):
            self.sign(key)
            self.assertEqual(len(u.lists(self.out)), 2)
            for said, signed in u.lists(self.out):
                self.assertTrue(u.signed_by(u.public_keys(), said, signed))

    def test_only_what_a_release_is_is_signed(self):
        self.refused("对不上", self.sign, "stranger.pem")
        self.refused("没有签名用的私钥", self.sign, "nowhere.pem")
        self.refused("不是 v2026.12.31 的", self.sign, "in-use.pem", "v2026.12.31")
        (self.out / "Janus-extra.nupkg").write_bytes(b"x")
        self.refused("没有的更新文件", self.sign)
        self.pack(app="MZ of a test, with other keys")
        self.refused("不是正式版的公钥", self.sign)
        self.pack()
        with open(self.out / self.name, "ab") as f:
            f.write(b"!")
        self.refused("不一样", self.sign)
        self.pack()
        self.old["Assets"][0]["FileName"] = "../" + self.name
        self.write()
        self.refused("不是", self.sign)
        self.pack()
        self.says(self.name, "../" + self.name)
        self.refused("不是", self.sign)
        self.assertFalse((self.out / u.OLD_SIGNATURE).exists())
        self.assertNotIn("signature", (self.out / u.MANIFEST).read_text(encoding="utf-8"))

    @unittest.skipIf(os.name == "nt", "Windows has no such modes")
    def test_a_key_others_can_read_is_not_used(self):
        (self.keys / "in-use.pem").chmod(0o644)
        self.refused("chmod 600", self.sign)

    def test_what_was_changed_after_is_seen(self):
        self.refused("没有签名", u.check, self.out, TAG)
        self.sign()
        with contextlib.redirect_stdout(io.StringIO()):
            u.check(self.out, TAG)
        self.refused("不是 v2026.12.31 的", u.check, self.out, "v2026.12.31")
        for old, new in (('"minimumSystemVersion": "10.0.22000"', '"minimumSystemVersion": "10.0"'), (self.name, "Janus-Other-full.nupkg"), ("}]", "}] ")):
            self.pack()
            self.sign()
            self.says(old, new)
            self.refused("签名不对", u.check, self.out, TAG)
        self.pack()
        self.sign()
        self.old["Assets"][0]["Size"] += 1
        (self.out / u.OLD_MANIFEST).write_text(json.dumps(self.old), encoding="utf-8")
        self.refused("签名不对", u.check, self.out, TAG)

    def test_a_release_with_one_list_of_the_two_is_built_on(self):
        """The one before may have only the list from before there was one for all, and later ones only that."""
        for gone in ((u.MANIFEST,), (u.OLD_MANIFEST, u.OLD_SIGNATURE)):
            self.pack()
            self.sign()
            for name in gone:
                (self.out / name).unlink()
            with contextlib.redirect_stdout(io.StringIO()):
                u.check(self.out, TAG)
            self.refused("不是 v2026.12.31 的", u.check, self.out, "v2026.12.31")
        for left in self.out.iterdir():
            left.unlink()
        self.refused("没有签名", u.check, self.out, TAG)

    def test_no_release_without_two_real_public_keys(self):
        good = u.public_keys()
        for keys, why in ((["", ""], "还没有"), ([good[0], ""], "还没有"), ([good[0], good[0]], "公钥不对"), ([good[0], "bm90IGEga2V5"], "公钥不对"), ([good[0], "?"], "公钥不对")):
            u.write_keys(u.KEYS, keys)
            self.refused(why, u.public_keys)
        self.refused("还没有", u.public_keys, self.none())

    def none(self):
        u.write_keys(self.tmp / "none.json", ["", ""])
        return self.tmp / "none.json"

    def test_both_are_made_once_for_the_maintainer_alone(self):
        kept = self.tmp / "home" / "signing"
        in_use, spare = kept / "windows-update.pem", kept / "windows-update-spare.pem"
        with mock.patch.object(u, "KEYS", self.none()), mock.patch.object(u, "KEPT", kept):
            said = io.StringIO()
            with contextlib.redirect_stdout(said):
                u.make()
            self.assertEqual({in_use, spare}, set(kept.iterdir()))
            if os.name == "posix":
                self.assertEqual([0o700, 0o600, 0o600], [p.stat().st_mode & 0o777 for p in (kept, in_use, spare)])
            self.assertEqual(u.public_keys(), [u.public_of(in_use), u.public_of(spare)])
            before = [p.read_bytes() for p in (in_use, spare, u.KEYS)]
            for private in (in_use, spare):
                for line in private.read_text().splitlines()[1:-1]:
                    self.assertNotIn(line, said.getvalue() + u.KEYS.read_text())
            # Whatever of them is left, the rest is not made anew.
            self.refused("不覆盖", u.make)
            self.assertEqual(before, [p.read_bytes() for p in (in_use, spare, u.KEYS)])
            in_use.unlink()
            self.refused("不覆盖", u.make)
            spare.unlink()
            self.refused("不覆盖", u.make)
            u.write_keys(u.KEYS, ["", ""])
            spare.write_bytes(before[1])
            self.refused("不覆盖", u.make)
            self.assertEqual([spare], list(kept.iterdir()))


if __name__ == "__main__":
    unittest.main()
