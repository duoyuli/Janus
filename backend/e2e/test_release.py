#!/usr/bin/env python3
"""Tests of how a release goes out (`.github/scripts/`): what publish_release.py puts on a release and what it refuses to change, the mark
`janus/tested` that a release asks for, and what stops `just release-mac` and `just release-windows`, the latter with no Windows started. GitHub is a stand-in `gh` that keeps one
release in a file, and the keys are made for the test. Run: `python3 -I backend/e2e/test_release.py`.
"""

import argparse
import base64
import contextlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / ".github" / "scripts"
sys.path[:0] = [str(ROOT / "frontend" / "windows" / "scripts"), str(SCRIPTS), str(ROOT / "backend" / "e2e" / "windows_vm"), str(ROOT / "backend" / "e2e")]
import all as all_tests  # noqa: E402
from app import write_report  # noqa: E402
import janus_tests  # noqa: E402
import lib  # noqa: E402
import publish_release  # noqa: E402
import release_files  # noqa: E402
import release_notes  # noqa: E402
import release_page  # noqa: E402
import release_scope  # noqa: E402
import release_windows  # noqa: E402
import update_signing as u  # noqa: E402

GH = '''#!%s -I
import hashlib, json, os, sys
from pathlib import Path
home, args = Path(os.environ["GH_HOME"]), sys.argv[1:]
with open(home / "asked", "a") as f: f.write(" ".join(args) + "\\n")
at = home / "release.json"
rel = json.loads(at.read_text()) if at.exists() else None
def value(name): return args[args.index(name) + 1]
def save(): at.write_text(json.dumps(rel))
def files():
    out = []
    for a in args[3:]:
        if a.startswith("--"): break
        out.append(a)
    return out
def add(paths):
    for p in map(Path, paths):
        if p.name == os.environ.get("GH_BREAKS_AT"): save(); sys.exit("upload broke off")
        if any(a["name"] == p.name for a in rel["assets"]) and "--clobber" not in args: sys.exit("asset under the same name already exists")
        rel["assets"] = [a for a in rel["assets"] if a["name"] != p.name]
        rel["n"] = n = rel.get("n", 0) + 1
        (home / str(n)).write_bytes(p.read_bytes())
        rel["assets"].append({"name": p.name, "state": "uploaded", "digest": "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest(), "apiUrl": "https://api/assets/" + str(n)})
def broken(what):
    if os.environ.get("GH_BREAKS_AT") == what: sys.exit("HTTP 502")
if args[0] == "api" and len(args) == 2 and (home / "ci").exists():
    said = json.loads((home / "ci").read_text()).get(args[1])
    if said is not None: print(json.dumps(said)); sys.exit()
    if args[1].endswith("/zip"): sys.stdout.buffer.write((home / "zip").read_bytes()); sys.exit()
    if "/ci.yml/" in args[1] or "/windows-acceptance.yml/" in args[1] or "?filter=latest" in args[1]: sys.exit("HTTP 502")
if args[0] == "api" and "/assets/" in " ".join(args):
    at_ = next(a for a in args if "/assets/" in a)
    if rel is None or not any(a["apiUrl"] == at_ for a in rel["assets"]):
        # One of an earlier release.
        old = home / ("list-" + at_.rsplit("/", 1)[1])
        sys.exit("HTTP 404") if not old.exists() else sys.stdout.write(old.read_text()); sys.exit()
    asset = next(a for a in rel["assets"] if a["apiUrl"] == at_)
    if "DELETE" in args: broken("delete"); rel["assets"].remove(asset); save()
    elif "PATCH" in args:
        broken("rename"); name = value("-f").split("=", 1)[1]
        if any(a["name"] == name for a in rel["assets"]): sys.exit("HTTP 422")
        asset["name"] = name; save()
    else: sys.stdout.write((home / at_.rsplit("/", 1)[1]).read_text())
    # Another's hand in between, once.
    if (home / "meanwhile").exists() and "PATCH" not in args and "DELETE" not in args:
        (home / "meanwhile").rename(home / "done"); (home / "release.json").write_text((home / "done").read_text())
    sys.exit()
if args[:2] == ["release", "download"]: sys.exit()
if args[0] == "api" and any("/releases?" in a for a in args):
    if os.environ.get("GH_NO_LIST"): sys.exit("HTTP 502")
    print((home / "releases").read_text() if (home / "releases").exists() else ""); sys.exit()
if args[:2] == ["release", "view"]:
    if os.environ.get("GH_DOWN"): sys.exit("HTTP 502")
    if rel is None: sys.exit("release not found")
    print(json.dumps(rel))
elif args[:2] == ["release", "create"]:
    if rel: sys.exit("already exists")
    rel = {"isDraft": True, "body": sys.stdin.read(), "assets": [], "pre": "--prerelease=true" in args}
    add(files()); rel["isDraft"] = False; save()
elif args[:2] == ["release", "upload"]:
    add(files()); save()
elif args[:2] == ["release", "edit"]:
    rel["body"] = sys.stdin.read(); rel["isDraft"] = False; save()
elif args[0] == "api" and "/actions/workflows/release-windows.yml/runs?" in args[1]:
    runs = home / "runs"
    print(json.dumps({"workflow_runs": json.loads(runs.read_text()) if runs.exists() else []}))
elif args[0] == "api" and "/statuses/" in " ".join(args):
    fields = dict(a.split("=", 1) for a in args if "=" in a)
    (home / "status").write_text(fields["state"] + " " + fields["description"] + "\\n" + fields["context"] + "\\n" + args[3])
elif args[0] == "api" and "/status?" in args[1]:
    s = home / "status"
    print(s.read_text().split("\\n")[0] if s.exists() else "none")
elif args[0] == "api" and "/actions/runs/" in " ".join(args) or args[0] == "api" and "/annotations" in args[1]:
    # As the script's own --jq leaves them.
    run = json.loads((home / "run").read_text())
    if "rerun-failed-jobs" in args[3]: pass
    elif "/jobs?" in args[1]: print("\\n".join(f"{n} {steps}" for n, (steps, _) in enumerate(run["stopped"])))
    elif "/annotations" in args[1]: print(run["stopped"][int(args[1].split("/")[-2])][1])
    else: print(run["attempt"])
elif args[0] == "api" and "/commits/" in args[1]:
    known = home / "commit"
    if not known.exists(): sys.exit("HTTP 422")
    print(known.read_text())
else: sys.exit("not known: " + " ".join(args))
''' % sys.executable
# The newest version with a section in the change log, which is what may be published.
VERSION = next(line[3:].strip() for line in (ROOT / "CHANGELOG.md").read_text(encoding="utf-8").splitlines() if line.startswith("## 20"))
TAG = "v" + VERSION
MANIFEST = release_files.MANIFEST
MAC, WINDOWS = release_files.names("mac", VERSION), release_files.names("windows", VERSION)
CASES = ROOT / "backend" / "testdata" / "release-notes"


class Release(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="janus-release-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.bin, self.home = self.tmp / "bin", self.tmp / "gh"
        self.bin.mkdir()
        self.home.mkdir()
        self.program("gh", GH)
        self.env = {**os.environ, "PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}", "GH_HOME": str(self.home)}
        for name in ("GITHUB_REPOSITORY", "GITHUB_OUTPUT", "GH_TOKEN", "WINDOWS_UPDATE_KEY", "JANUS_GITHUB_CLIENT_SECRET"):
            self.env.pop(name, None)

    def program(self, name, text):
        (self.bin / name).write_text(text, encoding="utf-8")
        (self.bin / name).chmod(0o755)

    def run_(self, *cmd, cwd=ROOT, **env):
        done = subprocess.run([str(c) for c in cmd], cwd=cwd, env={**self.env, **env}, capture_output=True, text=True, encoding="utf-8")
        return done.returncode, done.stdout + done.stderr

    def passes(self, *cmd, **kw):
        code, said = self.run_(*cmd, **kw)
        self.assertEqual(code, 0, said)
        return said

    def refused(self, why, *cmd, **kw):
        code, said = self.run_(*cmd, **kw)
        self.assertNotEqual(code, 0, said)
        self.assertIn(why, said)

    def there(self):
        rel = json.loads((self.home / "release.json").read_text())
        return {a["name"]: a["digest"] for a in rel["assets"]}, rel

    def asked(self, what):
        at = self.home / "asked"
        return [line for line in at.read_text().splitlines() if what in line] if at.exists() else []


class Packed(Release):
    """What was packed, for keys of the test's own."""

    def setUp(self):
        super().setUp()
        self.keys = self.tmp / "keys"
        u.trial(self.keys)
        for change in (mock.patch.object(u, "KEYS", self.keys / "keys.json"), mock.patch.object(publish_release, "PAUSE", 0.001), mock.patch.object(publish_release, "PATIENCE", 0.003)):
            change.start()
            self.addCleanup(change.stop)

    def mac(self, version=VERSION, said=b"app"):
        """As sign-app.sh leaves it."""
        folder, called = self.tmp / "mac", release_files.names("mac", version)
        folder.mkdir(exist_ok=True)
        for name in called.values():
            (folder / name).write_bytes(said + name.encode())
        part = lambda kind: {"name": kind, "file": called[kind], "sha256": release_files.sum_of(folder / called[kind]), "size": (folder / called[kind]).stat().st_size, "content": kind}  # noqa: E731
        (folder / "update.json").write_text(json.dumps({"version": version, "build": 1, "minimumSystemVersion": "15.0", "parts": [part("app"), part("node")]}))
        self.passes(sys.executable, "-I", SCRIPTS / "release_files.py", "mac", folder)
        return folder

    def windows(self, signed=True, delta=True):
        """As package.py leaves it, for the test's keys."""
        from package import package_version

        folder = Path(tempfile.mkdtemp(dir=self.tmp))
        with zipfile.ZipFile(folder / WINDOWS["full"], "w") as z:
            z.writestr("lib/app/Janus.dll", "MZ" + "\0".join(u.public_keys()))
        (folder / WINDOWS["installer"]).write_bytes(b"setup")
        kinds = {"installer": {}, "full": {}}
        if delta:
            (folder / WINDOWS["delta"]).write_bytes(b"what differs")
            kinds["delta"] = {"from": "2026.12.01"}
        old = [{"PackageId": "Janus", "Version": package_version(VERSION), "Type": kind.title(), "FileName": WINDOWS[kind], "Size": (folder / WINDOWS[kind]).stat().st_size,
                "SHA256": release_files.sum_of(folder / WINDOWS[kind]).upper()} for kind in kinds if kind != "installer"]
        (folder / u.OLD_MANIFEST).write_text(json.dumps({"Assets": old}))
        release_files.write(folder / MANIFEST, {"windows": release_files.part("windows", VERSION, "10.0.22000", folder, kinds)})
        if signed:
            self.sign(folder)
        return folder

    def sign(self, folder):
        with contextlib.redirect_stdout(io.StringIO()):
            u.sign(folder, TAG, (self.keys / "in-use.pem").read_bytes())

    def publish(self, platform, folder, tag=TAG, **env):
        with mock.patch.dict(os.environ, {**self.env, **env}, clear=True), contextlib.redirect_stdout(io.StringIO()):
            publish_release.publish(platform, folder, tag)

    def not_published(self, why, *args, **env):
        with self.assertRaisesRegex(SystemExit, why):
            self.publish(*args, **env)

    def cli(self, *args):
        return [SCRIPTS / "publish_release.py", *args]

    def before_it(self, *tags, **files):
        """The releases there were: each a tag, those in `files` with more than the list for all."""
        lines = [{"tag": tag, "pre": "-rc." in tag, "at": {MANIFEST: f"https://api/assets/{tag}"} if tag not in files else files[tag]} for tag in tags]
        (self.home / "releases").write_text("\n".join(json.dumps(line) for line in lines))

    def links(self, rel):
        """The files the table offers, each at its own address in this release."""
        found = re.findall(r"\[(\S+)\]\(https://github.com/duoyuli/Janus/releases/download/v(\S+?)/(\S+)\) \|", rel["body"])
        for said, version, file in found:
            self.assertEqual(said, file)
            self.assertIn(version, file)
        return [file for _, _, file in found]

    def parts(self):
        """The parts of the list that is out."""
        [at] = [a["apiUrl"] for a in self.there()[1]["assets"] if a["name"] == MANIFEST]
        return release_files.read((self.home / at.rsplit("/", 1)[1]).read_text())


class Publishing(Packed):
    def test_the_mac_s_files_go_out_once_and_stay_as_they_are(self):
        mac = self.mac()
        self.passes(*self.cli("unpublished", "mac", TAG))
        self.passes(*self.cli("mac", mac, TAG))
        files, rel = self.there()
        self.assertEqual(set(files), {*MAC.values(), "update.json", MANIFEST})
        self.assertEqual(self.links(rel), [MAC["installer"]])
        self.assertNotIn("Windows", rel["body"].split("\n---\n")[1])
        # Again: nothing to do. Others in their place: refused, and nothing is touched.
        self.passes(*self.cli("mac", mac, TAG))
        self.refused("不覆盖", *self.cli("unpublished", "mac", TAG))
        self.refused("不覆盖", *self.cli("mac", self.mac(said=b"another build"), TAG))
        self.assertEqual(self.there()[0], files)
        self.assertEqual(self.asked("release upload"), [])

    def test_one_that_stopped_halfway_is_completed(self):
        for where in (MAC["app"], "update.json", MANIFEST):
            with self.subTest(where):
                (self.home / "release.json").unlink(missing_ok=True)
                self.not_published("没有成功", "mac", self.mac(said=b"an earlier build"), GH_BREAKS_AT=where)
                self.assertTrue(self.there()[1]["isDraft"])
                self.passes(*self.cli("unpublished", "mac", TAG))
                self.publish("mac", self.mac())
                files, rel = self.there()
                self.assertEqual((set(files), rel["isDraft"]), ({*MAC.values(), "update.json", MANIFEST}, False))
                self.assertEqual({f["sha256"] for f in json.loads(self.parts()["mac"]["manifest"])["files"]}, {files[name].removeprefix("sha256:") for name in MAC.values()})

    def test_what_cannot_be_read_is_not_taken_for_nothing(self):
        self.refused("读不到", *self.cli("mac", self.mac(), TAG), GH_DOWN="1")
        self.assertEqual(self.asked("release create"), [])

    def test_only_the_files_of_the_version_go_out(self):
        """Swapped or damaged on the way from where they were packed: the installer, a file of an update, either list."""
        for name in (MAC["installer"], MAC["app"], MAC["node"]):
            mac = self.mac()
            (mac / name).write_text("changed")
            self.not_published(f"{re.escape(name)} 和 {MANIFEST} 里的不一样", "mac", mac)
            (mac / name).unlink()
            self.not_published(f"缺少 {re.escape(name)}", "mac", mac)
        mac = self.mac()
        old = json.loads((mac / "update.json").read_text())
        old["parts"][0]["sha256"] = "0" * 64
        (mac / "update.json").write_text(json.dumps(old))
        self.not_published("update.json 和 .* 里的更新文件不一样", "mac", mac)
        (mac / "update.json").unlink()
        self.not_published("缺少 update.json", "mac", mac)
        self.not_published("不是 mac", "mac", self.mac("2020.01.01"))
        (mac / MANIFEST).unlink()
        self.not_published(f"缺少 {MANIFEST}", "mac", mac)
        for name in (WINDOWS["installer"], WINDOWS["full"], WINDOWS["delta"]):
            windows = self.windows()
            (windows / name).write_text("changed")
            self.not_published("不一样", "windows", windows)
        self.refused("缺少", *self.cli("notes", "v2020.01.01"))
        self.assertFalse((self.home / "release.json").exists())

    def test_windows_comes_after_the_mac_and_signed(self):
        self.not_published("没有签名", "windows", self.windows(signed=False))
        self.refused("还没有发布", *self.cli("wait-for-mac", TAG, 0))
        self.not_published("先发 Mac 版", "windows", self.windows())
        self.publish("mac", self.mac())
        self.passes(*self.cli("wait-for-mac", TAG, 0))
        # Its part changed after it was signed, or its signature gone: nothing goes out.
        for change in (lambda part: part.pop("signature"), lambda part: part.update(manifest=part["manifest"].replace('"from": "2026.12.01"', '"from": "2026.12.02"'))):
            windows = self.windows()
            parts = release_files.read((windows / MANIFEST).read_text())
            change(parts["windows"])
            release_files.write(windows / MANIFEST, parts)
            self.not_published("没有签名，或者签名不对", "windows", windows)
        windows = self.windows()
        (windows / u.OLD_SIGNATURE).unlink()
        self.not_published("没有签名，或者签名不对", "windows", windows)
        self.assertEqual(self.asked("release upload"), [])

    def test_windows_joins_the_list_and_leaves_the_mac_s_as_it_is(self):
        self.publish("mac", self.mac())
        before, mac = self.there()[0], self.parts()["mac"]
        self.publish("windows", windows := self.windows())
        files, rel = self.there()
        self.assertEqual(set(files), {*MAC.values(), *WINDOWS.values(), "update.json", u.OLD_MANIFEST, u.OLD_SIGNATURE, MANIFEST})
        self.assertEqual({n: files[n] for n in before if n != MANIFEST}, {n: said for n, said in before.items() if n != MANIFEST})
        parts = self.parts()
        self.assertEqual(parts["mac"], mac)
        self.assertEqual(parts["windows"], release_files.read((windows / MANIFEST).read_text())["windows"])
        self.assertTrue(u.signed_by(u.public_keys(), parts["windows"]["manifest"].encode(), base64.b64decode(parts["windows"]["signature"])))
        # What older apps look for goes up when the rest is there, and the list for all after that.
        uploads = [line.split(" --")[0].rsplit("/", 1)[1] for line in self.asked("release upload")]
        self.assertEqual(uploads[-2:], [u.OLD_MANIFEST, release_files.PENDING])
        self.assertEqual(self.links(rel), [MAC["installer"], WINDOWS["installer"]])
        # Once more, signed anew as a rerun of the job does, and the Mac's too: nothing changes.
        self.sign(windows)
        self.publish("windows", windows)
        self.publish("mac", self.mac())
        self.assertEqual(self.there(), (files, rel))
        self.not_published("不覆盖", "windows", self.windows(delta=False))

    def test_wherever_windows_stopped_the_mac_s_is_not_harmed_and_it_is_completed(self):
        for where in (WINDOWS["full"], u.OLD_MANIFEST, release_files.PENDING, "delete", "rename"):
            for legacy in (True, False):
                with self.subTest(where, legacy=legacy):
                    self.before_it(*([] if legacy else ["v2026.01.03", "v2026.01.02", "v2026.01.01"]))
                    (self.home / "release.json").unlink(missing_ok=True)
                    self.publish("mac", self.mac())
                    before, windows = self.there()[0], self.windows()
                    if where == u.OLD_MANIFEST and not legacy:
                        continue
                    self.not_published("没有成功", "windows", windows, GH_BREAKS_AT=where)
                    now = self.there()[0]
                    self.assertEqual({n: now.get(n) for n in before if n != MANIFEST}, {n: said for n, said in before.items() if n != MANIFEST})
                    if where != "rename":
                        self.assertEqual(now[MANIFEST], before[MANIFEST])
                    # The Mac's job once more in between: it promises nothing of Windows that is not there.
                    self.publish("mac", self.mac())
                    self.assertIn("mac", self.parts())
                    self.sign(windows)
                    self.publish("windows", windows)
                    files, rel = self.there()
                    self.assertEqual(set(self.parts()), {"mac", "windows"})
                    self.assertNotIn(release_files.PENDING, files)
                    self.assertEqual(self.links(rel), [MAC["installer"], WINDOWS["installer"]])
                    self.assertEqual(u.OLD_MANIFEST in files, legacy)

    def test_two_at_the_list_at_once_lose_nothing(self):
        """Another platform's part comes in after the list was read: it is read again."""
        self.publish("mac", self.mac())
        rel = self.there()[1]
        both = {**self.parts(), "linux": {"manifest": "?"}}
        (self.home / "900").write_text(json.dumps({"platforms": both}))
        other = [{**a, "apiUrl": "https://api/assets/900", "digest": "sha256:900"} if a["name"] == MANIFEST else a for a in rel["assets"]]
        with mock.patch.dict(os.environ, self.env, clear=True):
            (self.home / "meanwhile").write_text(json.dumps({**rel, "assets": other}))
            publish_release.add_to_list(TAG, "windows", {"manifest": "!"})
        self.assertEqual(self.parts(), {**both, "windows": {"manifest": "!"}})
        # The name of the next one is taken by somebody who is at it still: it is waited for.
        rel = self.there()[1]
        seen = []
        def pause(_):
            seen.append(1)
            if len(seen) == 2:
                now = self.there()[1]
                now["assets"] = [a for a in now["assets"] if a["name"] != release_files.PENDING]
                (self.home / "release.json").write_text(json.dumps(now))
        (self.home / "release.json").write_text(json.dumps({**rel, "assets": [*rel["assets"], {"name": release_files.PENDING, "state": "starter", "digest": None, "apiUrl": "https://api/assets/901"}]}))
        with mock.patch.dict(os.environ, self.env, clear=True), mock.patch.object(publish_release, "PATIENCE", 60), mock.patch.object(publish_release, "PAUSE", 5), mock.patch("time.sleep", pause):
            publish_release.add_to_list(TAG, "plan9", {"manifest": "9"})
        self.assertEqual(set(self.parts()), {"mac", "linux", "windows", "plan9"})
        self.assertEqual(len(seen), 2)

    def test_a_list_that_lost_the_mac_s_part_is_not_put_out(self):
        self.publish("mac", mac := self.mac())
        rel = self.there()[1]
        rel["assets"] = [a for a in rel["assets"] if a["name"] != MANIFEST]
        (self.home / "release.json").write_text(json.dumps(rel))
        self.not_published("先重跑 Mac 的发布", "windows", windows := self.windows())
        self.publish("mac", mac)
        self.publish("windows", windows)
        self.assertEqual(set(self.parts()), {"mac", "windows"})

    def test_the_lists_for_older_apps_go_out_with_three_stable_releases(self):
        stable = ["v2026.01.01", "v2026.01.02", "v2026.01.02.1", "v2026.01.03"]
        old = {"v2025.12.31": {"update.json": "", "releases.win.json": ""}}
        for before, tag, there in ((0, TAG, True), (1, TAG, True), (2, TAG, True), (3, TAG, False), (4, TAG, False),
                                   # A candidate does as the stable release before it, and counts for none.
                                   (0, "v2099.12.31-rc.2", True), (3, "v2099.12.31-rc.2", True), (4, "v2099.12.31-rc.2", False)):
            with self.subTest(before=before, tag=tag):
                (self.home / "release.json").unlink(missing_ok=True)
                self.before_it("v2099.12.30-rc.1", "v2026.01.02-rc.1", *stable[:before], "v2025.12.31", "v2100.01.01", **old)
                version = tag[1:]
                section = release_notes.section
                with mock.patch.object(release_notes, "section", lambda v, text=None: section(v, f"## {v}\n\n- 修复：崩溃。\n\n- Fixed: a crash.\n")), \
                        mock.patch.object(release_notes, "wrong", lambda v: []):
                    self.publish("mac", self.mac(version), tag)
                    names = [*release_files.names("mac", version).values(), MANIFEST, *(["update.json"] if there else [])]
                    self.assertEqual(set(self.there()[0]), set(names))
                    if tag != TAG:
                        continue
                    # However many came out since, or cannot be read: Windows, and any rerun, does as this release's Mac.
                    self.before_it(*(stable if there else []), **old)
                    self.publish("windows", self.windows(), tag, **({"GH_NO_LIST": "1"} if not there else {}))
                    self.publish("mac", self.mac(version), tag)
                self.assertEqual(set(self.there()[0]), {*names, *WINDOWS.values(), *([u.OLD_MANIFEST, u.OLD_SIGNATURE] if there else [])})
                self.refused("不覆盖", *self.cli("unpublished", "mac", TAG))

    def test_when_the_releases_cannot_be_read_older_apps_are_served(self):
        self.publish("mac", self.mac(), GH_NO_LIST="1")
        self.assertIn("update.json", self.there()[0])
        (self.home / "release.json").unlink()
        (self.home / "releases").write_text("{not json")
        self.publish("mac", self.mac())
        self.assertIn("update.json", self.there()[0])

    def test_the_release_before_is_found_by_either_list(self):
        def found(tag):
            with mock.patch.dict(os.environ, self.env, clear=True), contextlib.redirect_stdout(io.StringIO()) as said:
                publish_release.main(["before", tag, str(self.tmp / "before")])
            return said.getvalue()
        for tag, parts in (("v2026.01.05", {"mac": {}}), ("v2026.01.04", {"mac": {}, "windows": {}}), ("v2026.01.06-rc.1", {"windows": {}})):
            (self.home / f"list-{tag}").write_text(json.dumps({"platforms": parts}))
        old = {"v2026.01.03": {"releases.win.json": ""}, "v2026.01.02": {"update.json": ""}}
        self.assertEqual(found(TAG), "")
        self.before_it("v2026.01.06-rc.1", "v2026.01.05", "v2026.01.04", "v2026.01.03", **old)
        self.assertEqual((found(TAG), found("v2099.01.01-rc.1")), ("v2026.01.04", "v2026.01.06-rc.1"))
        self.before_it("v2026.01.05", "v2026.01.03", "v2026.01.02", **old)
        self.assertEqual(found(TAG), "v2026.01.03")
        self.assertIn("Janus-*-full.nupkg", self.asked("release download")[-1])

    def test_a_candidate_goes_out_as_one_with_the_same_page(self):
        version = "2099.12.31-rc.2"
        said = f"## {version}\n\n- 修复：崩溃。\n\n- Fixed: a crash.\n"
        section, wrong = release_notes.section, release_notes.wrong
        with mock.patch.object(release_notes, "section", lambda v, text=None: section(v, said)), mock.patch.object(release_notes, "wrong", lambda v: wrong(v, said)):
            self.publish("mac", self.mac(version), "v" + version)
        rel = self.there()[1]
        self.assertTrue(rel["pre"])
        self.assertIn("测试版（RC）", rel["body"])
        self.assertEqual(self.links(rel), [f"Janus-Installer-macOS-{version}.dmg"])


class Notes(unittest.TestCase):
    """The text both apps and GitHub show, from CHANGELOG.md."""

    def test_the_cases_the_apps_are_tested_with_are_what_is_written(self):
        said = (CASES / "changelog.md").read_text(encoding="utf-8")
        self.assertEqual(release_page.body("2099.01.02", ["mac", "windows"], release_notes.written(release_notes.section("2099.01.02", said))) + "\n",
                         (CASES / "body.md").read_text(encoding="utf-8"))
        self.assertEqual(release_notes.wrong("2099.01.02", said), [])
        self.assertEqual(release_notes.written(release_notes.section("2099.01.01", said)), "### 修复\n\n- 只有中文。真的。")
        self.assertEqual(release_notes.written(release_notes.section("2099.01.03", said)), "")

    def test_nothing_that_was_written_is_lost_or_said_twice(self):
        versions = [line[3:].strip() for line in release_notes.CHANGELOG.read_text(encoding="utf-8").splitlines() if line.startswith("## 20")]
        self.assertGreater(len(versions), 5)
        word = re.compile(r"^- (?:%s)[：:]\s*" % "|".join(w for words, _ in release_notes.KINDS for w in words))
        # Without what is told by where it stands, the kind and the platform, and the capital that follows the kind. Each line is there whole.
        bare = lambda line: re.sub(r"^- (\*\*(macOS|Windows)\*\* · )?", "- ", line).casefold()  # noqa: E731
        for version in versions:
            with self.subTest(version):
                said = release_notes.section(version)
                wrote = [bare(word.sub("- ", line)) for line in said.splitlines() if line.strip() and not release_notes.heading(line)]
                shown = [line for line in release_notes.written(said).splitlines() if line.strip()]
                left = [bare(line) for line in shown if not line.startswith(("### ", "<!-- -->", "**Windows** · ", "**macOS** · "))]
                self.assertEqual(sorted(wrote), sorted(left))
                self.assertEqual([shown.count(tag) for tag in (release_notes.FOLD, release_notes.END)], [1, 1])
                self.assertEqual(release_notes.wrong(version), [])

    def test_a_language_is_told_by_how_its_items_are_written(self):
        """Not by how many words of each are in it."""
        said = "**Mac**\n\n- 修复：Codex CLI MCP server OAuth token refresh 失败。\n\n**Mac**\n\n- Fixed: 「负责人空闲时也能接管」 is told apart."
        self.assertEqual(release_notes.languages(said), tuple(said.split("\n\n**Mac**\n\n- Fixed")[0:1]) + ("**Mac**\n\n- Fixed: 「负责人空闲时也能接管」 is told apart.",))

    def test_what_is_written_wrong_is_said_with_its_line(self):
        good = "# x\n\n## 1\n\n**Mac 和 Windows**\n\n- 新功能：甲。\n- 修复：乙。\n\n**Mac**\n\n- 安全：丙。\n\n**Mac and Windows**\n\n- New: a.\n- Fixed: b.\n\n**Mac**\n\n- Security: c.\n"
        self.assertEqual(release_notes.wrong("1", good), [])
        for old, new, why in (("- Fixed: b.\n", "", "第 14 行起：Windows / macOS 的「修复」英文有 0 条，中文（第 5 行起）有 1 条"),
                              ("- Fixed: b.", "- Improved: b.", "「改进」英文有 1 条"),
                              ("**Mac and Windows**", "**Mac and Linux**", "第 14 行：认不出的小节标题「**Mac and Linux**」"),
                              ("**Mac**\n\n- Security", "**Windows**\n\n- Security", "中英文的小节标题对不上"),
                              ("**Mac**\n\n- 安全", "### Mac\n\n- 安全", "第 10 行：认不出的小节标题「### Mac」"),
                              ("- 安全：丙。", "- Security: c.", "英文是 macOS（第 10 行）"),
                              ("- Security: c.", "- 安全：丙。", "第 21 行：中文条目写在了英文后面（第 16 行已经是英文）"),
                              (good[good.index("**Mac and"):], "", "第 5 行起：只有中文")):
            with self.subTest(why):
                self.assertIn(why, "\n".join(release_notes.wrong("1", good.replace(old, new, 1))))

    def test_an_app_from_before_shows_no_tags(self):
        """Up to 2026.12.28.1 both apps show what is above the first `---`, HTML as it is written, but no line that is a comment (the Mac's by this
        very pattern, Windows' by how it starts)."""
        above = (CASES / "body.md").read_text(encoding="utf-8").split("\n---\n")[0]
        for line in above.splitlines():
            if "<" in line:
                self.assertRegex(line, "^<!--.*-->$")


class WindowsKey(Release):
    """The key as the workflow gives it, in the environment of the one step that signs."""

    def test_it_signs_as_the_file_does_and_is_nowhere_after(self):
        keys = self.tmp / "keys"
        u.trial(keys)
        said = b"a list of files"
        public, private = u.public_keys(keys / "keys.json"), (keys / "in-use.pem").read_bytes()
        self.assertEqual(u.public_of(private), public[0])
        self.assertEqual(u.signed_by(public, said, u.signature(private, said)), public[0])
        self.assertEqual(u.signed_by(public, said, u.signature((keys / "stranger.pem").read_bytes(), said)), None)

    def test_one_that_is_not_ours_signs_nothing_and_is_not_shown(self):
        keys, out = self.tmp / "keys", self.tmp / "out"
        u.trial(keys)
        out.mkdir()
        for given in ((keys / "stranger.pem").read_text(), "not a key at all"):
            code, said = self.run_(sys.executable, "-I", ROOT / "frontend/windows/scripts/update_signing.py", "sign", out, TAG, WINDOWS_UPDATE_KEY=given, HOME=str(self.tmp))
            self.assertNotEqual(code, 0)
            self.assertNotIn("Traceback", said)
            for line in given.splitlines():
                self.assertNotIn(line, said)
        self.assertEqual(list(out.iterdir()), [])


class Marking(Release):
    def setUp(self):
        super().setUp()
        self.repo = self.tmp / "repo"
        self.repo.mkdir()
        self.git("init", "-q")
        # What there is to run is read from the commit.
        for folder in (release_scope.MAC, release_scope.WINDOWS):
            shutil.copytree(ROOT / folder, self.repo / folder, ignore=shutil.ignore_patterns("__pycache__"))
        self.sha = self.commit("one")
        # Nothing released before: every scenario is needed, unless a test says otherwise (`after_a_release`).
        self.scope = release_scope.plan(self.sha, repo=self.repo)
        (self.home / "commit").write_text(self.sha)
        # When this Mac last ran everything is read there.
        self.env["HOME"] = str(self.tmp)
        self.ci()

    def after_a_release(self, *changed):
        """The commit tested changes the files `changed` since a stable release."""
        self.git("tag", "v2026.1.1")
        for name in changed:
            (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
            with open(self.repo / name, "a") as f:
                f.write("\n")
        self.sha = self.commit("two")
        self.scope = release_scope.plan(self.sha, repo=self.repo)
        self.assertFalse(self.scope.whole)
        (self.home / "commit").write_text(self.sha)
        self.ci()

    def ci(self, jobs=("success", "success"), listed=True, tried=None, runs=(), whole=None, **run):
        """What GitHub says: of ci.yml on the commit, how its jobs ended; of the Windows acceptance there, the report `tried` or none, or how `runs` of it
        ended; and when all of it last passed. The runs are of the commit `sha`, or of this one."""
        def of(workflow, sha):
            return f"repos/duoyuli/Janus/actions/workflows/{workflow}/runs?head_sha={sha}&per_page=100"

        def ran(at, sha, **more):
            return {"id": at, "status": "completed", "conclusion": "success", "head_sha": sha, "event": "push", "head_branch": "main", "run_started_at": f"2026-01-01T00:00:{at}Z",
                    "html_url": f"https://github.com/o/r/actions/runs/{at}", **more}
        on = run.pop("sha", self.sha)
        said = {of(workflow, sha): {"workflow_runs": []} for workflow in ("ci.yml", "windows-acceptance.yml") for sha in self.git("rev-list", "HEAD").split()}
        if listed:
            said[of("ci.yml", on)] = {"workflow_runs": [ran(10, on, **run)]}
        said["repos/duoyuli/Janus/actions/runs/10/jobs?filter=latest&per_page=100"] = {"total_count": len(jobs), "jobs": [{"name": f"job {n}", "conclusion": one} for n, one in enumerate(jobs)]}
        if tried:
            with zipfile.ZipFile(self.home / "zip", "w") as z:
                z.write(tried, "summary.json")
            runs = ("success", *runs)
        said[of("windows-acceptance.yml", on)] = {"workflow_runs": [ran(at, on, conclusion=ended, status="completed" if ended else "in_progress") for at, ended in enumerate(runs, 20)]}
        for at in range(20, 20 + len(runs)):
            said[f"repos/duoyuli/Janus/actions/runs/{at}/artifacts?name=acceptance-windows&per_page=100"] = {"artifacts": [{"id": 1, "name": "acceptance-windows", "expired": False}] if tried else []}
        said["repos/duoyuli/Janus/actions/workflows/windows-acceptance.yml/runs?event=schedule&status=success&per_page=1"] = {"workflow_runs": [{"created_at": whole}] if whole else []}
        (self.home / "ci").write_text(json.dumps(said))

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, said):
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", said)
        return self.git("rev-parse", "HEAD")

    def report(self, without=(), **changed):
        """As `just e2e` leaves it when it ran what the release needs, but for the scenarios `without`."""
        at = Path(tempfile.mkdtemp(dir=self.tmp)) / "summary.json"
        at.write_text(json.dumps({"system": "mac", "commit": self.sha, "ran": {"steps": list(release_scope.MAC_STEPS), "scenarios": [n for n in self.scope.mac if n not in without]}, "args": ["--packaged", "--real"], "command": "just e2e --packaged --real", "seconds": 1, "passed": True,
                                  "steps": [{"name": "数据升级测试", "passed": True}], **changed}))
        return at

    def windows(self, only=(), failed=None, known=(), without=(), **changed):
        """As `just e2e-windows run` leaves it, written by what writes it, but for the scenarios `without`."""
        todo = janus_tests.steps(only or self.scope.windows())
        came = {step.name: (1 if step.name == failed else 0, 60.0) for step in todo}
        out = Path(tempfile.mkdtemp(dir=self.tmp))
        for step, at, names in (("scenarios", "scenarios/report", self.scope.service), ("window", "window", self.scope.window)):
            if any(s.name == step for s in todo):
                (out / "report" / at).mkdir(parents=True)
                (out / "report" / at / "report.json").write_text(json.dumps({"scenarios": [{"name": n} for n in names if n not in without]}))
        janus_tests.write_json(changed.pop("commit", self.sha), argparse.Namespace(only=list(only), all=False), todo, came, 100, list(known), out)
        at = out / "summary.json"
        at.write_text(json.dumps({**json.loads(at.read_text(encoding="utf-8")), **changed}))
        return at

    def mark(self, *reports):
        return [sys.executable, "-I", SCRIPTS / "mark_tested.py", *reports]

    def test_a_commit_whose_tests_all_passed_is_marked(self):
        self.refused("没有 janus/tested 标记", SCRIPTS / "release-tested.sh", self.sha)
        self.passes(*self.mark(self.report(), self.windows()), cwd=self.repo)
        said = (self.home / "status").read_text().splitlines()
        self.assertEqual(said[:2], ["success just e2e --packaged --real、just e2e-windows run 通过", "janus/tested"])
        self.assertTrue(said[2].endswith(self.sha))
        self.passes(SCRIPTS / "release-tested.sh", self.sha)

    def test_nothing_else_is(self):
        for why, changed in (
            ("不能算数", {"commit": None}),
            ("这份报告测的是", {"commit": "0" * 40}),
            ("不是 just e2e 或 just e2e-windows 的报告", {"ran": None}),
            ("少跑了验收要跑的，不能算数：场景 about-you、", {"ran": {"steps": list(release_scope.MAC_STEPS), "scenarios": []}}),
            ("少跑了验收要跑的，不能算数：步骤 upgrade。", {"ran": {"steps": [one for one in release_scope.MAC_STEPS if one != "upgrade"], "scenarios": self.scope.mac}}),
            ("不是 just e2e 或 just e2e-windows 的报告", {"ran": {"scenarios": self.scope.mac}}),
            ("just e2e 缺 --packaged、--real，", {"args": [], "command": "just e2e"}),
            ("缺 --real，", {"args": ["--packaged"]}),
            ("缺 --packaged，", {"args": ["--real", "--keep"]}),
            ("数据升级测试", {"passed": False, "steps": [{"name": "数据升级测试", "passed": False}]}),
            ("数据升级测试", {"steps": [{"name": "数据升级测试", "passed": False}]}),
            ("没有结果", {"steps": []}),
            ("不认识的系统", {"system": "amiga"}),
        ):
            with self.subTest(changed):
                self.refused(why, *self.mark(self.report(**changed), self.windows()), cwd=self.repo)
        self.refused("用法", *self.mark(), cwd=self.repo)
        self.refused("不是 just e2e 或 just e2e-windows 的报告", *self.mark(self.tmp / "nowhere.json"), cwd=self.repo)
        (self.repo / "x").write_text("x")
        self.refused("没提交的改动", *self.mark(self.report(), self.windows()), cwd=self.repo)
        (self.repo / "x").unlink()
        (self.home / "commit").unlink()
        self.refused("先推送", *self.mark(self.report(), self.windows()), cwd=self.repo)
        (self.home / "commit").write_text(self.sha)
        old = self.report(), self.windows()
        # Not a document: that would go by what was tested before it.
        (self.repo / "x.py").write_text("x")
        self.commit("two")
        self.refused("这份报告测的是", *self.mark(*old), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())

    def test_nor_is_one_that_ci_did_not_pass(self):
        for why, ci in (
            ("自己没有通过：没有跑过", {"listed": False}),
            ("还没跑完", {"status": "in_progress", "conclusion": None}),
            ("没有通过：failure", {"conclusion": "failure"}),
            ("没有通过：cancelled", {"conclusion": "cancelled"}),
            # As on main, where it is left out once it passed on a branch, or only builds.
            ("没有整套通过的检查", {"jobs": ("success", "skipped"), "head_branch": "main"}),
        ):
            with self.subTest(why):
                self.ci(**ci)
                self.refused(why, *self.mark(self.report(), self.windows()), cwd=self.repo)
        (self.home / "ci").write_text("{}")
        self.refused("的检查结果，不打标记（OSError：HTTP 502）", *self.mark(self.report(), self.windows()), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())
        # No argument leaves it out.
        self.refused("不是 just e2e 或 just e2e-windows 的报告", *self.mark(self.report(), self.windows(), "--force"), cwd=self.repo)

    def test_windows_is_taken_from_github(self):
        self.ci(tried=self.windows(flaky=["tray"]))
        said = self.passes(*self.mark(self.report()), cwd=self.repo)
        self.assertIn("actions/runs/20", said)
        self.assertIn("1 个场景第一次没通过，单独重跑才通过：tray", said)
        self.assertEqual((self.home / "status").read_text().splitlines()[0], "success just e2e --packaged --real、just e2e-windows run 通过")

    def test_nor_is_one_whose_acceptance_on_github_does_not_vouch_for_it(self):
        for why, ci in (
            ("自己没有通过：没有跑过", {}),
            ("还没跑完", {"runs": (None,)}),
            ("没有通过：failure", {"runs": ("failure",)}),
            # It passed, and failed when it was run again.
            ("没有通过：failure", {"tried": self.windows(), "runs": ("failure",)}),
            ("少跑了验收要跑的，不能算数：界面场景 tray。", {"tried": self.windows(without=["tray"])}),
            ("步骤 start、scenarios、upgrade、agents", {"tried": self.windows(only=["window"])}),
            # Green, for another commit's sake.
            ("没有整套通过的检查", {"runs": ("success",)}),
        ):
            with self.subTest(why, ci=ci):
                self.ci(**ci)
                self.refused(why, *self.mark(self.report()), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())

    def test_what_was_tested_stands_for_a_commit_that_adds_documents_alone(self):
        tested, reports = self.sha, (self.report(), self.windows())
        (self.repo / "docs").mkdir()
        (self.repo / "docs" / "a.md").write_text("a")
        self.sha = self.commit("documents")
        (self.home / "commit").write_text(self.sha)
        # The commit's own ran too, and left out what passed before.
        self.ci(jobs=("success", "skipped"))
        said = json.loads((self.home / "ci").read_text())
        mine = self.sha
        self.ci(sha=tested, tried=reports[1])
        both = json.loads((self.home / "ci").read_text())
        of = f"repos/duoyuli/Janus/actions/workflows/ci.yml/runs?head_sha={mine}&per_page=100"
        left = {"id": 90, "status": "completed", "conclusion": "success", "head_sha": mine, "event": "push", "head_branch": "main", "run_started_at": "2026-01-02T00:00:00Z", "html_url": "https://github.com/o/r/actions/runs/90"}
        both[of] = {"workflow_runs": [left]}
        both[of.replace("/ci.yml/", "/windows-acceptance.yml/")] = {"workflow_runs": [{**left, "id": 91}]}
        both["repos/duoyuli/Janus/actions/runs/90/jobs?filter=latest&per_page=100"] = said["repos/duoyuli/Janus/actions/runs/10/jobs?filter=latest&per_page=100"]
        both["repos/duoyuli/Janus/actions/runs/91/artifacts?name=acceptance-windows&per_page=100"] = {"artifacts": []}
        (self.home / "ci").write_text(json.dumps(both))
        for given in (reports[:1], reports):
            with self.subTest(len(given)):
                self.assertIn(f"测的是 {tested}，到检出的提交只改了文档，沿用", self.passes(*self.mark(*given), cwd=self.repo))
                self.assertIn(f"just e2e --packaged --real（{tested[:7]}）", (self.home / "status").read_text())
        self.assertTrue((self.home / "status").read_text().splitlines()[2].endswith(mine))

    def test_it_says_when_everything_last_ran_too_long_ago_and_marks_all_the_same(self):
        self.assertIn("⚠ Mac 没有全套通过的记录", self.passes(*self.mark(self.report(), self.windows()), cwd=self.repo))
        with mock.patch.dict(os.environ, HOME=str(self.tmp)):
            release_scope.note_whole(self.sha)
        self.ci(whole="2026-01-01T00:00:00Z")
        said = self.passes(*self.mark(self.report(), self.windows()), cwd=self.repo)
        self.assertNotIn("⚠ Mac", said)
        self.assertRegex(said, "⚠ Windows 上次全套是 [0-9]+ 天前")

    def test_nor_is_one_the_windows_tests_do_not_vouch_for(self):
        without = self.windows()
        without.write_text(json.dumps({k: v for k, v in json.loads(without.read_text()).items() if k != "known"}))
        for why, *reports in (
            ("还缺 mac", self.windows()),
            ("不能算数", self.report(), self.windows(commit=None)),
            ("这份报告测的是", self.report(), self.windows(commit="0" * 40)),
            ("just e2e-windows run --only window 少跑了验收要跑的，不能算数：步骤 start、scenarios、upgrade、agents、pack、install；场景 about-you、", self.report(), self.windows(only=["window"])),
            ("没有全部通过：不开界面的场景", self.report(), self.windows(failed="scenarios")),
            ("没有全部通过", self.report(), self.windows(failed="service")),
            ("不是 just e2e 或 just e2e-windows 的报告", self.report(), without),
        ):
            with self.subTest(why):
                self.refused(why, *self.mark(*reports), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())

    def test_one_short_of_what_a_release_needs_is_not_and_is_told_which(self):
        self.after_a_release("backend/crates/janus-model/src/worktrees/mod.rs", "backend/crates/janus-session/src/hub.rs", "frontend/windows/scripts/package.py")
        self.assertNotIn("usage", self.scope.mac)
        for why, *reports in (
            # One of the list, and one for what changed; on each side, and of each kind.
            ("少跑了验收要跑的，不能算数：场景 goal-codex。", self.report(without=["goal-codex"]), self.windows()),
            ("少跑了验收要跑的，不能算数：场景 host-env。", self.report(without=["host-env"]), self.windows()),
            ("少跑了验收要跑的，不能算数：场景 real-hub-claude。", self.report(without=["real-hub-claude"]), self.windows()),
            ("少跑了验收要跑的，不能算数：场景 host-env。", self.report(), self.windows(without=["host-env"])),
            ("少跑了验收要跑的，不能算数：界面场景 tray。", self.report(), self.windows(without=["tray"])),
            ("少跑了验收要跑的，不能算数：步骤 pack、install。", self.report(), self.windows(only=[one for one in self.scope.windows() if one != "install"])),
            ("少跑了验收要跑的，不能算数：步骤 agents。", self.report(), self.windows(only=[one for one in self.scope.windows() if one != "agents"])),
        ):
            with self.subTest(why):
                self.refused(why, *self.mark(*reports), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())
        self.passes(*self.mark(self.report(), self.windows()), cwd=self.repo)

    def test_more_than_a_release_needs_is(self):
        everything = self.report(), self.windows()
        self.after_a_release("backend/crates/janus-solos/src/lib.rs")
        for at in everything:
            at.write_text(at.read_text().replace(self.git("rev-parse", "HEAD~"), self.sha))
        self.passes(*self.mark(*everything), cwd=self.repo)

    def test_what_does_not_pass_on_windows_yet_is_told_to_whoever_marks(self):
        known = [{"name": "a::b", "why": "还没做"}, {"name": "tour", "why": "时好时坏", "checks": ["第一步", "第二步"]}]
        code, said = self.run_(*self.mark(self.report(), self.windows(known=known)), cwd=self.repo)
        self.assertEqual(code, 0, said)
        self.assertIn("just e2e-windows run：2 项列为「还过不了」，没算进结果：\n- a::b：还没做\n- tour：时好时坏（第一步；第二步）\n", said)
        code, said = self.run_(*self.mark(self.report(), self.windows()), cwd=self.repo)
        self.assertEqual(code, 0, said)
        self.assertIn("没有列为「还过不了」的测试或场景", said)

    def test_a_run_says_whether_it_is_enough_for_a_release(self):
        self.assertIn("just mark-tested /s.json", all_tests.for_a_release(["--real", "--packaged", "--keep"], "/s.json"))
        for args, without in (([], "没带 --packaged、--real，"), (["--packaged"], "没带 --real，"), (["--real"], "没带 --packaged，")):
            with self.subTest(args):
                said = all_tests.for_a_release(args, "/s.json")
                self.assertIn(without, said)
                self.assertNotIn("mark-tested", said)

    def test_a_run_says_which_scenarios_have_a_result(self):
        report = self.tmp / "report.md"
        write_report(str(report), "x", [lib.Checks("setup"), lib.Checks("real")])
        self.assertEqual(all_tests.ran(["产品端到端测试：2/2 个场景通过", f"报告：{report}", "截图：x"]), ["setup", "real"])
        for log in ([], [f"报告：{self.tmp}/nowhere.md"], ["✗ 没能构建"]):
            self.assertEqual(all_tests.ran(log), [])

    def test_a_run_says_which_commit_it_tested(self):
        with mock.patch.object(lib, "ROOT", str(self.repo)):
            self.assertEqual(lib.clean_commit(), self.sha)
            (self.repo / "x").write_text("x")
            self.assertIsNone(lib.clean_commit())

    def test_a_mark_that_is_no_success_is_none(self):
        (self.home / "status").write_text("failure x")
        self.refused("不能发布", SCRIPTS / "release-tested.sh", self.sha)

    def test_the_mac_s_way_out_stops_before_it_builds(self):
        cmd = [SCRIPTS / "release-mac.sh", TAG]
        (self.repo / "x").write_text("x")
        self.refused("没提交的改动", *cmd, cwd=self.repo)
        (self.repo / "x").unlink()
        (self.home / "commit").write_text("0" * 40)
        self.refused("不是", *cmd, cwd=self.repo)
        (self.home / "commit").unlink()
        self.refused("没有标签", *cmd, cwd=self.repo)
        self.refused("没有 janus-signing.p12", *cmd, "--dry-run", cwd=self.repo, JANUS_SIGNING_DIR=str(self.tmp))


class FromTheMac(Packed):
    """`just release-windows`, with a stand-in for what goes on in Windows."""

    def setUp(self):
        super().setUp()
        self.repo, origin, self.signing = self.tmp / "repo", self.tmp / "origin.git", self.tmp / "signing"
        for cmd in (["init", "-q", "-b", "main", self.repo], ["init", "-q", "--bare", origin]):
            subprocess.run(["git", *cmd], check=True)
        (self.repo / ".gitignore").write_text("/dist/\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "one")
        self.git("remote", "add", "origin", str(origin))
        self.git("push", "-q", "origin", "main")
        self.sha = self.git("rev-parse", "HEAD")
        self.signing.mkdir()
        (self.signing / "windows-update.pem").write_bytes((self.keys / "in-use.pem").read_bytes())
        (self.signing / "windows-update.pem").chmod(0o600)
        (self.signing / "github-client-secret").write_text("not-a-secret\n")
        (self.home / "commit").write_text(self.sha)
        (self.home / "status").write_text("success all of it")
        self.did, self.made = [], self.windows
        for at, name, new in ((release_windows, "ROOT", self.repo), (lib, "ROOT", str(self.repo)), (release_windows, "pack", self.pack), (release_windows, "WAIT_FOR_MAC", 0),
                              (tempfile, "tempdir", str(self.tmp)),
                              (janus_tests, "choose", lambda: None), (janus_tests, "has_tools", lambda: None)):
            change = mock.patch.object(at, name, new)
            change.start()
            self.addCleanup(change.stop)

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def pack(self, commit, version, secret, before, memory, out, into):
        self.did.append(("pack", commit, version, secret))
        self.made(signed=False).rename(into)

    def go(self, *args, tag=TAG, **env):
        said = io.StringIO()
        with mock.patch.dict(os.environ, {**self.env, "JANUS_SIGNING_DIR": str(self.signing), **env}, clear=True), contextlib.redirect_stdout(said):
            release_windows.main([tag, *args])
        return said.getvalue()

    def stops(self, why, *args, **kw):
        with self.assertRaisesRegex(SystemExit, why):
            self.go(*args, **kw)

    def touched(self):
        """What was asked of GitHub that changes something there."""
        return [line for line in self.asked("") if line.startswith(("release upload", "release create", "release edit")) or "PATCH" in line or "DELETE" in line or "POST" in line]

    def test_it_packs_signs_and_adds_the_same_as_the_workflow(self):
        self.publish("mac", self.mac())
        self.go()
        self.assertEqual(self.did, [("pack", self.sha, VERSION, "not-a-secret")])
        files = self.there()[0]
        self.assertEqual(set(files), {*MAC.values(), *WINDOWS.values(), "update.json", u.OLD_MANIFEST, u.OLD_SIGNATURE, MANIFEST})
        part = self.parts()["windows"]
        self.assertTrue(u.signed_by(u.public_keys(), part["manifest"].encode(), base64.b64decode(part["signature"])))
        # Again: it is out, and nothing is packed.
        self.stops("已经发布，不覆盖")
        self.assertEqual(len(self.did), 1)
        self.assertEqual(self.there()[0], files)

    def test_whatever_is_wrong_is_said_before_it_packs(self):
        self.publish("mac", self.mac())
        before = self.touched()
        def without(at):
            said = at.read_bytes()
            at.unlink()
            return lambda: (at.write_bytes(said), at.chmod(0o600))
        def instead(at, said):
            back = at.read_text() if at.exists() else None
            at.write_text(said)
            return lambda: at.write_text(back) if back is not None else at.unlink()
        def open_to_all():
            (self.signing / "windows-update.pem").chmod(0o644)
            return lambda: (self.signing / "windows-update.pem").chmod(0o600)
        with contextlib.redirect_stderr(io.StringIO()):
            for why, change in (
                ("没提交的改动", lambda: instead(self.repo / "x", "x")),
                ("^1$", lambda: instead(self.home / "commit", "0" * 40)),
                ("^1$", lambda: without(self.home / "commit")),
                ("^1$", lambda: without(self.home / "status")),
                ("^1$", lambda: instead(self.home / "status", "failure x")),
                ("没有签名用的私钥", lambda: without(self.signing / "windows-update.pem")),
                ("别的用户也能读", open_to_all),
                ("没有登录 GitHub 用的密钥", lambda: without(self.signing / "github-client-secret")),
                ("两边一起传.*gh run cancel 7", lambda: instead(self.home / "runs", json.dumps([{"id": 6, "status": "completed"}, {"id": 7, "status": "waiting"}]))),
            ):
                back = change()
                with self.subTest(why):
                    self.stops(why)
                back()
            with mock.patch.object(u, "KEYS", self.tmp / "none.json"):
                (self.tmp / "none.json").write_text('{"inUse": "", "spare": ""}')
                self.stops("还没有更新签名的公钥")
            self.stops("不是 Janus 的版本号", tag="v1.2")
        self.assertEqual((self.did, self.touched()), ([], before))
        # Nothing else was in the way.
        self.go()

    def test_the_commit_that_goes_out_is_the_tag_s_and_was_tested(self):
        """What the checks of the two say, which the terminal shows."""
        ready = SCRIPTS / "release-ready.sh"
        self.passes(ready, TAG, cwd=self.repo)
        (self.home / "commit").write_text("0" * 40)
        self.refused("这里检出的不是", ready, TAG, cwd=self.repo)
        (self.home / "commit").write_text(self.sha)
        (self.home / "status").unlink()
        self.refused("没有 janus/tested 标记", ready, TAG, cwd=self.repo)
        self.git("commit", "-q", "--allow-empty", "-m", "not on main")
        (self.home / "commit").write_text(self.git("rev-parse", "HEAD"))
        self.refused("只能打在 main 的提交上", ready, TAG, cwd=self.repo)

    def test_without_the_mac_s_release_it_makes_none_and_goes_on_from_there_later(self):
        self.stops("Mac 版还没有发布(.|\n)*--packed")
        self.assertEqual(self.touched(), [])
        self.publish("mac", self.mac())
        self.go("--packed")
        self.assertEqual([one[0] for one in self.did], ["pack"])
        self.assertIn("windows", self.parts())
        # Out already, by these very files: a text that was not written is.
        rel = self.there()[1]
        (self.home / "release.json").write_text(json.dumps({**rel, "body": ""}))
        self.go("--packed")
        self.assertEqual(self.links(self.there()[1]), [MAC["installer"], WINDOWS["installer"]])

    def test_only_what_was_packed_for_the_tag_is_gone_on_with(self):
        self.publish("mac", self.mac())
        before = self.touched()
        self.stops("不带 --packed 重新来", "--packed")
        # One that was packed to try has no secret in it, and is not what a release needs.
        (self.signing / "github-client-secret").unlink()
        (self.signing / "windows-update.pem").unlink()
        (self.home / "commit").unlink()
        (self.home / "status").unlink()
        self.assertIn("也没有发布", self.go("--dry-run"))
        self.assertEqual(self.did[0][3], "")
        self.assertTrue((self.repo / "dist" / "windows" / WINDOWS["installer"]).is_file())
        self.assertFalse((self.repo / "dist" / "windows" / u.OLD_SIGNATURE).exists())
        (self.home / "commit").write_text(self.sha)
        (self.home / "status").write_text("success")
        (self.signing / "windows-update.pem").write_bytes((self.keys / "in-use.pem").read_bytes())
        (self.signing / "windows-update.pem").chmod(0o600)
        self.stops("不带 --packed 重新来", "--packed")
        (self.repo / "dist" / "windows-packed.json").write_text(json.dumps({"tag": TAG, "commit": "0" * 40}))
        self.stops("不带 --packed 重新来", "--packed")
        self.assertEqual(self.touched(), before)

    def test_what_is_not_signed_as_the_app_asks_does_not_go_out(self):
        self.publish("mac", self.mac())
        before, signed = self.touched(), u.sign
        def then(change):
            def sign(folder, tag, private):
                signed(folder, tag, private)
                change(folder)
            return mock.patch.object(u, "sign", sign)
        def stranger(folder):
            u.put(folder, self.keys / "stranger.pem")
        def another(folder):
            parts = release_files.read((folder / MANIFEST).read_text())
            parts["windows"]["manifest"] = parts["windows"]["manifest"].replace("2026.12.01", "2026.12.02")
            release_files.write(folder / MANIFEST, parts)
        for change in (stranger, another, lambda folder: (folder / u.OLD_SIGNATURE).unlink()):
            with then(change):
                self.stops("没有签名，或者签名不对")
        # A key that is none of the app's.
        (self.signing / "windows-update.pem").write_bytes((self.keys / "stranger.pem").read_bytes())
        self.stops("对不上")
        # The app inside asks for others: it was packed for a test.
        (self.signing / "windows-update.pem").write_bytes((self.keys / "in-use.pem").read_bytes())
        self.did.clear()
        with mock.patch.object(u, "for_release", side_effect=SystemExit("不是正式版的公钥")):
            self.stops("不是正式版的公钥")
        self.assertEqual([one[0] for one in self.did], ["pack"])
        self.assertEqual(self.touched(), before)

    def test_the_workflow_that_began_meanwhile_is_not_joined(self):
        self.publish("mac", self.mac())
        before = self.touched()
        def pack(*args):
            self.pack(*args)
            (self.home / "runs").write_text(json.dumps([{"id": 7, "status": "in_progress"}]))
        with mock.patch.object(release_windows, "pack", pack):
            self.stops("两边一起传(.|\n)*--packed")
        self.assertEqual(self.touched(), before)

    def test_one_whose_packing_failed_is_not_kept(self):
        self.publish("mac", self.mac())
        def damaged(*args):
            self.pack(*args)
            (args[-1] / WINDOWS["delta"]).write_bytes(b"cut short")
        for pack, why in ((mock.Mock(side_effect=SystemExit("✗ 打包")), "✗ 打包"), (damaged, "和更新清单说的不一样")):
            with self.subTest(why), mock.patch.object(release_windows, "pack", pack):
                self.stops(why)
            self.assertFalse((self.repo / "dist" / "windows").exists())
        self.stops("不带 --packed 重新来", "--packed")

    def test_no_program_is_handed_the_secrets(self):
        self.publish("mac", self.mac())
        seen = []
        def pack(*args):
            seen.append({name: os.environ.get(name) for name in ("JANUS_GITHUB_CLIENT_SECRET", "WINDOWS_UPDATE_KEY")})
            self.pack(*args)
        with mock.patch.object(release_windows, "pack", pack):
            self.go(JANUS_GITHUB_CLIENT_SECRET="given", WINDOWS_UPDATE_KEY="a key")
        self.assertEqual(seen, [{"JANUS_GITHUB_CLIENT_SECRET": None, "WINDOWS_UPDATE_KEY": None}])
        self.assertEqual(self.did[0][3], "given")


class InWindows(unittest.TestCase):
    """What is asked of the machine, without one."""

    def test_a_difference_that_gives_another_package_is_seen(self):
        import package

        with tempfile.TemporaryDirectory() as tmp:
            at = [Path(tmp) / name for name in ("whole", "same", "other", "less")]
            for path, inside in zip(at, ({"a": "1", "b": "2"}, {"b": "2", "a": "1"}, {"a": "1", "b": "3"}, {"a": "1"}), strict=True):
                with zipfile.ZipFile(path, "w") as z:
                    for name, said in inside.items():
                        z.writestr(name, said)
            self.assertEqual([package.differences(one, at[0]) for one in at[1:]], [[], ["b"], ["b"]])

    def test_the_secret_is_in_the_file_that_is_given_and_nowhere_else(self):
        did, given = [], []
        def vm(*args):
            did.append(args[0])
            if args[0] == "give":
                given.append((Path(args[1]).read_text(), Path(args[1]).stat().st_mode & 0o777, args[1]))
        def step(one):
            did.append(one.name)
            self.assertNotIn("the-secret", repr(one))
            return 0, 1.0
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()), mock.patch.object(janus_tests, "vm", vm), mock.patch.object(janus_tests, "run_step", step), \
                mock.patch.object(janus_tests, "put_checkout"), mock.patch.object(janus_tests, "collect"), mock.patch.object(release_windows.winvm, "scp"), \
                mock.patch.object(release_windows.winvm, "powershell"), mock.patch.object(release_windows.packing, "fetch"), \
                mock.patch.object(release_windows.winvm, "copy", lambda *_: did.append("copy")):
            release_windows.pack("c", VERSION, "the-secret", None, 14, Path(tmp) / "out", Path(tmp))
        self.assertEqual(did, ["start", "give", "pack", "take-back", "copy", "stop"])
        self.assertEqual(given[0][:2], ("the-secret", 0o600))
        self.assertFalse(Path(given[0][2]).exists())


@unittest.skipUnless(sys.platform == "darwin", "signs with macOS's own programs")
class Certificate(Release):
    def test_the_command_has_it_and_the_mac_is_as_before(self):
        keys = self.tmp / "signing"
        self.passes(ROOT / "frontend/macos/scripts/make-signing-cert.sh", keys)
        given = {"MACOS_SIGNING_P12": base64.b64encode((keys / "janus-signing.p12").read_bytes()).decode(), "MACOS_SIGNING_PASSWORD": (keys / "janus-signing.password").read_text()}
        before = self.passes("security", "list-keychains", "-d", "user")
        run = ROOT / "frontend/macos/scripts/with-signing-cert.sh"
        said = self.passes(run, "bash", "-c", 'cp /usr/bin/true "$0" && codesign --force --sign "$JANUS_SIGN_IDENTITY" --keychain "$JANUS_SIGN_KEYCHAIN" "$0" && codesign -d -r- "$0" && echo "left:${MACOS_SIGNING_P12:-}${MACOS_SIGNING_PASSWORD:-}." && echo "at:$JANUS_SIGN_KEYCHAIN"',
                           self.tmp / "signed", **given)
        self.assertIn("certificate leaf", said)
        self.assertIn("left:.", said)
        self.assertFalse(Path(said.split("at:")[1].strip()).exists())
        self.assertEqual(self.run_(run, "false", **given)[0], 1)
        self.refused("没有签名证书", run, "true")
        self.assertEqual(self.passes("security", "list-keychains", "-d", "user"), before)


if __name__ == "__main__":
    unittest.main()
