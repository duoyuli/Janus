#!/usr/bin/env python3
"""Tests of the end-to-end tests' shared harness (lib.py): what a run says while it waits for the
machine's lock. Run: `python3 -I backend/e2e/test_lib.py` (run as a script, it writes no bytecode
into the checkout).
"""

import fcntl
import os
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


if __name__ == "__main__":
    unittest.main()
