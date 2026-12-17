#!/usr/bin/env python3
"""`just e2e`: every check a requirement needs before it is done, side by side
(docs/operations/20261031-testing.md#e2e).

Everything is built first, once: the web client (every cargo build embeds frontend/web/dist, which
must not change under one; left alone when nothing it is built from changed), then the service
and the app with its tests, side by side. The steps get what was built and build nothing
themselves, so none waits on another's lock on a build directory.

Five steps share nothing but the machine, so they run side by side, up to `--jobs` of them at
once (lib.jobs), the longest first: the Mac app's end-to-end test, the static checks and the
orchestrator's tests (one cargo step: they share a build directory), the web client's checks and
end-to-end test, the data upgrade test and the app's tests, each through its own `just` recipe;
the product test runs that many scenarios at once too. Everything runs at a lower priority
(lib.lower_priority). Each step writes its own log in a temporary directory; this prints each step
as it ends, with its time, the end of the log of any that failed, and the product test's summary,
and leaves the times in `summary.json` there. Arguments other than `--jobs` go to the product test.

Usage: just e2e [--jobs N] [product test arguments …]
"""

import argparse
import concurrent.futures
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "frontend", "macos", "e2e")]

from app import APP_BUILT, build_app  # noqa: E402
from lib import JOBS, ROOT, SERVER_BUILT, build_server, jobs, lower_priority, machine_lock, scratch  # noqa: E402

WEB = os.path.join(ROOT, "frontend", "web")
# What the web client's build reads besides its own folder: the Mac app's English strings
# (frontend/web/strings-plugin.ts).
WEB_STRINGS = os.path.join(ROOT, "frontend", "macos", "Sources", "Janus", "en.lproj", "Localizable.strings")
# Folders of frontend/web the build does not read: what it installs and writes, and its tests.
NOT_BUILT_FROM = {"node_modules", "dist", "e2e", "tests"}


def web_state():
    """What the web client is built from and what was built, as two digests: `dist` is as fresh
    as the sources while both are what they were after the last build."""
    sources = hashlib.sha256()
    paths = [WEB_STRINGS]
    for top, dirs, files in os.walk(WEB):
        if top == WEB:
            dirs[:] = [d for d in dirs if d not in NOT_BUILT_FROM]
        paths += [os.path.join(top, f) for f in files if f != ".DS_Store"]
    for path in sorted(paths):
        with open(path, "rb") as f:
            sources.update(os.path.relpath(path, ROOT).encode() + b"\0" + f.read() + b"\0")
    built = hashlib.sha256()
    dist = os.path.join(WEB, "dist")
    for top, _, files in sorted(os.walk(dist)):
        for f in sorted(files):
            st = os.stat(os.path.join(top, f))
            built.update(f"{os.path.relpath(os.path.join(top, f), dist)} {st.st_size} {st.st_mtime_ns}\n".encode())
    return {"sources": sources.hexdigest(), "built": built.hexdigest()}


def build_web():
    """Build the web client unless `dist` is what the last build here left and its sources are
    unchanged; whether it was built. Building rewrites every file of `dist`, and cargo then
    compiles the service again for each of its three builds (the service, the tests, Clippy).
    The state after a build is kept beside the old releases' builds, outside the checkout."""
    stamp = os.path.join(tempfile.gettempdir(), "janus-e2e-builds", "web-" + hashlib.sha256(ROOT.encode()).hexdigest()[:12] + ".json")
    try:
        with open(stamp) as f:
            last = json.load(f)
    except (OSError, ValueError):
        last = None
    if last == web_state() and os.path.isfile(os.path.join(WEB, "dist", "index.html")):
        return False
    if subprocess.run("just web", shell=True, cwd=ROOT, stdout=subprocess.DEVNULL).returncode != 0:
        sys.exit("Web 版没能构建：运行 just web 查看原因")
    os.makedirs(os.path.dirname(stamp), exist_ok=True)
    with open(stamp + ".new", "w") as f:
        json.dump(web_state(), f)
    os.replace(stamp + ".new", stamp)
    return True


def main():
    p = argparse.ArgumentParser(add_help=False)
    p.add_argument("--jobs")
    a, args = p.parse_known_args()
    n_jobs = jobs(a.jobs)
    # Its steps run under this lock: they find it held and do not queue.
    machine_lock(" ".join(["just e2e"] + sys.argv[1:]))
    lower_priority()
    logs = scratch("janus-e2e-all-")
    t0 = time.time()
    print("构建 Web 版（just web）…", flush=True)
    web_built = build_web()
    web_seconds = time.time() - t0
    print(f"  {'构建好了' if web_built else '没有变化，沿用上次的构建'}（{web_seconds:.0f} 秒）", flush=True)

    print("构建服务（cargo build）和应用及其测试（swift build --build-tests）…", flush=True)
    t1 = time.time()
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
    build_seconds = time.time() - t1
    print(f"  构建好了（{build_seconds:.0f} 秒）", flush=True)

    # The longest first: with fewer slots than steps the others queue behind it, in this order.
    steps = [
        ("产品端到端测试", " ".join(["just", "e2e-product"] + args)),
        ("格式、静态检查和后端测试", "just lint && just test"),
        ("Web 端到端测试", "just test-web && just e2e-web --built"),
        ("数据升级测试", "just e2e-upgrade"),
        ("应用测试", "just test-mac --skip-build"),
    ]
    print(f"运行 {len(steps)} 步，同时最多 {min(n_jobs, len(steps))} 步（--jobs {n_jobs}），日志在 {logs}", flush=True)
    results, lock, t2 = {}, threading.Lock(), time.time()
    # Built above: no step builds the web client, the service or the app again (a packaged build,
    # --packaged, still makes its own release builds of the service and the app). The product
    # test runs as many scenarios at once as there are slots here.
    env = dict(os.environ, JANUS_WEB_BUILT="1", **{SERVER_BUILT: server_bin, APP_BUILT: app_bin, JOBS: str(n_jobs)})

    def step(n, name, cmd):
        log = os.path.join(logs, f"{n}.log")
        start = time.time()
        with open(log, "w") as f:
            code = subprocess.run(cmd, shell=True, cwd=ROOT, stdout=f, stderr=subprocess.STDOUT, env=env).returncode
        with lock:
            results[name] = (code, time.time() - start, log)
            print(f"{'✓' if code == 0 else '✗'} {name}（{time.time() - start:.0f} 秒）", flush=True)

    with concurrent.futures.ThreadPoolExecutor(min(n_jobs, len(steps))) as pool:
        for n, (name, cmd) in enumerate(steps, 1):
            pool.submit(step, n, name, cmd)

    for name, _ in steps:
        code, _, log = results[name]
        with open(log) as f:
            lines = f.read().splitlines()
        if name in ("产品端到端测试", "Web 端到端测试"):
            # Its own summary: scenarios passed, the failed ones, the report and the rerun command.
            tail = lines[next((i for i in range(len(lines) - 1, -1, -1) if lines[i].startswith(f"{name}：")), max(0, len(lines) - 20)):]
            if code != 0:
                tail = lines[-40:]
            print(f"\n== {name}\n" + "\n".join(tail))
        elif code != 0:
            print(f"\n== {name}没通过，日志最后 40 行（{log}）：\n" + "\n".join(lines[-40:]))
    failed = [name for name, _ in steps if results[name][0] != 0]
    total = time.time() - t0
    with open(os.path.join(logs, "summary.json"), "w") as f:
        json.dump({"seconds": round(total, 1), "passed": not failed,
                   "web": {"seconds": round(web_seconds, 1), "built": web_built}, "build": {"seconds": round(build_seconds, 1)},
                   "steps": [{"name": name, "command": cmd, "seconds": round(results[name][1], 1), "passed": results[name][0] == 0}
                             for name, cmd in steps]}, f, ensure_ascii=False, indent=1)
    print(f"\n端到端验证：{len(steps) - len(failed)}/{len(steps)} 步通过，用时 {total:.0f} 秒"
          f"（Web 版 {web_seconds:.0f} 秒，构建 {build_seconds:.0f} 秒，各步 {time.time() - t2:.0f} 秒）"
          + (f"；没通过：{'、'.join(failed)}" if failed else ""))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
