#!/usr/bin/env python3
# @project-doc docs/operations/20261031-testing.md#running_tests
"""`just e2e`: the acceptance of a commit on the Mac, its steps side by side. Of the product's scenarios it runs those release_scope.py names, which it
says first, and all of them with `--all`; every other step runs whole. What GitHub's CI checked and is the same on every system is not checked again:
the format, and the tests of the scripts but for those only a Mac runs.

Everything is built first, once: the service and the app with its tests, side by side. The steps get what was built and build nothing
themselves, so none waits on another's lock on a build directory.

The steps share nothing but the machine, so they run side by side, up to `--jobs` of them at
once (lib.jobs), the longest first: the Mac app's end-to-end test, Clippy and the
orchestrator's tests (one cargo step: they share a build directory), the test of published
Artifact pages in Chrome, the data upgrade test, the app's tests, each through its own `just` recipe,
and the tests of the scripts that only a Mac runs.
The product test runs that many scenarios at once too.
The app's tests and the ones with a user interface run in one virtual machine (vm.py), started here beside the builds. Everything runs at a lower priority
(lib.lower_priority). Each step writes its own log in a temporary directory; this prints each step
as it ends, with its time, the end of the log of any that failed, and the product test's summary,
and leaves in `summary.json` there the times, which commit was tested and which steps and scenarios ran, which `just mark-tested` goes by. Other arguments go to the product test;
with an `--only` among them it runs those scenarios alone.

Usage: just e2e [--all] [--jobs N] [product test arguments …]
"""

import argparse
import concurrent.futures
import json
import os
import subprocess
import sys
import threading
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "frontend", "macos", "e2e"), os.path.join(HERE, "..", "..", ".github", "scripts")]

from app import APP_BUILT, build_app, read_report  # noqa: E402
from lib import JOBS, ROOT, SERVER_BUILT, Failure, build_server, clean_commit, jobs, lower_priority, machine_lock, scratch  # noqa: E402
from mark_tested import lacking  # noqa: E402
import release_scope  # noqa: E402
import vm  # noqa: E402


def for_a_release(args, summary):
    """What a run that passed, on a commit, is told at its end."""
    without = lacking("mac", args)
    if without:
        return f"这次没带 {'、'.join(without)}，不能凭它打测过的标记；要用这个提交发版，运行 just e2e --packaged --real"
    return f"要用这个提交发版，等 GitHub 上的 CI 和 Acceptance (Windows) 也通过，就给它打上测过的标记：just mark-tested {summary}"


def main():
    p = argparse.ArgumentParser(add_help=False)
    p.add_argument("--jobs")
    p.add_argument("--all", action="store_true")
    a, args = p.parse_known_args()
    n_jobs = jobs(a.jobs)
    if "--this-mac" in args:
        raise Failure("just e2e 里的应用测试和有页面操作的测试都在虚拟机里跑，不接受 --this-mac；要在本机打开窗口，单独运行 just e2e-product --this-mac 或 just e2e-browser --this-mac")
    scope = None
    if not any(arg.startswith("--only") for arg in args):
        scope = release_scope.plan(clean_commit(), a.all)
        print(release_scope.told(scope, "mac") + ("" if "--real" in args else "\n没带 --real，其中用真实 Agent 和模型的（real*）这次不跑"), flush=True)
        if late := release_scope.overdue("Mac", release_scope.last_whole(), release_scope.MAC_WHOLE):
            print(late, flush=True)
    elif a.all:
        raise Failure("--all 和 --only 只能选一个")
    # Its steps run under this lock: they find it held and do not queue.
    machine_lock(" ".join(["just e2e"] + sys.argv[1:]))
    lower_priority()
    with vm.machine() as machine:
        try:
            verify(args, scope, a.all, n_jobs, machine)
        except BaseException:
            # Ends what the steps still run in it, which they would wait for.
            machine.close()
            raise


def ran(log):
    """The scenarios the product test ran, from the report its log names; none when it made none."""
    report = next((line.removeprefix("报告：") for line in reversed(log) if line.startswith("报告：")), None)
    try:
        return [r.name for r in read_report(report)] if report else []
    except (OSError, ValueError):
        return []


def verify(args, scope, everything, n_jobs, machine):
    logs = scratch("janus-e2e-all-")
    t0, commit = time.time(), clean_commit()
    print("构建服务（cargo build）和应用及其测试（swift build --build-tests）…", flush=True)
    with open(os.path.join(logs, "build.log"), "w") as log:
        # Neither needs the other: they build side by side.
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            builds = [pool.submit(build_server, stdout=log, stderr=subprocess.STDOUT),
                      pool.submit(build_app, tests=True, stdout=log, stderr=subprocess.STDOUT)]
        try:
            server_bin, app_bin = (b.result() for b in builds)
        except subprocess.CalledProcessError as e:
            with open(os.path.join(logs, "build.log")) as f:
                print("\n".join(f.read().splitlines()[-40:]))
            sys.exit(f"没能构建（{' '.join(e.cmd)}），完整输出在 {os.path.join(logs, 'build.log')}")
    build_seconds = time.time() - t0
    print(f"  构建好了（{build_seconds:.0f} 秒）", flush=True)

    # The longest first: with fewer slots than steps the others queue behind it, in this order.
    steps = [
        ("product", "产品端到端测试", " ".join(["just", "e2e-product", *args, *(f"--only {name}" for name in (scope.mac if scope and not scope.whole else ()))])),
        ("backend", "Clippy 和后端测试", "just clippy && just test"),
        ("browser", "Artifact 页面测试", "just e2e-browser"),
        ("upgrade", "数据升级测试", "just e2e-upgrade"),
        ("app-tests", "应用测试", "just test-mac"),
        ("scripts", "只有 Mac 能跑的脚本测试", "python3 -I backend/e2e/script_tests.py --mac"),
    ]
    assert tuple(id_ for id_, _, _ in steps) == release_scope.MAC_STEPS
    print(f"运行 {len(steps)} 步，同时最多 {min(n_jobs, len(steps))} 步（--jobs {n_jobs}），日志在 {logs}", flush=True)
    results, scenarios, lock, t2 = {}, [], threading.Lock(), time.time()
    # Built above: no step builds the service or the app again (a packaged build,
    # --packaged, still makes its own release builds of the service and the app). The product
    # test runs as many scenarios at once as there are slots here.
    env = dict(os.environ, **{SERVER_BUILT: server_bin, APP_BUILT: app_bin, JOBS: str(n_jobs), vm.RUNNING: machine.ip})

    def step(n, name, cmd):
        log = os.path.join(logs, f"{n}.log")
        start = time.time()
        with open(log, "w") as f:
            code = subprocess.run(cmd, shell=True, cwd=ROOT, stdout=f, stderr=subprocess.STDOUT, env=env).returncode
        with lock:
            results[name] = (code, time.time() - start, log)
            print(f"{'✓' if code == 0 else '✗'} {name}（{time.time() - start:.0f} 秒）", flush=True)

    with concurrent.futures.ThreadPoolExecutor(min(n_jobs, len(steps))) as pool:
        for n, (_, name, cmd) in enumerate(steps, 1):
            pool.submit(step, n, name, cmd)

    for _, name, _ in steps:
        code, _, log = results[name]
        with open(log) as f:
            lines = f.read().splitlines()
        if name in ("产品端到端测试", "Artifact 页面测试"):
            if name == "产品端到端测试":
                scenarios = ran(lines)
            # Its own summary: scenarios passed, the failed ones, the report and the rerun command.
            tail = lines[next((i for i in range(len(lines) - 1, -1, -1) if lines[i].startswith(f"{name}：")), max(0, len(lines) - 20)):]
            if code != 0:
                tail = lines[-40:]
            print(f"\n== {name}\n" + "\n".join(tail))
        elif code != 0:
            print(f"\n== {name}没通过，日志最后 40 行（{log}）：\n" + "\n".join(lines[-40:]))
    failed = [name for _, name, _ in steps if results[name][0] != 0]
    total = time.time() - t0
    # Something changed while it ran: no commit is what was tested.
    commit = commit if commit == clean_commit() else None
    summary = os.path.join(logs, "summary.json")
    asked = (["--all"] if everything else []) + args
    with open(summary, "w") as f:
        json.dump({"system": "mac", "commit": commit, "ran": {"steps": [id_ for id_, _, _ in steps], "scenarios": scenarios}, "args": asked, "command": " ".join(["just e2e"] + asked), "seconds": round(total, 1), "passed": not failed,
                   "build": {"seconds": round(build_seconds, 1)},
                   "steps": [{"name": name, "command": cmd, "seconds": round(results[name][1], 1), "passed": results[name][0] == 0}
                             for _, name, cmd in steps]}, f, ensure_ascii=False, indent=1)
    print(f"\n端到端验证：{len(steps) - len(failed)}/{len(steps)} 步通过，用时 {total:.0f} 秒"
          f"（构建 {build_seconds:.0f} 秒，各步 {time.time() - t2:.0f} 秒）"
          + (f"；没通过：{'、'.join(failed)}" if failed else ""))
    if commit and not failed and scope:
        print(for_a_release(args, summary))
        if everything and not lacking("mac", args):
            release_scope.note_whole(commit)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
