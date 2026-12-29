#!/usr/bin/env python3
"""Tests of how `frontend/windows/e2e/product.py` runs the Windows app's scenarios side by side: no window opens
while another scenario may have a menu open. And of what `install.py` tries of an installer. They run anywhere, with scenarios and apps of their own.
Run: `python3 -I backend/e2e/test_windows_app.py`.
"""

import os
import random
import sys
import tempfile
import threading
import time
import unittest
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
import product  # noqa: E402
import scenarios  # noqa: E402


class Beside(unittest.TestCase):
    def run_all(self, kinds, body):
        """What happened, in order, as `body` runs for each of `kinds` (name: how it is marked), three at once."""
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
                mock.patch.object(sys, "argv", ["product.py", "--beside", "3", "--out", os.path.join(tmp, "out")]):
            code = product.main()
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


class Installer(unittest.TestCase):
    def tried(self, *asked):
        """The stages that a command line of `install.py` runs, none of them for real."""
        ran = []

        def run_scenario(stage, _ctx, name):
            ran.append((name, stage.__name__))
            return mock.Mock(passed=True)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.multiple(install, run_scenario=run_scenario, write_report=mock.Mock(), processes=dict, crashes=list, keep_dumps=mock.Mock(),
                                                                      entry=mock.Mock(side_effect=[None, *[{"DisplayName": "Janus"}] * 9])), mock.patch.object(
                sys, "argv", ["install.py", "--package", tmp, "--version", "2026.12.29", "--out", tmp, *asked]):
            self.assertEqual(install.main(), 0)
        return [name for name, _ in ran]

    def test_a_release_is_only_seen_to_work_and_a_test_does_the_rest(self):
        after = ("--next", "n", "--next-version", "2999.01.01")
        self.assertEqual(self.tried(), ["install", "open", "uninstall"])
        self.assertEqual(self.tried(*after), ["install", "open", "agent", "update", "uninstall"])
        self.assertEqual(self.tried(*after, "--official"), ["install", "open", "update", "uninstall"])

    def test_half_a_command_line_is_refused(self):
        for asked in (("--official",), ("--next", "n"), ("--next-version", "2999.01.01")):
            with self.subTest(asked), mock.patch.object(sys, "stderr"), self.assertRaises(SystemExit) as said:
                self.tried(*asked)
            self.assertEqual(said.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
