#!/usr/bin/env python3
"""The app's tests that need a real window on a screen (`RealWindow`, frontend/macos/Tests/JanusTests/RealWindow.swift),
run in the virtual machine (docs/operations/20261217-macos_tests.md#mac_window_tests).

The test bundle is built here and run there by the test helper `swift test` itself uses, copied from
this Mac's Command Line Tools with the Testing framework the bundle was linked against. A test
skipped there is a failure: nothing in the machine keeps one from running.

Usage: frontend/macos/e2e/window_tests.py
"""

import os
import re
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "..", "backend", "e2e")]

from app import build_app  # noqa: E402
from lib import Failure, lower_priority, machine_lock, say  # noqa: E402
import vm  # noqa: E402

SUITE = r"JanusTests\.RealWindow/"
HELPER = "usr/libexec/swift/pm/swiftpm-testing-helper"
FRAMEWORKS = "Library/Developer/Frameworks"
LIBRARIES = "Library/Developer/usr/lib"


def verdict(code, output):
    """What is wrong with a run of the tests that ended with `code` and printed `output`; None when
    every one of them ran and passed."""
    ran = re.search(r"Test run with (\d+) tests? .*passed", output)
    skipped = re.findall(r"Test (\S+) skipped", output)
    if skipped:
        return f"有测试被跳过，等于没测：{'、'.join(skipped)}"
    if code != 0:
        return f"有测试没通过（{code}）"
    if not ran or int(ran[1]) == 0:
        return "一个测试也没有跑到"
    return None


def main():
    machine_lock("just test-mac-window")
    lower_priority()
    with vm.machine() as machine:
        say("构建应用和它的测试（swift build --build-tests）…")
        bundle = os.path.join(os.path.dirname(build_app(tests=True)), "JanusTests.xctest")
        machine.push("window", {"JanusTests.xctest": bundle, **{f"swift/{name}": os.path.join(vm.CLT, name) for name in (HELPER, FRAMEWORKS, LIBRARIES)}})
        tests, swift = vm.guest_dir("window", "JanusTests.xctest", "Contents", "MacOS", "JanusTests"), vm.guest_dir("window", "swift")
        lines = []

        def line(text):
            lines.append(text)
            say(text)
        # `env` sets these right before the helper: the system drops them from what a shell starts.
        code = machine.run("window", ["/usr/bin/env", f"DYLD_FRAMEWORK_PATH={swift}/{FRAMEWORKS}", f"DYLD_LIBRARY_PATH={swift}/{LIBRARIES}", "NO_COLOR=1",
                                      f"{swift}/{HELPER}", "--test-bundle-path", tests, "--filter", SUITE, tests, "--testing-library", "swift-testing"], line=line)
    wrong = verdict(code, "\n".join(lines))
    say(f"\n真实窗口的应用测试：{wrong or '通过'}")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
