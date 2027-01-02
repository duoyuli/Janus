#!/usr/bin/env python3
"""Tests of the end-to-end tests' shared harness (lib.py): what a run says while it waits for the
machine's lock. Run: `python3 -I backend/e2e/test_lib.py` (run as a script, it writes no bytecode
into the checkout).
"""

import fcntl
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lib  # noqa: E402

HOLDER = "just e2e --only private-thing，进程 1，目录 /Users/someone/private，10:00:00 开始"


class MachineLock(unittest.TestCase):
    def queue(self, env, *lock):
        """What `machine_lock(…, *lock)` says while another run holds the lock, which that one lets
        go of once this one has said it waits."""
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as tmp:
            path, said = os.path.join(tmp, "lock"), []
            holder = open(path, "a+")
            self.addCleanup(holder.close)
            fcntl.flock(holder, fcntl.LOCK_EX)
            holder.write(HOLDER)
            holder.flush()

            def say(text):
                said.append(text)
                holder.close()

            clean = {k: v for k, v in os.environ.items() if k not in ("CI", lib.E2E_LOCK_HELD, lib.TEST_LOCK_HELD)}
            with mock.patch.dict(os.environ, {**clean, **env}, clear=True), mock.patch.object(lib, "say", say), mock.patch.object(lib, "_held_lock", []) as held:
                lib.machine_lock("just test", path, *lock)
                held[0].close()
        self.assertEqual(len(said), 2)
        return "\n".join(said)

    LOCKS = {"端到端测试": (), "完整的后端测试": (lib.TEST_LOCK_HELD, "完整的后端测试")}

    def test_in_ci_nobody_reads_what_the_other_run_is(self):
        for kind, lock in self.LOCKS.items():
            with self.subTest(kind=kind):
                said = self.queue({"CI": "true"}, *lock)
                self.assertIn(f"另一套{kind}正在运行", said)
                for private in ("just", "private", "/Users", "进程"):
                    self.assertNotIn(private, said)

    def test_on_this_mac_it_is_named(self):
        for kind, lock in self.LOCKS.items():
            with self.subTest(kind=kind):
                self.assertIn(f"另一套{kind}正在运行（{HOLDER}）", self.queue({}, *lock))

    def test_whoever_waits_is_seen_and_gets_it_once_let_go(self):
        with tempfile.TemporaryDirectory(prefix="janus-e2e-test-") as tmp:
            path, here = os.path.join(tmp, "lock"), os.path.dirname(os.path.abspath(__file__))
            clean = {k: v for k, v in os.environ.items() if k not in ("CI", lib.E2E_LOCK_HELD)}
            with mock.patch.dict(os.environ, clean, clear=True):
                lock = lib.machine_lock("just perf-app", path)
                self.assertEqual(lib.waiting(path), [], "only the one that holds it")
                self.assertIsNone(lib.machine_lock("its own", path), "a process under it has none to let go of")
                code = "import sys; sys.path.insert(0, sys.argv[1]); import lib; lib.machine_lock('just e2e', sys.argv[2]); print('has it')"
                env = {k: v for k, v in os.environ.items() if k != lib.E2E_LOCK_HELD}
                p = subprocess.Popen([sys.executable, "-c", code, here, path, "some-test"], env=env, stdout=subprocess.PIPE, text=True)
                self.addCleanup(p.wait)
                self.addCleanup(p.kill)
                self.addCleanup(p.stdout.close)
                self.assertIn("排队", p.stdout.readline())
                self.assertEqual(lib.waiting(path), [p.pid])
                self.assertEqual(lib.waiting(path, but="some-test"), [])
                lib.let_go(lock)
                self.assertEqual(p.stdout.read().splitlines()[-1], "has it")
                self.assertNotIn(lib.E2E_LOCK_HELD, os.environ)


if __name__ == "__main__":
    unittest.main()
