"""The macOS app as the end-to-end tests drive it, and how a scenario run is recorded and reported
(docs/operations/20261206-e2e_tests.md#product_e2e)."""

import ctypes
import itertools
import json
import os
import shutil
import subprocess
import threading
import time
import traceback

from lib import HOMES, ROOT, Checks, Failure, run, say, wait

# Set by `just e2e` (backend/e2e/all.py) to the app it built before its steps, like
# `lib.SERVER_BUILT`.
APP_BUILT = "JANUS_APP_BUILT"


def build_app(tests=False, **kw):
    """Build the app from this checkout (debug) and return its binary; the one `just e2e` already
    built is returned as it is. With `tests` its tests are built along: `swift test` builds with
    testing enabled, which a plain `swift build` does not share, so the one build that serves
    both the app's tests (`swift test --skip-build`) and this test is the one with the tests.
    `kw` goes to the build's subprocess."""
    built = os.environ.get(APP_BUILT)
    if built:
        if not os.path.isfile(built):
            raise Failure(f"{APP_BUILT} 指的应用不存在：{built}")
        return built
    mac = os.path.join(ROOT, "frontend", "macos")
    flags = []
    if tests:
        # What the tests need on a machine without Xcode, as `just test-mac` and CI pass it.
        flags = ["--build-tests"] + subprocess.run([os.path.join(mac, "scripts", "swift-test-flags.sh")], capture_output=True, text=True,
                                                   check=True).stdout.split()
    run(["swift", "build", "-q"] + flags, cwd=mac, **kw)
    bins = subprocess.run(["swift", "build", "--show-bin-path"], cwd=mac, capture_output=True, text=True, check=True).stdout.strip()
    return os.path.join(bins, "Janus")


class App:
    """The macOS app, driven through `JANUS_SNAPSHOT_DIR` (frontend/macos/Sources/JanusDriver/Snapshots.swift).

    Commands go one batch at a time; each batch ends with `state <name>`, and the app writing
    `<name>.json` is the acknowledgement that the whole batch ran."""

    # Several apps run at once in one test: each keeps its local settings in a suite of its own.
    count = itertools.count(1)

    def __init__(self, binary, home, addr, snap_dir, log, env=None, settings=None):
        self.dir, self.n, self.lock = snap_dir, 0, threading.Lock()
        os.makedirs(snap_dir, exist_ok=True)
        self.suite = f"janus-e2e-{os.getpid()}-{next(App.count)}"
        # Local settings the app starts with. Its language is Chinese unless asked otherwise, so what
        # the service tells agents (in the language the app reports) does not depend on the machine.
        # The guide counts as seen, so it does not open over what a scenario drives; None leaves a
        # setting out (the guide scenario's app has not seen it).
        for key, value in dict({"janus.language": "zh-Hans", "janus.guideSeen": "1"}, **(settings or {})).items():
            if value is not None:
                subprocess.run(["defaults", "write", self.suite, key, value], check=True)
        # A server it starts on its own (no `Server` there) is reached with this home's token.
        HOMES.setdefault(addr, home)
        e = dict(os.environ, JANUS_HOME=home, JANUS_ADDR=addr, JANUS_SNAPSHOT_DIR=snap_dir,
                 JANUS_DEFAULTS_SUITE=self.suite, **(env or {}))
        self.proc = subprocess.Popen([binary], env=e, stdout=open(log, "a"), stderr=subprocess.STDOUT)

    def do(self, *lines, timeout=60):
        """Run commands and return the state the app writes after them."""
        with self.lock:
            if self.proc.poll() is not None:
                raise Failure(f"应用已退出（{self.proc.returncode}）")
            self.n += 1
            name = f"state-{self.n}"
            cmd = os.path.join(self.dir, "cmd")
            wait(lambda: not os.path.exists(cmd) or os.path.getsize(cmd) == 0, "应用读走上一批命令", timeout)
            with open(cmd, "w") as f:
                f.write("\n".join(list(lines) + [f"state {name}"]) + "\n")
            out = os.path.join(self.dir, name + ".json")
            wait(lambda: os.path.exists(out) and os.path.getsize(out) > 0, f"应用执行 {' / '.join(lines) or 'state'}", timeout)
            with open(out) as f:
                return json.load(f)

    def until(self, pred, what, *lines, timeout=60, show=None):
        """Repeat the commands until the state satisfies `pred`; the last state is returned. On
        timing out, `show` (of the last state) is written ahead of the state: what `pred` compared,
        which the cut may leave out."""
        end, st = time.time() + timeout, None
        while time.time() < end:
            st = self.do(*lines, timeout=max(5, end - time.time()))
            # A state still loading lacks what `pred` looks up (no such subtask yet): not yet, not
            # a failure. Seen with the full suite running: the run's subtasks were still empty.
            try:
                if pred(st):
                    return st
            except (StopIteration, KeyError, IndexError, TypeError):
                pass
            time.sleep(0.5)
        # Which screen it was on, the project page and the projects the app knows come first: the open
        # run's state is long and would push them past the cut (about-you timed out twice with only
        # the run to look at; a project page reads null when the app does not have the project).
        st = st or {}
        shown = ({"screen": st.get("screen"), "home": st.get("home"), "teams": sorted(st.get("sidebar") or {}), "run": st.get("run")}
                 if st.get("run") else st)
        compared = ""
        if show:
            try:
                compared = f"；比较的是：{show(st)}"
            except (KeyError, IndexError, TypeError) as e:
                compared = f"；比较的值读不出来：{e!r}"
        raise Failure(f"应用状态等待超时：{what}{compared}；最后的状态：{json.dumps(shown, ensure_ascii=False)[:2500]}")

    def ready(self, what="应用连上服务", timeout=90):
        """Until the app is connected to its server (it writes no agents before); its state then."""
        return self.until(lambda s: s.get("agents") is not None, what, timeout=timeout)

    def picture(self, name):
        return os.path.join(self.dir, name + ".png")

    def collect_shots(self, into):
        """Move the pictures this app took into `into`, the report's one folder of pictures to look
        through, and drop the rest of its directory (unless it is that folder)."""
        if self.dir == into or not os.path.isdir(self.dir):
            return
        os.makedirs(into, exist_ok=True)
        for name in os.listdir(self.dir):
            if name.endswith(".png"):
                shutil.move(os.path.join(self.dir, name), os.path.join(into, name))
        shutil.rmtree(self.dir, ignore_errors=True)

    def quit(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        subprocess.run(["defaults", "delete", self.suite], capture_output=True)


def drawn(path):
    """A picture of a real window that is not a single flat colour (what a blank window gives).
    Without the main window open, `shot` takes the small menu bar window: too small to pass."""
    if not os.path.exists(path) or os.path.getsize(path) < 2000:
        return False
    # sips reports the size; a flat picture compresses to almost nothing for its size.
    out = subprocess.run(["sips", "-g", "pixelWidth", "-g", "pixelHeight", path], capture_output=True, text=True).stdout
    try:
        w = int(out.split("pixelWidth:")[1].split()[0])
        h = int(out.split("pixelHeight:")[1].split()[0])
    except (IndexError, ValueError):
        return False
    return w >= 300 and h >= 200 and os.path.getsize(path) > w * h / 400


def screen_locked():
    """The login session's screen is locked, or the display asleep (it sleeps before an idle screen
    locks): windows then get no display cycles."""
    out = subprocess.run(["ioreg", "-n", "Root", "-d1", "-a"], capture_output=True, text=True).stdout
    if "CGSSessionScreenIsLocked" in out:
        return True
    cg = ctypes.cdll.LoadLibrary("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
    cg.CGMainDisplayID.restype = ctypes.c_uint32
    cg.CGDisplayIsAsleep.argtypes = [ctypes.c_uint32]
    cg.CGDisplayIsAsleep.restype = ctypes.c_bool
    return cg.CGDisplayIsAsleep(cg.CGMainDisplayID())


# A scenario that took more than this many times its budget fails: it has become slow, or waits on
# something it should not. Up to there the report and the summary only name it.
OVER_BUDGET = 2


def run_scenario(fn, ctx, name, budget=None):
    """Run one scenario; an exception ends it as failed and is kept for the report. With a
    `budget` (seconds), taking more than `OVER_BUDGET` times as long fails it too."""
    c = Checks(name)
    c.budget = budget
    t0 = c.began
    try:
        fn(ctx, c)
    except Failure as e:
        c.error = str(e)
        say(f"  ✗ [{name}] 中止：{e}")
    except Exception as e:  # noqa: BLE001 - a crash in one scenario must not hide the others
        c.error = f"{type(e).__name__}: {e}\n{traceback.format_exc()}"
        say(f"  ✗ [{name}] 出错：{type(e).__name__}: {e}")
    c.seconds = time.time() - t0
    if budget and c.seconds > OVER_BUDGET * budget:
        c(False, f"用时 {c.seconds:.0f} 秒，超过预算 {budget} 秒的 {OVER_BUDGET} 倍：看报告里每项检查的时刻找出慢在哪一步，或改这个场景的预算")
    return c


def over_budget(results):
    """The scenarios that took longer than their budget, the furthest over first."""
    return sorted((r for r in results if r.budget and r.seconds > r.budget), key=lambda r: r.budget / r.seconds)


def write_report(path, title, results, notes=()):
    """The report for people at `path` (each check after the second it was made at), and the same
    beside it as `.json`, for comparing one run with another."""
    with open(os.path.splitext(path)[0] + ".json", "w") as f:
        json.dump({"title": title, "scenarios": [
            {"name": r.name, "passed": r.passed, "seconds": round(r.seconds, 1), "budget": r.budget, "error": r.error, "skipped": r.skipped,
             "checks": [{"ok": ok, "what": what, "at": round(at, 1)} for (ok, what), at in zip(r.items, r.at)]}
            for r in results]}, f, ensure_ascii=False, indent=1)
    lines = [f"# {title}", ""]
    lines += list(notes) + [""] if notes else []
    passed = sum(1 for r in results if r.passed)
    lines.append(f"场景：{passed}/{len(results)} 通过")
    lines.append("")
    for r in results:
        budget = (f"，预算 {r.budget} 秒" + ("，超出" if r.seconds > r.budget else "")) if r.budget else ""
        lines.append(f"## {'✓' if r.passed else '✗'} {r.name}（{r.seconds:.0f} 秒{budget}）")
        lines.append("")
        for (ok, what), at in zip(r.items, r.at):
            lines.append(f"- {'✓' if ok else '✗'} `{at:.1f}s` {what}")
        lines += [f"- ⚠ 跳过：{what}" for what in r.skipped]
        if r.error:
            lines.append("")
            lines.append("```text")
            lines.append(r.error.rstrip())
            lines.append("```")
        lines.append("")
    with open(path, "w") as f:
        f.write("\n".join(lines))

