#!/usr/bin/env python3
"""The tests of the scripts that test, pack and release, side by side: they start no product and no machine. Those of what runs on a Mac alone
are left out elsewhere.

Usage: python3 -I backend/e2e/script_tests.py [--mac]     (--mac: only those that run on a Mac alone)
"""
# @project-doc docs/operations/20261031-testing.md#e2e

import concurrent.futures
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
# The machine of `test_vm` is Tart's, which only a Mac has; the runtimes of `test_janus_runtimes` are cloned as only a Mac does; of `test_release` one class signs with macOS' own programs.
MAC = ("test_release Certificate", "test_vm", "test_janus_runtimes")
# The longest first.
TESTS = ("test_release", *(("test_vm", "test_janus_runtimes") if sys.platform == "darwin" else ()), "test_windows_app", "test_lib", "test_cargo_test", "test_windows_tests", "test_windows_scenarios", "test_shown", "test_imports", "test_update_signing", "test_ci_passed", "test_acceptance", "test_janus_tests", "test_release_scope", "test_changed", "test_perf",
         "windows_vm/test_winvm")


def run(test):
    name, *only = test.split()
    began = time.monotonic()
    done = subprocess.run([sys.executable, "-I", os.path.join(HERE, name + ".py"), *only], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return test, done.returncode, time.monotonic() - began, done.stdout.decode("utf-8", "replace")


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)
    failed = []
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for name, code, seconds, said in pool.map(run, MAC if "--mac" in sys.argv[1:] else TESTS):
            lines = said.rstrip().splitlines() or ["没有输出"]
            print(f"{'✗' if code else '✓'} {name}：{lines[-1]}（{seconds:.0f} 秒）")
            if code:
                failed.append(name)
                print("\n".join("    " + line for line in lines))
    if failed:
        print(f"没通过：{'、'.join(failed)}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
