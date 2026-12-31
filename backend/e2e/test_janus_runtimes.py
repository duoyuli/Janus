#!/usr/bin/env python3
"""Tests of frontend/macos/e2e/janus_runtimes.py: which of the runtimes this Mac's Janus has installed the `--real`
scenarios take, and what a scenario's Janus home gets. On stand-in folders, on a Mac alone (`cp -c`).
Run: `python3 -I backend/e2e/test_janus_runtimes.py`.
"""

import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "frontend", "macos", "e2e")]
import janus_runtimes as j  # noqa: E402
from lib import FIXED_RUNTIMES, RUNTIME_PACKAGES, installed, stand_in_runtimes  # noqa: E402

VERSIONS = {"codex": "2.18.0", "claude": "0.120.1", "pi": FIXED_RUNTIMES["pi"][1]}


class RuntimesTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="janus-runtimes-test-")
        self.addCleanup(shutil.rmtree, self.tmp)
        self.mac, self.home = os.path.join(self.tmp, "mac"), os.path.join(self.tmp, "home")
        for kind, version in VERSIONS.items():
            self.install(kind, version)
        stand_in_runtimes(self.home, sys.executable)

    def install(self, kind, version):
        package = FIXED_RUNTIMES[kind][0] if kind in FIXED_RUNTIMES else RUNTIME_PACKAGES[kind]
        folder = os.path.join(self.mac, kind, version)
        for name in (f"node_modules/{package}/package.json", self.program(kind)):
            os.makedirs(os.path.dirname(os.path.join(folder, name)), exist_ok=True)
            with open(os.path.join(folder, name), "w") as f:
                f.write(f"{kind} {version}")
        installed(os.path.join(self.mac, kind), kind, version, package)

    @staticmethod
    def program(kind):
        return j.PROGRAMS[kind].replace("*", "some-triple")

    def take(self):
        """What a scenario's home gets of what is installed: {kind: what `put` says}."""
        self.copy = os.path.join(self.tmp, "copy")
        with contextlib.redirect_stdout(io.StringIO()):
            j.take(VERSIONS, self.copy, self.mac)
        return j.put(self.copy, self.home, VERSIONS)

    def there(self, kind, *parts):
        return os.path.join(self.home, "cache", "runtimes", kind, *parts)

    def test_what_is_installed_takes_the_place_of_the_stand_ins(self):
        before = sorted(os.walk(self.mac))
        self.assertEqual(self.take(), {kind: {"version": v} for kind, v in VERSIONS.items()})
        for kind, version in VERSIONS.items():
            self.assertEqual(os.readlink(self.there(kind, "current")), version)
            with open(self.there(kind, "current", self.program(kind))) as f:
                self.assertEqual(f.read(), f"{kind} {version}")
            self.assertEqual(sorted(os.listdir(self.there(kind))), sorted([version, "current"]))
        self.assertEqual(sorted(os.walk(self.mac)), before)

    def test_what_a_scenario_does_to_its_own_reaches_no_other(self):
        self.take()
        shutil.rmtree(self.there("codex"))
        self.assertTrue(os.path.isfile(os.path.join(self.copy, "codex", "2.18.0", self.program("codex"))))
        self.assertTrue(os.path.isfile(os.path.join(self.mac, "codex", "2.18.0", self.program("codex"))))

    def test_what_is_not_installed_is_left_to_npm(self):
        shutil.rmtree(os.path.join(self.mac, "codex"))
        found = self.take()
        self.assertIn("没有装", found["codex"]["missing"])
        self.assertFalse(os.path.exists(self.there("codex")), "the stand-in is no real Codex")
        self.assertEqual(found["claude"], {"version": "0.120.1"})
        shutil.rmtree(self.mac)
        shutil.rmtree(self.copy)
        self.assertTrue(all("missing" in one for one in self.take().values()))

    def test_one_without_its_program_is_left_to_npm(self):
        for kind, version in VERSIONS.items():
            os.remove(os.path.join(self.mac, kind, version, self.program(kind)))
        for kind, one in self.take().items():
            self.assertIn("不完整", one["missing"])
            self.assertFalse(os.path.exists(self.there(kind)))
            self.assertFalse(os.path.exists(os.path.join(self.copy, kind)))

    def test_a_pi_of_another_janus_is_left_to_npm(self):
        os.remove(os.path.join(self.mac, "pi", "current"))
        self.install("pi", "0.0.1")
        self.assertIn("0.0.1", self.take()["pi"]["missing"])

    def test_a_version_replaced_while_it_is_copied_is_copied_again(self):
        clone, begun = j._clone, []

        def replaced(folder, into):
            done = clone(folder, into)
            if not begun:
                begun.append(folder)
                os.remove(os.path.join(self.mac, "codex", "current"))
                self.install("codex", "2.19.0")
            return done
        with mock.patch.object(j, "_clone", replaced), contextlib.redirect_stdout(io.StringIO()):
            j.take(["codex"], os.path.join(self.tmp, "copy"), self.mac)
        with open(os.path.join(self.tmp, "copy", j.LIST)) as f:
            self.assertEqual(json.load(f), {"codex": {"version": "2.19.0"}})
        self.assertEqual(os.listdir(os.path.join(self.tmp, "copy", "codex")), ["2.19.0"])

    def test_the_report_says_a_version_that_was_replaced(self):
        for current, passed in (("2.18.0", True), ("2.19.0", False)):
            said = []
            j.check(lambda *_: {"runtimes": [{"id": "codex", "current": current}]}, lambda ok, what: said.append((bool(ok), what)), {"codex": {"version": "2.18.0"}})
            self.assertEqual([ok for ok, _ in said], [passed])
            self.assertIn("本机 Janus", said[0][1])


if __name__ == "__main__":
    unittest.main()
