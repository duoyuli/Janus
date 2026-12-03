"""The macOS app as the end-to-end tests drive it, and how a scenario run is recorded and reported
(docs/operations/20261031-testing.md#product_e2e)."""

import itertools
import json
import os
import shutil
import subprocess
import threading
import time
import traceback

from lib import Checks, Failure, say, wait


class App:
    """The macOS app, driven through `JANUS_SNAPSHOT_DIR` (frontend/macos/Sources/Janus/Core/Snapshots.swift).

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
        for key, value in dict({"janus.language": "zh-Hans"}, **(settings or {})).items():
            subprocess.run(["defaults", "write", self.suite, key, value], check=True)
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

    def until(self, pred, what, *lines, timeout=60):
        """Repeat the commands until the state satisfies `pred`; the last state is returned."""
        end, st = time.time() + timeout, None
        while time.time() < end:
            st = self.do(*lines, timeout=max(5, end - time.time()))
            if pred(st):
                return st
            time.sleep(0.5)
        shown = (st or {}).get("run") or st
        raise Failure(f"应用状态等待超时：{what}；最后的状态：{json.dumps(shown, ensure_ascii=False)[:2500]}")

    def ready(self, what="应用连上服务", timeout=90):
        """Until the app is connected to its server (it writes no connections before); its state then."""
        return self.until(lambda s: s.get("connections") is not None, what, timeout=timeout)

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


def run_scenario(fn, ctx, name):
    """Run one scenario; an exception ends it as failed and is kept for the report."""
    c = Checks(name)
    t0 = time.time()
    try:
        fn(ctx, c)
    except Failure as e:
        c.error = str(e)
        say(f"  ✗ [{name}] 中止：{e}")
    except Exception as e:  # noqa: BLE001 - a crash in one scenario must not hide the others
        c.error = f"{type(e).__name__}: {e}\n{traceback.format_exc()}"
        say(f"  ✗ [{name}] 出错：{type(e).__name__}: {e}")
    c.seconds = time.time() - t0
    return c


def write_report(path, title, results, notes=()):
    lines = [f"# {title}", ""]
    lines += list(notes) + [""] if notes else []
    passed = sum(1 for r in results if r.passed)
    lines.append(f"场景：{passed}/{len(results)} 通过")
    lines.append("")
    for r in results:
        lines.append(f"## {'✓' if r.passed else '✗'} {r.name}（{r.seconds:.0f} 秒）")
        lines.append("")
        for ok, what in r.items:
            lines.append(f"- {'✓' if ok else '✗'} {what}")
        if r.error:
            lines.append("")
            lines.append("```text")
            lines.append(r.error.rstrip())
            lines.append("```")
        lines.append("")
    with open(path, "w") as f:
        f.write("\n".join(lines))

