#!/usr/bin/env python3
"""Product end-to-end test: the real server and app, with scripted agents standing in for Codex
and Claude Code.

Builds the server and the app from this checkout (or uses dist/Janus.app with `--packaged`),
starts the server on a scratch Janus home at a free port of 127.0.0.1, installs stand-in runtimes that run
backend/testdata/fake_acp.py, and plays every user journey through the HTTP API the app uses and
the board MCP endpoint the agents use. The app runs against the same server; after each journey
its derived state is compared with what the server recorded, and its pages are pictured for review.

The scenarios run in a virtual machine (backend/e2e/vm.py), where this script runs again on what was
built here: no window opens on this Mac. With `--no-app` they stay on it, and with `--this-mac`.

Usage: frontend/macos/e2e/product.py [--packaged] [--real] [--only NAME ...] [--no-app] [--this-mac] [--keep] [--list] [--jobs N]
`--real` adds the scenarios with real agents, models and npm packages (network, tokens; see
scenarios/real*.py) and the models set up for them in ~/.config/janus/e2e (credentials.py).
"""

import argparse
import concurrent.futures
import contextlib
import functools
import itertools
import math
import os
import queue
import shutil
import sys
import tempfile
import threading
import time

# Imports from e2e/ must not leave __pycache__ in the checkout (AGENTS.md rule 9).
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
# The server harness every part's end-to-end tests share (backend/e2e/lib.py).
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "..", "backend", "e2e")]

from app import APP_BUILT, App, app_files, build_app, over_budget, read_report, run_scenario, write_report  # noqa: E402
from lib import (ADDR, DEFAULT_JOBS, ROOT, SERVER_BUILT, Checks, Failure, Registry, Server, build_server, foreign, jobs, lower_priority,  # noqa: E402
                 machine_lock, real_node, run, say, scratch, server_files, stand_in_runtimes)
import scenarios  # noqa: E402
import credentials  # noqa: E402
import janus_runtimes  # noqa: E402
import vm  # noqa: E402
import system  # noqa: E402
from scenarios import SCENARIOS  # noqa: E402


# Set in the virtual machine: the packaged Janus.app that was copied in.
PACKAGED_BUILT = "JANUS_PACKAGED_BUILT"


def build(packaged, no_app=False):
    """(server binary, app binary, node for the runtimes); with `no_app` only the server is built."""
    if packaged:
        app = os.environ.get(PACKAGED_BUILT)
        if not app:
            app = os.path.join(ROOT, "dist", "Janus.app")
            say("打包 dist/Janus.app（just app）…")
            run([os.path.join(ROOT, "frontend", "macos", "scripts", "package.sh"), "--no-dmg"], cwd=ROOT)
        return (os.path.join(app, "Contents", "MacOS", "janus-server"), os.path.join(app, "Contents", "MacOS", "Janus"),
                os.path.join(app, "Contents", "Resources", "node", "bin", "node"))
    if vm.GUEST in os.environ:
        pass  # copied in
    elif os.environ.get(SERVER_BUILT) and os.environ.get(APP_BUILT):
        say("服务和应用已经由 just e2e 构建好了")
    elif no_app:
        say("构建服务（cargo build）…")
    else:
        say("构建服务（cargo build）和应用（swift build）…")
    if no_app:
        return build_server(), None, real_node()
    # Neither needs the other: they build side by side.
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        server, app = pool.submit(build_server), pool.submit(build_app)
        return server.result(), app.result(), real_node()


# The waits the shared server runs on instead of the built-in ones, in milliseconds
# (`Timers` in janus-base): a failed attempt is tried again after a second, not 30; the steward's
# minute is 2 seconds. The built-in waits are held by the backend's tests. A scenario's own server
# keeps the built-in ones unless the scenario shortens them: the real agents' smoke test runs as a
# person's Janus does.
SHORT_WAITS = {"JANUS_RETRY_AFTER_MS": "1000", "JANUS_STEWARD_TICK_MS": "2000"}


class Slots:
    """At most `n` scenarios at once (`--jobs`). Whenever one ends, the waiting one that ranks
    first starts (`rank`): the largest budget first, so the longest scenario never begins last. A
    scenario with a server and app of its own counts as one, like a scenario on the shared server
    with an app from `Apps`."""

    # Before every scenario: starting the shared server and app, and the scenarios marked `first`.
    BEGIN = (0,)

    @staticmethod
    def rank(s):
        # No budget is the real agents' smoke tests: the longest of all.
        return (1, -(s.budget or math.inf))

    def __init__(self, n):
        self.waiting = queue.PriorityQueue()
        # Ties start in the order they were added; a rank never compares two jobs.
        self.order = itertools.count()
        self.threads = [threading.Thread(target=self._work, daemon=True) for _ in range(n)]
        for t in self.threads:
            t.start()

    def add(self, rank, fn):
        """Run `fn` once a slot is free and it ranks first; its result, as a future."""
        f = concurrent.futures.Future()
        self.waiting.put((rank, next(self.order), f, fn))
        return f

    def _work(self):
        while True:
            _, _, f, fn = self.waiting.get()
            if fn is None:
                return
            try:
                f.set_result(fn())
            except BaseException as e:  # noqa: BLE001 - handed to whoever waits on the future
                f.set_exception(e)

    def close(self):
        """End the slots once every job added has run."""
        for _ in self.threads:
            self.waiting.put(((2,), next(self.order), None, None))
        for t in self.threads:
            t.join()


class Apps:
    """The apps the scenarios drive: the first one for the scenarios that run alone, and one per
    worker for those side by side. An app goes from one scenario to the next, so each is handed
    over reset (`reset`): no scenario sees a page, panel or sheet another one left open. Their
    pictures end up in one folder, `report/app`."""

    # What a scenario can leave open or changed, put back: sheets and the settings panel (closed
    # once no sheet is left), the time zone search, the steward's schedule panel,
    # the window pictures are taken of, the conversation's display level, the send key and the
    # update channel; then the inbox.
    RESET = ("close-sheet", "time-zone-search", "steward-schedule", "window",
             "density summary", "send-key return", "update-channel stable", "open inbox")

    @staticmethod
    def reset(app):
        """Put `app` back as a scenario expects to find it, checked from its state."""
        st = app.do(*Apps.RESET)
        left = {k: st.get(k) for k in ("sheets", "settings", "screen", "timeZoneMatches", "stewardScheduleOpen",
                                       "sendKey", "updateChannel")}
        if left != {"sheets": 0, "settings": False, "screen": "inbox", "timeZoneMatches": None, "stewardScheduleOpen": False,
                    "sendKey": "return", "updateChannel": "stable"}:
            raise Failure(f"应用没能回到干净的状态：{left}")

    def __init__(self, binary, home, report, workers):
        self.binary, self.home, self.report, self.workers = binary, home, report, workers
        self.idle = queue.Queue()
        self.all = []
        self.starting = None
        # Each app's number names its folder and log: taken once, so no two apps share a folder.
        self.numbers = itertools.count(1)

    def _new(self):
        n = next(self.numbers)
        app = App(self.binary, self.home, ADDR, os.path.join(self.report, "app" if n == 1 else f"app-{n}"),
                  os.path.join(self.report, "app.log" if n == 1 else f"app-{n}.log"))
        self.all.append(app)
        app.ready()
        return app

    def first(self):
        if not self.workers:
            return None
        app = self._new()
        self.idle.put(app)
        return app

    def start_rest(self):
        """Start the other apps in the background; each joins the idle ones once it is ready."""
        if self.workers > 1:
            pool = concurrent.futures.ThreadPoolExecutor(self.workers - 1)
            self.starting = [pool.submit(self._join) for _ in range(self.workers - 1)]
            pool.shutdown(wait=False)

    def _join(self):
        """Start an app and hand it to the idle ones: put there once, by the one thread that
        started it. (The scenarios' threads each handing over every started app put one app in
        the queue several times, and two scenarios drove it at once.)"""
        try:
            self.idle.put(self._new())
        except Failure as e:
            say(f"  ✗ 多开的应用没能启动：{e}")

    def run(self, s, ctx):
        if not self.workers:
            return run_scenario(s.fn, ctx.with_app(None), s.name, s.budget)
        app = self.idle.get()

        def fresh(ctx, c):
            Apps.reset(app)
            s.fn(ctx, c)

        try:
            return run_scenario(fresh, ctx.with_app(app), s.name, s.budget)
        finally:
            if app.proc.poll() is not None:
                # A scenario that crashed its app leaves the next one a fresh app, not a dead one.
                say(f"  ⚠ [{s.name}] 用过的应用已退出，换一个新的")
                try:
                    app = self._new()
                except Failure as e:
                    say(f"  ✗ 新的应用没能启动：{e}")
            self.idle.put(app)

    def quit(self):
        # An app still starting is quit with the rest once it is up, not left running.
        for f in self.starting or []:
            f.cancel()
        concurrent.futures.wait(self.starting or [])
        for app in self.all:
            app.quit()
        # One folder of pictures to look through: report/app.
        for app in self.all:
            app.collect_shots(os.path.join(self.report, "app"))


def runs_here(s, no_app):
    """Whether scenario `s` has anything to check on this system, and without the app if there is `no_app`."""
    return not (s.app and no_app or s.mac and system.WINDOWS)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--packaged", action="store_true", help="test dist/Janus.app (built by just app) instead of the source build")
    p.add_argument("--real", action="store_true", help="also run the scenarios with real agents and models (network, tokens)")
    p.add_argument("--only", action="append", help="run only these scenarios (repeatable)")
    p.add_argument("--no-app", action="store_true", help="skip the app: API and agents only")
    p.add_argument("--this-mac", action="store_true", help="run on this Mac instead of in the virtual machine: the app's windows open on your desktop, which must not be locked")
    p.add_argument("--keep", action="store_true", help="keep the scratch homes and teams")
    p.add_argument("--list", action="store_true", help="list the scenarios")
    p.add_argument("--jobs", help=f"scenarios at once (default: JANUS_E2E_JOBS, the checkout's .env, else {DEFAULT_JOBS})")
    a = p.parse_args()
    if a.list:
        for s in SCENARIOS:
            budget = f"{s.budget} 秒" if s.budget else "不限"
            say(f"{s.name:<24} {budget:>6}  {'[自带服务] ' if s.own else ''}{'[--real] ' if s.real else ''}{s.doc}")
        return
    names = set(a.only or [])
    # A scenario that reads what another one made brings that one along.
    names |= {s.needs for s in SCENARIOS if s.name in names and s.needs}
    unknown = set(a.only or []) - {s.name for s in SCENARIOS}
    if unknown:
        sys.exit(f"没有这些场景：{', '.join(sorted(unknown))}（--list 列出全部）")
    chosen = [s for s in SCENARIOS if (not s.real or a.real) and (not a.only or s.name in names) and runs_here(s, a.no_app)]
    if not chosen:
        sys.exit("没有要跑的场景：选中的在这台机器上或没有应用时没有可查的")

    n_jobs = jobs(a.jobs)
    machine_lock(" ".join(["just e2e-product"] + sys.argv[1:]))
    lower_priority()
    in_guest = vm.GUEST in os.environ
    # The virtual machine, unless told otherwise.
    there = [] if in_guest or a.this_mac or a.no_app else chosen
    here = [] if there else chosen
    given, refused = credentials.pack(there)
    there = [s for s in there if s.name not in refused]
    t0 = time.time()
    # The machine starts while the build runs.
    with vm.machine() if there else contextlib.nullcontext() as machine:
        # Not when each of them was refused.
        built = build(a.packaged, a.no_app) if here or there else None
        tmp = scratch("janus-e2e-")
        if not in_guest:
            say(f"临时目录：{tmp}")
        with concurrent.futures.ThreadPoolExecutor(1) as pool:
            try:
                apart = pool.submit(run_there, machine, there, a, n_jobs, built, tmp, given) if there else None
                results = run_here(here, a, n_jobs, built, tmp) if here else []
                results = (apart.result() if apart else []) + results + [_failed(name, why) for name, why in refused.items()]
            except BaseException:
                # Ends what still runs in it, which the pool would wait for.
                if machine:
                    machine.close()
                raise
    if in_guest:
        # The report's `.json` is read, merged and summed up on the Mac that started the machine.
        write_report(os.path.join(tmp, "report", "report.md"), "", results)
        sys.exit(any(not r.passed for r in results))
    summary(results, a, n_jobs, tmp, time.time() - t0, bool(there))


def real_runtimes(chosen):
    """The real agents these scenarios run (janus_runtimes.py)."""
    return {kind for s in chosen for kind in s.runtimes}


def run_there(machine, chosen, a, n_jobs, built, tmp, given):
    """Run the scenarios in the virtual machine, which runs this script on what was built here; what
    it wrote ends up in `tmp`, as if it had run here. `given`: the credentials they take along.
    Their results."""
    server_bin, app_bin, _ = built
    if a.packaged:
        entries, env = {"app/Janus.app": os.path.dirname(os.path.dirname(os.path.dirname(app_bin)))}, {PACKAGED_BUILT: vm.guest_dir("product", "app", "Janus.app")}
    else:
        entries = {**server_files(server_bin), **app_files(app_bin)}
        env = {SERVER_BUILT: vm.guest_dir("product", "bin", "janus"), APP_BUILT: vm.guest_dir("product", "app", "Janus")}
    report = os.path.join(tmp, "report", "report.md")
    env[janus_runtimes.BROUGHT] = vm.guest_dir("product", "runtimes")
    try:
        with tempfile.TemporaryDirectory(prefix="janus-e2e-runtimes-") as copy:
            machine.push("product", {**entries, "runtimes": janus_runtimes.take(real_runtimes(chosen), os.path.join(copy, "runtimes"))})
        flags = [f for f, on in (("--packaged", a.packaged), ("--keep", a.keep), ("--real", a.real)) if on]
        machine.run_test("product", [f"{vm.CLT}/usr/bin/python3", "-I", "frontend/macos/e2e/product.py", "--jobs", str(n_jobs), *flags]
                         + [x for s in chosen for x in ("--only", s.name)], env, tmp, given)
        results = read_report(report)
        missing = {s.name for s in chosen} - {r.name for r in results}
        if missing:
            results.append(_setup_failure(f"虚拟机里没有跑到这些场景：{'、'.join(sorted(missing))}"))
    except (Failure, OSError) as e:
        results = [_setup_failure(f"虚拟机里的测试没有跑完：{e}")]
    # Also of a run that was cut off: what it had printed by then is out.
    if given and given.leaked:
        results.append(_failed("凭据不外露", f"虚拟机传回来的这些地方有凭据的值，已经抹掉：{'、'.join(given.leaked)}"))
    return results


def run_here(chosen, a, n_jobs, built, tmp):
    """Run the scenarios on this machine (a Mac, or the virtual machine itself); their results."""
    server_bin, app_bin, node = built
    report_dir = os.path.join(tmp, "report")
    os.makedirs(report_dir, exist_ok=True)
    home = os.path.join(tmp, "home")
    os.makedirs(home)
    stand_in_runtimes(home, sys.executable)
    # The server's runtime update checks ask a stand-in registry, never npm (the --real scenarios
    # run servers of their own, `Ctx.npm_env`).
    registry = Registry()
    # Scenarios run side by side and leave runs working; enough slots that none of them waits in the
    # dispatch queue by accident (the queue scenario restarts the server with one slot).
    # The person's own home folder as the server sees it (本机环境): a stand-in, never the real one.
    host_home = os.path.join(tmp, "host-home")
    os.makedirs(host_home)
    env = {"JANUS_NODE": node, "npm_config_registry": registry.url, "JANUS_MAX_RUNNING_RUNS": "32"}
    server = Server(server_bin, home, os.path.join(report_dir, "janus.log"), env=dict(env, **SHORT_WAITS), host_home=host_home)
    ctx = scenarios.Ctx(tmp=tmp, home=home, host_home=host_home, addr=ADDR, server=server, report=report_dir, python=sys.executable, registry=registry,
                        node=node, server_bin=server_bin, app_bin=app_bin, packaged=a.packaged, no_app=a.no_app, server_env=env, short_waits=SHORT_WAITS,
                        runtimes=os.environ.get(janus_runtimes.BROUGHT) or janus_runtimes.take(real_runtimes(chosen), os.path.join(tmp, "runtimes")))
    results = []
    first = [s for s in chosen if s.first]
    parallel = [s for s in chosen if not s.first and not s.own]
    own = [s for s in chosen if s.own]
    # The scenarios that bring their own need neither the shared server nor an app beside it.
    shared = bool(first or parallel)
    apps = Apps(app_bin, home, report_dir, workers=0 if a.no_app or not shared else min(n_jobs, max(1, len(parallel))))
    slots = Slots(n_jobs)

    def begin():
        meta = server.start()
        say(f"服务 {meta.get('version')}（数据版本 {meta.get('dataVersion')}）在 {ADDR}；同时最多跑 {n_jobs} 个场景（--jobs）")
        ctx.app = apps.first()
        # The other apps start while the first scenarios run; each scenario side by side borrows one.
        apps.start_rest()
        done = []
        for s in first:
            say(f"\n== {s.name}：{s.doc}")
            done.append(run_scenario(s.fn, ctx, s.name, s.budget))
        return done

    began = slots.add(Slots.BEGIN, begin) if shared else None
    # The scenarios with a server and app of their own wait for a slot beside the others, the real
    # agents' smoke test (the longest of them) first.
    beside = [slots.add(Slots.rank(s), functools.partial(run_scenario, s.fn, ctx.with_app(None), s.name, s.budget)) for s in own]
    for s in own:
        say(f"\n== {s.name}（自带服务）：{s.doc}")
    try:
        if shared:
            results += began.result()
        if parallel:
            say(f"\n== 在共用的服务上运行 {len(parallel)} 个场景，各用自己的应用（{apps.workers or 0} 个）")
            each = [slots.add(Slots.rank(s), functools.partial(apps.run, s, ctx)) for s in parallel]
            results += [f.result() for f in each]
    except Failure as e:
        say(f"\n✗ 无法开始：{e}")
        results.append(_setup_failure(str(e)))
    finally:
        apps.quit()
        server.stop()
        results += [f.result() for f in beside]
        slots.close()
    if shared:
        # Every scenario wrote into this one home; nothing landed outside the layout.
        results.append(_home_layout(home))
    for r in results:
        if not r.items and not r.error:
            r.error = "一项也没有检查：不能算通过"
    if not a.keep:
        for name in os.listdir(tmp):
            if name != "report":
                shutil.rmtree(os.path.join(tmp, name), ignore_errors=True)
    return results


def summary(results, a, n_jobs, tmp, elapsed, in_vm):
    """Write the report, print what failed and where to look; ends the process with the outcome."""
    report_dir = os.path.join(tmp, "report")
    report = os.path.join(report_dir, "report.md")
    shots = os.path.join(report_dir, "app")
    os.makedirs(report_dir, exist_ok=True)
    write_report(report, "Janus 产品端到端测试", results, [
        f"- 构建：{'dist/Janus.app' if a.packaged else '源码'}；{'在虚拟机里运行；' if in_vm else ''}用时 {elapsed:.0f} 秒",
        f"- 服务日志：{os.path.join(report_dir, 'janus.log')}",
        f"- 应用截图：{shots if not a.no_app else '（--no-app，未运行应用）'}",
    ])
    failed = [r for r in results if not r.passed]
    say(f"\n产品端到端测试：{len(results) - len(failed)}/{len(results)} 个场景通过，用时 {elapsed:.0f} 秒")
    for r in failed:
        say(f"  ✗ {r.name}：" + (r.error.splitlines()[0] if r.error else "; ".join(w for ok, w in r.items if not ok)))
    for r in over_budget(results):
        say(f"  ⚠ {r.name} 用了 {r.seconds:.0f} 秒，预算 {r.budget} 秒")
    again = [r.name for r in failed if r.name in {s.name for s in SCENARIOS}]
    if again:
        flags = "".join(f" {f}" for f, on in (("--packaged", a.packaged), ("--real", a.real), ("--no-app", a.no_app), ("--this-mac", a.this_mac), (f"--jobs {n_jobs}", n_jobs != DEFAULT_JOBS)) if on)
        say("只重跑失败的场景：just e2e-product" + flags + "".join(f" --only {n}" for n in again))
    say(f"报告：{report}")
    if not a.no_app:
        say(f"截图：{shots}（看一遍新功能涉及的页面）")
    sys.exit(1 if failed else 0)


def _home_layout(home):
    c = Checks("Janus home")
    c(not foreign(home), f"所有场景跑完后，Janus home 顶层只有布局声明过的名字：{sorted(os.listdir(home))}")
    return c


def _setup_failure(error):
    return _failed("启动", error)


def _failed(name, error):
    c = Checks(name)
    c.error = error
    return c


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
