"""The app as the end-to-end tests drive it, and how a scenario run is recorded and reported. The app is the
macOS one, or on Windows the one of `frontend/windows`: both read the same commands and write the same state.
What differs between the systems is in `host_mac.py` and `host_windows.py`."""

import itertools
import json
import os
import shutil
import struct
import subprocess
import sys
import threading
import time
import traceback

from lib import HOMES, Checks, Failure, say, wait

if sys.platform == "win32":
    import host_windows as host
else:
    import host_mac as host

# Set by `just e2e` (backend/e2e/all.py) to the app it built before its steps, like
# `lib.SERVER_BUILT`.
APP_BUILT = "JANUS_APP_BUILT"


def build_app(tests=False, skip_build=False, **kw):
    """Build the app from this checkout (debug) and return its binary; the one `just e2e` already
    built is returned as it is. Build with testing enabled once for the app and its test bundles.
    `kw` goes to the build's subprocess."""
    built = os.environ.get(APP_BUILT)
    if built:
        if not os.path.isfile(built):
            raise Failure(f"{APP_BUILT} 指的应用不存在：{built}")
        return built
    return host.build(tests, skip_build, **kw)


def app_files(binary):
    """What the built app needs in the virtual machine (vm.Machine.push): its resources are beside it."""
    return host.files(binary)


class App:
    """The app, driven through `JANUS_SNAPSHOT_DIR` (frontend/macos/Sources/JanusDriver/Snapshots.swift,
    frontend/windows/src/Janus.Driver/Snapshots.cs).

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
        self.home = home
        starts = {"janus.language": "zh-Hans", "janus.guideSeen": "1", **(settings or {})}
        host.write_settings(home, self.suite, {key: value for key, value in starts.items() if value is not None})
        # A server it starts on its own (no `Server` there) is reached with this home's token.
        HOMES.setdefault(addr, home)
        e = {**os.environ, "JANUS_HOME": home, "JANUS_ADDR": addr, "JANUS_OTHER_DEVICES_HOST": "::1", "JANUS_SNAPSHOT_DIR": snap_dir,
             "JANUS_DEFAULTS_SUITE": self.suite, **(env or {})}
        self.proc = subprocess.Popen([binary], env=e, stdout=open(log, "a"), stderr=subprocess.STDOUT)

    def hand(self, *lines):
        """Give the app a batch of commands, whole: it looks for one all the time. Windows does not let the file be replaced
        at the moment the app has it open: `wait` tries again."""
        cmd = os.path.join(self.dir, "cmd")
        with open(cmd + ".new", "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
        wait(lambda: os.replace(cmd + ".new", cmd) or True, "把命令交给应用", 10)

    def do(self, *lines, timeout=60):
        """Run commands and return the state the app writes after them."""
        with self.lock:
            if self.proc.poll() is not None:
                raise Failure(f"应用已退出（{self.proc.returncode}）")
            self.n += 1
            name = f"state-{self.n}"
            cmd = os.path.join(self.dir, "cmd")
            wait(lambda: not os.path.exists(cmd) or os.path.getsize(cmd) == 0, "应用读走上一批命令", timeout)
            self.hand(*lines, f"state {name}")
            out = os.path.join(self.dir, name + ".json")

            def told():
                ended = self.proc.poll()  # Before the file is looked for: it may write its state and end in between.
                # Windows does not let it be read at the moment it is given its name either: `wait` tries again.
                if os.path.exists(out) and os.path.getsize(out) > 0:
                    with open(out, encoding="utf-8") as f:
                        return json.load(f)
                if ended is not None:
                    raise Failure(f"应用执行 {' / '.join(lines) or 'state'} 时退出了（{ended}）")
            st = wait(told, f"应用执行 {' / '.join(lines) or 'state'}", timeout)
            # What follows would be about an app that was not told what it should have been.
            if st.get("missed"):
                raise Failure(f"没打进去，按键或点击没有到应用：{'；'.join(st['missed'])}")
            return st

    def until(self, pred, what, *lines, timeout=60, show=None):
        """Repeat the commands until the state satisfies `pred`; the last state is returned. On
        timing out, `show` (of the last state) is written ahead of the state: what `pred` compared,
        which the cut may leave out."""
        end, st = time.time() + timeout, None
        while time.time() < end:
            st = self.do(*lines, timeout=max(5, end - time.time()))
            # A state still loading lacks what `pred` looks up (no such subtask yet): not yet, not
            # a failure. Seen with the full suite running: the run's subtasks were still empty.
            # What is not read yet can be null as well: the heading of a run's changes on Windows.
            try:
                if pred(st):
                    return st
            except (StopIteration, KeyError, IndexError, TypeError, AttributeError):
                pass
            time.sleep(0.5)
        # Which screen and sheet it was on and the projects the app knows come first: the open run's
        # state is long and would push them past the cut (about-you timed out twice with only the
        # run to look at).
        st = st or {}
        shown = ({"screen": st.get("screen"), "sheet": st.get("sheet"), "projects": [p["id"] for p in st.get("projects") or []], "unknown": st.get("unknown"), "run": st.get("run")}
                 if st.get("run") else {"unknown": st.get("unknown"), **st})
        compared = ""
        if show:
            try:
                compared = f"；比较的是：{show(st)}"
            except (KeyError, IndexError, TypeError) as e:
                compared = f"；比较的值读不出来：{e!r}"
        raise Failure(f"应用状态等待超时：{what}{compared}；最后的状态：{json.dumps(shown, ensure_ascii=False)[:2500]}")

    def ready(self, what="应用连上服务", timeout=90):
        """Until the app is connected to its server (it writes no agents before); its state then.
        Janus.app opened for the first time on a Mac that granted it nothing (the virtual machine)
        first shows the review of the macOS permissions, over every other sheet: it is closed, as
        the person would."""
        st = self.until(lambda s: s.get("agents") is not None, what, timeout=timeout)
        if st["permissionsReview"]:
            self.do("close-sheet")
            st = self.until(lambda s: not s["permissionsReview"], "应用：第一次打开时的 macOS 权限引导关上了")
        return st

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
            host.end(self.proc)
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        host.drop_settings(self.home, self.suite)


def drawn(path):
    """A picture of a real window that is not a single flat colour (what a blank window gives).
    Without the main window open, `shot` takes the small menu bar window: too small to pass. The
    virtual machine draws at one or two pixels a point, so a small popover may be 420 by 143."""
    if not os.path.exists(path) or os.path.getsize(path) < 2000:
        return False
    # A PNG says its size at its start; a flat picture compresses to almost nothing for its size.
    with open(path, "rb") as f:
        head = f.read(24)
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        return False
    w, h = struct.unpack(">II", head[16:24])
    return min(w, h) >= 120 and w * h >= 50_000 and os.path.getsize(path) > w * h / 400


def inked(path, color, near=32):
    """How many pixels of a picture are of `color` ("#rrggbb"), each part of it within `near`."""
    flat = path + ".bmp"
    subprocess.run(["sips", "-s", "format", "bmp", path, "--out", flat], check=True, capture_output=True)
    with open(flat, "rb") as f:
        data = f.read()
    os.remove(flat)
    start, width, bits = struct.unpack_from("<I", data, 10)[0], *struct.unpack_from("<i6xH", data, 18)
    step, n = bits // 8, 0
    line = (width * step + 3) // 4 * 4
    b, g, r = (int(color[i:i + 2], 16) for i in (5, 3, 1))
    for at in range(start, len(data) - line + 1, line):
        row = data[at:at + width * step]
        n += sum(abs(x - b) <= near and abs(y - g) <= near and abs(z - r) <= near for x, y, z in zip(row[0::step], row[1::step], row[2::step]))
    return n


def speak_while_it_works(ctx, c, app, fake, talk, times=3):
    """Messages sent from the composer of chat `talk`, open in `app`, while its agent (`fake`) runs one command after
    another: the log has moved on between what the app read and what it sends, every time. None is refused, and each
    is there once, on the page and for the agent."""
    events = lambda *kinds: [e for e in ctx.api("GET", ctx.at(talk))["events"] if e["type"] in kinds]  # noqa: E731
    kept = lambda said: sum(e["data"]["text"] == said for e in events("user.message"))  # noqa: E731
    ctx.run(talk).act("message", member="lead", text="[calls] 一条接一条地跑命令")
    going = lambda: len(events("tool.call"))  # noqa: E731
    wait(lambda: going() > 20, "Agent 一条接一条地跑命令", 30)
    draft = lambda st: st["run"].get("drafts", st["run"]["conversations"]["member:lead"]).get("member:lead" if "drafts" in st["run"] else "draft", "")  # noqa: E731
    words, refused, began = [f"干活时说的第 {n + 1} 句" for n in range(times)], [], going()
    for said in words:
        app.do(f"draft member:lead {said}", "press return")
        # A message that was turned down comes back into the composer.
        wait(lambda: kept(said) or draft(app.do()) == said, f"「{said}」发出去，或退回来", 20)
        if not kept(said):
            refused.append([p["title"] for p in app.do()["problems"]][-1:])
    ran = going() - began
    c(not refused and ran > times, f"Agent 正在输出时（这期间又跑了 {ran} 条命令）从输入框发了 {times} 条，没有一条被退回（退回 {len(refused)} 条：{refused[:3]}）")
    fake.touch("chat-go")
    last = next((said for said in reversed(words) if kept(said)), None)
    if last:
        wait(lambda: any(last in e["data"]["text"] for e in events("member.message")), "Agent 干完，读到了这几句", 60)
    sent, prompts = [kept(said) for said in words], [e["data"]["prompt"] for e in events("session.prompt")]
    # They wait beside the conversation until the turn is over, and come into it with the next one.
    said_in = lambda s: [b["text"] for b in s["run"]["conversations"]["member:lead"]["bubbles"]]  # noqa: E731
    st = app.until(lambda s: not s["run"]["conversations"]["member:lead"]["working"] and all(said in said_in(s) for said in words if kept(said)),
                   "Agent 停下来了，发出的每条都在对话里", show=said_in)
    bubbles = said_in(st)
    shown = [bubbles.count(said) for said in words]
    told = [sum(prompt.count(said) for prompt in prompts) for said in words]
    c(sent == shown == told == [1] * times and not st["problems"],
      f"每条只有一份：记录里 {sent}，对话里 {shown}，交给 Agent {told}；页面上没有报错（{[p['title'] for p in st['problems']]}）")


# A scenario that took more than this many times its budget fails: it has become slow, or waits on
# something it should not. Up to there the report and the summary only name it.
OVER_BUDGET = 2


def _where(e):
    """The scenario's own line `e` came out of, not that of a helper every scenario shares."""
    lines = [(os.path.basename(f.filename), f.lineno) for f in traceback.extract_tb(e.__traceback__) if "e2e" in f.filename.replace("\\", "/").split("/")]
    file, line = next((at for at in reversed(lines) if at[0] not in ("app.py", "lib.py")), lines[-1])
    return f"{file}:{line}"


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
        say(f"  ✗ [{name}] 中止（{_where(e)}）：{e}")
    except Exception as e:  # noqa: BLE001 - a crash in one scenario must not hide the others
        c.error = f"{type(e).__name__}: {e}\n{traceback.format_exc()}"
        say(f"  ✗ [{name}] 出错（{_where(e)}）：{type(e).__name__}: {e}")
    c.seconds = time.time() - t0
    if budget and c.seconds > OVER_BUDGET * budget:
        c(False, f"用时 {c.seconds:.0f} 秒，超过预算 {budget} 秒的 {OVER_BUDGET} 倍：看报告里每项检查的时刻找出慢在哪一步，或改这个场景的预算")
    return c


def over_budget(results):
    """The scenarios that took longer than their budget, the furthest over first."""
    return sorted((r for r in results if r.budget and r.seconds > r.budget), key=lambda r: r.budget / r.seconds)


def read_report(path):
    """The scenarios of a report written by `write_report`, from its `.json`."""
    with open(os.path.splitext(path)[0] + ".json", encoding="utf-8") as f:
        found = json.load(f)["scenarios"]
    results = []
    for s in found:
        c = Checks(s["name"])
        c.error, c.seconds, c.budget = s["error"], s["seconds"], s["budget"]
        c.items, c.at = [(k["ok"], k["what"]) for k in s["checks"]], [k["at"] for k in s["checks"]]
        results.append(c)
    return results


def write_report(path, title, results, notes=()):
    """The report for people at `path` (each check after the second it was made at), and the same
    beside it as `.json`, for comparing one run with another."""
    with open(os.path.splitext(path)[0] + ".json", "w", encoding="utf-8") as f:
        json.dump({"title": title, "scenarios": [
            {"name": r.name, "passed": r.passed, "seconds": round(r.seconds, 1), "budget": r.budget, "error": r.error,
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
        if r.error:
            lines.append("")
            lines.append("```text")
            lines.append(r.error.rstrip())
            lines.append("```")
        lines.append("")
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines))

