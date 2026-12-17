#!/usr/bin/env python3
"""`just test`: the orchestrator's tests (docs/operations/20261031-testing.md#test_lock).

A full `cargo test` uses every core for minutes; several worktrees running it at once kept the
machine at a load of 20 to 40 and end-to-end scenarios timed out. So a full run waits for any
other full run on this machine (`lib.TEST_LOCK`, its own lock: see there why not the e2e one). A
run narrowed by a test name (any argument that is not a flag) is a few tests and does not wait.

Usage: just test [cargo test arguments …]
"""

import os
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from lib import ROOT, TEST_LOCK, TEST_LOCK_HELD, machine_lock  # noqa: E402


def narrowed(args):
    """Whether `args` pick some tests by name (or a test target by name) instead of all of them."""
    return any(not a.startswith("-") for a in args)


def main():
    args = sys.argv[1:]
    if not narrowed(args):
        machine_lock(" ".join(["just test"] + args), TEST_LOCK, TEST_LOCK_HELD, "完整的后端测试")
    sys.exit(subprocess.run(["cargo", "test", "--locked", *args], cwd=os.path.join(ROOT, "backend")).returncode)


if __name__ == "__main__":
    main()
