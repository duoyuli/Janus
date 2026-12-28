#!/usr/bin/env python3
"""Tests of how a release goes out (`.github/scripts/`): what publish_release.py puts on a release and what it refuses to change, the mark
`janus/tested` that a release asks for, and what stops `just release-mac` before it builds. GitHub is a stand-in `gh` that keeps one
release in a file, and the keys are made for the test. Run: `python3 -I backend/e2e/test_release.py`.
"""

import argparse
import base64
import contextlib
import hashlib
import io
import json
import os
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
import janus_tests  # noqa: E402
import lib  # noqa: E402
import publish_release  # noqa: E402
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
        rel["assets"] = [a for a in rel["assets"] if a["name"] != p.name]
        rel["assets"].append({"name": p.name, "state": "uploaded", "digest": "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest()})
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


def sums(folder, names):
    return "".join(f"{hashlib.sha256((folder / n).read_bytes()).hexdigest()}  {n}\n" for n in names)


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


class Publishing(Release):
    def mac(self, version=VERSION, said=b"app"):
        folder = self.tmp / "mac"
        folder.mkdir(exist_ok=True)
        names = [f"Janus-{version}.dmg", f"Janus-{version}-app.tar.gz", f"Janus-{version}-node.tar.gz", "update.json"]
        for name in names:
            (folder / name).write_bytes(said + name.encode())
        (folder / "SHA256SUMS.txt").write_text(sums(folder, names))
        return folder

    def windows(self):
        """As package.py leaves it, for the keys the repository names; signed by nobody."""
        from package import package_version

        folder = self.tmp / "windows"
        folder.mkdir()
        packed = package_version(VERSION)
        full = f"Janus-{packed}-full.nupkg"
        with zipfile.ZipFile(folder / full, "w") as z:
            z.writestr("lib/app/Janus.dll", "MZ" + "\0".join(u.public_keys()))
        data = (folder / full).read_bytes()
        (folder / u.MANIFEST).write_text(json.dumps({"Assets": [{"PackageId": "Janus", "Version": packed, "Type": "Full", "FileName": full, "Size": len(data),
                                                               "SHA256": hashlib.sha256(data).hexdigest()}]}))
        (folder / f"Janus-{VERSION}-setup.exe").write_bytes(b"setup")
        (folder / "SHA256SUMS-windows.txt").write_text(sums(folder, [full, f"Janus-{VERSION}-setup.exe", u.MANIFEST]))
        return folder

    def publish(self, *args):
        return [SCRIPTS / "publish_release.py", *args]

    def test_the_mac_s_files_go_out_once_and_stay_as_they_are(self):
        mac = self.mac()
        self.passes(*self.publish("unpublished", TAG))
        self.passes(*self.publish("mac", mac, TAG))
        files, rel = self.there()
        self.assertEqual(set(files), {p.name for p in mac.iterdir()})
        self.assertEqual(len(files), 5)
        self.assertIn("系统设置 › 隐私与安全性", rel["body"])
        self.assertNotIn("setup.exe", rel["body"].split("\n---\n")[1])
        # Again: nothing to do. Others in their place: refused, and nothing is touched.
        self.passes(*self.publish("mac", mac, TAG))
        self.refused("不覆盖", *self.publish("unpublished", TAG))
        self.refused("不覆盖", *self.publish("mac", self.mac(said=b"another build"), TAG))
        self.assertEqual(self.there()[0], files)
        self.assertEqual(self.asked("release upload"), [])

    def test_one_that_stopped_halfway_is_completed(self):
        mac = self.mac()
        # gh leaves the draft it was filling.
        self.refused("没有成功", *self.publish("mac", mac, TAG), GH_BREAKS_AT="update.json")
        self.assertTrue(self.there()[1]["isDraft"])
        self.passes(*self.publish("unpublished", TAG))
        self.passes(*self.publish("mac", mac, TAG))
        files, rel = self.there()
        self.assertEqual((len(files), rel["isDraft"]), (5, False))
        self.assertTrue(self.asked("release upload")[-1].split(" --")[0].endswith("update.json"))

    def test_what_cannot_be_read_is_not_taken_for_nothing(self):
        self.refused("读不到", *self.publish("mac", self.mac(), TAG), GH_DOWN="1")
        self.assertEqual(self.asked("release create"), [])

    def test_only_the_files_of_the_version_go_out(self):
        mac = self.mac()
        (mac / "update.json").write_text("changed")
        self.refused("不一样", *self.publish("mac", mac, TAG))
        self.refused("不对", *self.publish("mac", self.mac("2020.01.01"), TAG))
        self.refused("缺少", *self.publish("notes", "v2020.01.01"))
        self.assertFalse((self.home / "release.json").exists())

    def test_windows_comes_after_the_mac_and_signed(self):
        windows = self.windows()
        self.refused("没有签名", *self.publish("windows", windows, TAG))
        self.refused("还没有发布", *self.publish("wait-for-mac", TAG, 0))
        self.passes(*self.publish("mac", self.mac(), TAG))
        self.passes(*self.publish("wait-for-mac", TAG, 0))
        self.refused("没有签名", *self.publish("windows", windows, TAG))
        self.assertEqual(self.asked("release upload"), [])

    def test_a_signed_list_goes_up_last_and_both_say_how_to_install(self):
        """All of Windows' way out, with a test's keys: signed with the key as the workflow gives it, then added to the Mac's release."""
        keys = self.tmp / "keys"
        u.trial(keys)
        self.passes(*self.publish("mac", self.mac(), TAG))
        with mock.patch.object(u, "KEYS", keys / "keys.json"), mock.patch.dict(os.environ, self.env, clear=True), contextlib.redirect_stdout(io.StringIO()):
            windows = self.windows()
            u.sign(windows, TAG, (keys / "in-use.pem").read_bytes())
            publish_release.publish("windows", windows, TAG)
            publish_release.publish("windows", windows, TAG)
        files, rel = self.there()
        self.assertEqual(set(files), {p.name for p in windows.iterdir()} | {p.name for p in self.mac().iterdir()})
        self.assertEqual(list(files)[-1], u.MANIFEST)
        self.assertEqual(len(self.asked("release upload")), 2)
        # The Mac's once more, as a rerun does: Windows' words stay.
        self.passes(*self.publish("mac", self.mac(), TAG))
        self.assertEqual(self.there()[1]["body"], rel["body"])
        for name in (f"Janus-{VERSION}.dmg", f"Janus-{VERSION}-setup.exe"):
            self.assertIn(name, rel["body"].split("\n---\n")[1])

    def test_neither_platform_takes_the_other_s_words_away(self):
        self.passes(*self.publish("mac", self.mac(), TAG))
        rel = self.there()[1]
        rel["assets"].append({"name": "releases.win.json", "state": "uploaded", "digest": "sha256:0"})
        (self.home / "release.json").write_text(json.dumps(rel))
        self.passes(*self.publish("mac", self.mac(), TAG))
        body = self.there()[1]["body"].split("\n---\n")[1]
        self.assertIn(f"Janus-{VERSION}.dmg", body)
        self.assertIn(f"Janus-{VERSION}-setup.exe", body)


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
        self.sha = self.commit("one")
        (self.home / "commit").write_text(self.sha)

    def git(self, *args):
        return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args], cwd=self.repo, check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, said):
        self.git("commit", "-q", "--allow-empty", "-m", said)
        return self.git("rev-parse", "HEAD")

    def report(self, **changed):
        """As `just e2e` leaves it."""
        at = self.tmp / "summary.json"
        at.write_text(json.dumps({"system": "mac", "commit": self.sha, "whole": True, "args": ["--packaged", "--real"], "command": "just e2e --packaged --real", "seconds": 1, "passed": True,
                                  "steps": [{"name": "应用测试", "passed": True}], **changed}))
        return at

    def windows(self, only=(), failed=None, known=(), **changed):
        """As `just e2e-windows run` leaves it, written by what writes it."""
        todo = janus_tests.steps(only)
        came = {step.name: (1 if step.name == failed else 0, 60.0) for step in todo}
        out = Path(tempfile.mkdtemp(dir=self.tmp))
        janus_tests.write_json(changed.pop("commit", self.sha), argparse.Namespace(only=list(only)), todo, came, 100, list(known), out)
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
            ("只跑了一部分", {"whole": False}),
            ("just e2e 缺 --packaged、--real，", {"args": [], "command": "just e2e"}),
            ("缺 --real，", {"args": ["--packaged"]}),
            ("缺 --packaged，", {"args": ["--real", "--keep"]}),
            ("应用测试", {"passed": False, "steps": [{"name": "应用测试", "passed": False}]}),
            ("应用测试", {"steps": [{"name": "应用测试", "passed": False}]}),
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
        self.commit("two")
        self.refused("这份报告测的是", *self.mark(*old), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())

    def test_nor_is_one_the_windows_tests_do_not_vouch_for(self):
        without = self.windows()
        without.write_text(json.dumps({k: v for k, v in json.loads(without.read_text()).items() if k != "known"}))
        for why, *reports in (
            ("还缺 windows", self.report()),
            ("还缺 mac", self.windows()),
            ("不能算数", self.report(), self.windows(commit=None)),
            ("这份报告测的是", self.report(), self.windows(commit="0" * 40)),
            ("just e2e-windows run --only window 只跑了一部分", self.report(), self.windows(only=["window"])),
            ("没有全部通过：后端测试", self.report(), self.windows(failed="backend")),
            ("没有全部通过", self.report(), self.windows(failed="service")),
            ("不是 just e2e 或 just e2e-windows 的报告", self.report(), without),
        ):
            with self.subTest(why):
                self.refused(why, *self.mark(*reports), cwd=self.repo)
        self.assertFalse((self.home / "status").exists())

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


class Retrying(Release):
    NO_MACHINE = (0, "The job was not acquired by Runner of type hosted even after multiple attempts")

    def retry(self, *stopped, attempt=1):
        (self.home / "run").write_text(json.dumps({"attempt": attempt, "stopped": stopped}))
        return [SCRIPTS / "retry-release.sh", "7"]

    def test_only_a_run_that_got_no_machine_is_queued_again(self):
        self.passes(*self.retry((9, "Process completed with exit code 1.")))
        self.passes(*self.retry((0, "The run was canceled by a person.")))
        self.passes(*self.retry(self.NO_MACHINE, (9, "Process completed with exit code 1.")))
        self.refused("just release-mac", *self.retry(self.NO_MACHINE, attempt=10))
        self.assertEqual(self.asked("rerun-failed-jobs"), [])
        self.passes(*self.retry(self.NO_MACHINE, attempt=9))
        self.assertEqual(len(self.asked("runs/7/rerun-failed-jobs")), 1)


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
