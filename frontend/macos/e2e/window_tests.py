#!/usr/bin/env python3
"""Build once on the host and run the Swift test bundles in the VM's graphical session."""

import argparse
import os
import re
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "..", "backend", "e2e")]

from app import build_app  # noqa: E402
from lib import Failure, lower_priority, machine_lock, say  # noqa: E402
import vm  # noqa: E402

TESTS = os.path.join(HERE, "..", "Tests")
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


def run_bundle(machine, name, filters):
    """Return False only when this bundle has no tests matching the requested filter."""
    tests = vm.guest_dir("window", f"{name}.xctest", "Contents", "MacOS", name)
    swift = vm.guest_dir("window", "swift")
    lines = []

    def line(text):
        lines.append(text)
        say(text)

    # Set DYLD paths after the shell starts, otherwise macOS drops them.
    code = machine.run("window", [
        "/usr/bin/env", f"DYLD_FRAMEWORK_PATH={swift}/{FRAMEWORKS}", f"DYLD_LIBRARY_PATH={swift}/{LIBRARIES}",
        f"PACKAGE_RESOURCE_BUNDLE_PATH={vm.guest_dir('window')}", "NO_COLOR=1",
        f"{swift}/{HELPER}", "--test-bundle-path", tests, *filters, tests, "--testing-library", "swift-testing",
    ], line=line)
    # Swift Testing exits with EX_UNAVAILABLE and no output for an empty selection.
    if filters and code == 69 and not lines:
        return False
    wrong = verdict(code, "\n".join(lines))
    if wrong:
        raise Failure(f"{name}：{wrong}")
    return True


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--filter", action="append", default=[])
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()
    machine_lock("just test-mac")
    lower_priority()
    with vm.machine() as machine:
        say("在虚拟机里运行 Swift 测试…")
        built = os.path.dirname(build_app(tests=True, skip_build=args.skip_build))
        # Use the checkout, not stale bundles from earlier builds.
        bundles = sorted(entry.name for entry in os.scandir(TESTS) if entry.is_dir() and not entry.name.startswith("."))
        files = {name: os.path.join(built, name) for name in os.listdir(built) if name.endswith(".bundle")}
        files.update({f"{name}.xctest": os.path.join(built, f"{name}.xctest") for name in bundles})
        files.update({f"swift/{name}": os.path.join(vm.CLT, name) for name in (HELPER, FRAMEWORKS, LIBRARIES)})
        machine.push("window", files)
        filters = [arg for pattern in args.filter for arg in ("--filter", pattern)]
        results = [run_bundle(machine, name, filters) for name in bundles]
        if not any(results):
            raise Failure("一个测试也没有跑到")


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
