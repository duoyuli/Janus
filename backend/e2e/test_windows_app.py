#!/usr/bin/env python3
"""Tests of how `frontend/windows/e2e/product.py` runs the Windows app's scenarios side by side: no window opens
while another scenario may have a menu open. Of a key that did not reach the app. And of what `install.py` tries of an installer, and `package.py` sees in what it packed. They run anywhere, with scenarios and apps of their own.
Run: `python3 -I backend/e2e/test_windows_app.py`.
"""

import contextlib
import io
import json
import os
import random
import sys
import tempfile
import threading
import time
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "frontend", "windows", "e2e"))
if os.name != "nt":
    # What only Windows has: the scenarios themselves do not run here.
    for name in ("host_windows", "winreg", "msvcrt"):
        sys.modules[name] = mock.MagicMock(name=name)
    os.environ |= {name: "/nowhere" for name in ("LOCALAPPDATA", "APPDATA", "USERPROFILE", "SystemRoot")}
import install  # noqa: E402
import package  # noqa: E402
import product  # noqa: E402
import scenarios  # noqa: E402
import lib  # noqa: E402  (product puts where it and `app` are on the path)
import app as driven  # noqa: E402


class Beside(unittest.TestCase):
    def run_all(self, kinds, body, *asked, look=lambda out: None):
        """What happened, in order, as `body` runs for each of `kinds` (name: how it is marked), three at once. `look` is given the report's folder at the end."""
        seen, lock = [], threading.Lock()

        def note(*what):
            with lock:
                seen.append(what)

        class App:
            def __init__(self, binary, home, *_a, **_kw):
                self.name = os.path.basename(os.path.dirname(home))

            def do(self, *_lines, timeout=0):
                time.sleep(random.uniform(0, 0.05))
                note("window", self.name)

            def quit(self):
                pass

            def collect_shots(self, _to):
                pass

        chosen = {}
        for name, marks in kinds.items():
            def fn(ctx, c, name=name):
                """一句"""
                body(name, ctx, note)
                c(True, "成立")
            fn.beside, fn.menus = bool(marks), "menus" in marks
            chosen[name] = fn
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.multiple(product, SCENARIOS=chosen, scratch=lambda _: tmp, build_server=lambda: "", build_app=lambda: ""), \
                mock.patch.multiple(scenarios, App=App, stand_in=lambda _: None), \
                mock.patch.object(sys, "argv", ["product.py", "--beside", "3", "--out", os.path.join(tmp, "out"), *asked]):
            code = product.main()
            look(Path(tmp, "out"))
        return code, seen

    def test_no_window_opens_once_one_of_the_group_goes_on(self):
        def body(name, ctx, note):
            ctx.open()
            note("menu", name)
            time.sleep(random.uniform(0, 0.05))
            note("closed", name)

        kinds = {"a": ["menus"], "b": ["beside"], "c": ["menus"], "d": ["menus"], "e": ["menus"], "f": ["menus"], "g": ["beside"], "h": []}
        for _ in range(10):
            code, seen = self.run_all(kinds, body)
            self.assertEqual(code, 0)
            opened = set()
            for what, name in seen:
                if what == "window":
                    self.assertFalse(opened & {"a", "c", "d", "e", "f"}, f"{name} opened a window over a menu: {seen}")
                elif what == "menu":
                    opened.add(name)
                else:
                    opened.discard(name)

    def test_one_that_ends_before_its_window_keeps_nobody_waiting(self):
        def body(name, ctx, note):
            if name == "a":
                raise scenarios.lib.Failure("先坏了")
            ctx.open()
            note("on", name)

        code, seen = self.run_all({"a": ["menus"], "b": ["menus"], "c": ["menus"]}, body)
        self.assertEqual((code, sorted(n for w, n in seen if w == "on")), (1, ["b", "c"]))

    def test_a_second_window_is_refused(self):
        def body(_name, ctx, _note):
            ctx.open()
            ctx.open()

        self.assertEqual(self.run_all({"a": ["menus"]}, body)[0], 1)


class Again(unittest.TestCase):
    run_all = Beside.run_all

    def again(self, fails, *asked):
        """`fails`: how often each of three scenarios fails before it passes. Returns the exit code, how often each ran, and the files of the report."""
        ran, found = dict.fromkeys(fails, 0), {}

        def body(name, ctx, note):
            ran[name] += 1
            ctx.open()
            if ran[name] <= fails[name]:
                raise scenarios.lib.Failure(f"第 {ran[name]} 次坏了")

        def look(out):
            found.update({at.relative_to(out).as_posix(): at.read_text(encoding="utf-8") for at in out.rglob("*.*") if at.suffix in (".json", ".md")})
        code, _ = self.run_all({name: ["beside"] for name in fails}, body, *asked, look=look)
        return code, ran, found

    def test_one_that_failed_runs_once_more_and_is_told_apart(self):
        code, ran, found = self.again({"a": 0, "b": 1}, "--again")
        self.assertEqual((code, ran), (0, {"a": 1, "b": 2}))
        self.assertEqual(json.loads(found["flaky.json"]), {"b": ["第 1 次坏了"]})
        self.assertEqual({s["name"]: s["passed"] for s in json.loads(found["report.json"])["scenarios"]}, {"a": True, "b": True})
        self.assertIn("偶发，第一次没过、单独再跑才过：b：第 1 次坏了", found["report.md"])

    def test_one_that_fails_twice_failed(self):
        code, ran, found = self.again({"a": 9, "b": 0}, "--again")
        self.assertEqual((code, ran, json.loads(found["flaky.json"])), (1, {"a": 2, "b": 1}, {}))

    def test_nothing_runs_again_unasked(self):
        code, ran, found = self.again({"a": 1})
        self.assertEqual((code, ran, "flaky.json" in found), (1, {"a": 1}, False))


class Missed(unittest.TestCase):
    def test_a_key_that_did_not_reach_the_app_ends_the_scenario(self):
        """The app here is a stand-in that takes each batch and writes the state the driver would."""
        def told(app, *lines, **state):
            def answer():
                at = Path(app.dir)
                while not (at / "cmd").exists() or not (at / "cmd").stat().st_size:
                    time.sleep(0.01)
                name = (at / "cmd").read_text(encoding="utf-8").split("state ")[-1].strip()
                (at / "cmd").write_text("")
                (at / f"{name}.json").write_text(json.dumps(state), encoding="utf-8")
            writer = threading.Thread(target=answer)
            writer.start()
            try:
                return app.do(*lines)
            finally:
                writer.join()
        with tempfile.TemporaryDirectory() as tmp:
            app = object.__new__(driven.App)
            app.dir, app.n, app.lock, app.proc = tmp, 0, threading.Lock(), mock.Mock(poll=lambda: None)
            self.assertEqual(told(app, "letters 审查", missed=[], focused="找人")["focused"], "找人")
            with self.assertRaisesRegex(lib.Failure, "没打进去.*letters 审查: in front is"):
                told(app, "letters 审查", "key down", missed=["letters 审查: in front is ConsoleWindowClass"])


class Until(unittest.TestCase):
    def waited(self, *states):
        app = object.__new__(driven.App)
        with mock.patch.object(driven.App, "do", side_effect=[*states]), mock.patch.object(driven.time, "sleep"):
            return app.until(lambda s: s["heading"].startswith("Files"), "读到标题")

    def test_what_is_not_read_yet_is_waited_for(self):
        self.assertEqual(self.waited({}, {"heading": None}, {"heading": "Files: 3"}), {"heading": "Files: 3"})

    def test_what_never_comes_fails(self):
        app = object.__new__(driven.App)
        with mock.patch.object(driven.App, "do", return_value={"heading": None}), self.assertRaises(lib.Failure):
            app.until(lambda s: s["heading"].startswith("Files"), "读到标题", timeout=0.1)


class Installer(unittest.TestCase):
    def tried(self, *asked):
        """The stages that a command line of `install.py` runs, none of them for real."""
        ran = []

        def run_scenario(stage, _ctx, name):
            ran.append((name, stage.__name__))
            return mock.Mock(passed=True)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.multiple(install, run_scenario=run_scenario, write_report=mock.Mock(), processes=dict, crashes=list,
                                                                      entry=mock.Mock(side_effect=[None, *[{"DisplayName": "Janus"}] * 9])), mock.patch.object(
                sys, "argv", ["install.py", "--package", tmp, "--version", "2026.12.29", "--out", tmp, *asked]):
            self.assertEqual(install.main(), 0)
        return [name for name, _ in ran]

    AFTER = ("--next", "n", "--next-version", "2999.01.01")

    def test_the_one_for_people_is_only_asked_what_its_keys_decide(self):
        self.assertEqual(self.tried(*self.AFTER), ["install", "open", "agent", "update", "uninstall"])
        self.assertEqual(self.tried(*self.AFTER, "--official"), ["install", "open", "update", "uninstall"])

    def test_without_a_release_to_update_to_it_does_not_start(self):
        for asked in ((), ("--official",), self.AFTER[:2], self.AFTER[2:]):
            with self.subTest(asked), mock.patch.object(sys, "stderr"), self.assertRaises(SystemExit) as said:
                self.tried(*asked)
            self.assertEqual(said.exception.code, 2)

class Packed(unittest.TestCase):
    def look(self, change=lambda files: None, installer=lambda package: b"MZ" + package + b"end"):
        """What `whole` says of a package of a folder with two programs in it, once `change` was at what is in the package."""
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
            app, out = Path(tmp, "app"), Path(tmp, "out")
            files = {"Janus.exe": b"app", "node/node.exe": b"node", "Janus.pdb": b"symbols", "createdump.exe": b"dumps"}
            for name, said in files.items():
                (app / name).parent.mkdir(parents=True, exist_ok=True)
                (app / name).write_bytes(said)
            del files["Janus.pdb"], files["createdump.exe"]
            files["Squirrel.exe"] = b"updater"
            change(files)
            out.mkdir()
            called = package.release_files.names("windows", "2026.12.29")
            with zipfile.ZipFile(out / called["full"], "w") as z:
                for name, said in files.items():
                    z.writestr(f"lib/app/{name}", said)
            (out / called["installer"]).write_bytes(installer((out / called["full"]).read_bytes()))
            package.whole(app, out, "2026.12.29")

    def test_all_that_was_looked_at_is_in_the_package_and_that_in_the_installer(self):
        self.look()
        for said, change in (("node/node.exe", lambda files: files.pop("node/node.exe")), ("Janus.exe", lambda files: files.update({"Janus.exe": b"another"})),
                             ("Squirrel.exe", lambda files: files.pop("Squirrel.exe"))):
            with self.subTest(said), self.assertRaisesRegex(SystemExit, f"1 个：{said}"):
                self.look(change)
        with self.assertRaisesRegex(SystemExit, "不是同一个"):
            self.look(installer=lambda package: b"MZ" + package[:-1])


if __name__ == "__main__":
    unittest.main()
