#!/usr/bin/env python3
"""How smooth the app is: its pages scrolled, its panels opened and closed, with as much in it as a heavy user has.

In the tests' virtual machine, windows shown, the app and the service built for release: a service on a scratch home is
filled, then the app is driven and says how long its main thread was at work (Snapshots+Smooth.swift). Nothing passes
or fails here. The machine's screen refreshes 60 times a second and a Mac's own up to 120, and its processors are this
Mac's: compare numbers with others taken the same way, a change with what was before it (`--against`), a page with the
smoothest one, and not with a Mac's own screen.

Usage: frontend/macos/e2e/smoothness.py [--only WORD ...] [--app DIR] [--out FILE.json] [--against FILE.json] [--times N] [--sample] [--shots]
`--only` takes the measures whose name holds one of the words; `--app` measures an app built before (its folder, as
`swift build -c release --show-bin-path` names it) instead of this checkout's; `--sample` writes the main thread's call
stacks beside the report, `--shots` a picture of each page.
"""

import argparse
import concurrent.futures
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time

# Imports from e2e/ must not leave __pycache__ in the checkout (AGENTS.md rule 9).
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "..", "backend", "e2e")]

from app import APP_BUILT, App, app_files  # noqa: E402
from lib import ROOT, SCRATCH, SERVER_BUILT, Failure, Registry, Server, free_addr, git_repo, lower_priority, machine_lock, real_node, run, say, server_files, stand_in_runtimes, wait  # noqa: E402
import scenarios  # noqa: E402
from scenarios.steward import ask, call  # noqa: E402
import vm  # noqa: E402
from stand_in_steward import stand_in_sidecar  # noqa: E402
from stand_in_telegram import TOKEN, Telegram  # noqa: E402

# Where the pointer lies: over a page of the settings, over the panel beside a conversation, over the conversation.
PAGE, PANEL, TALK = "760,450", "-250,500", "560,400"

REPLY = """## 第 {n} 步做完了

改了 `billing/export.py`，金额按两位小数输出，时区统一用 UTC。下面是**要点**：

- 分页查询，每页 500 行，不会一次读进内存
- 出错时返回 `413`，写明上限和建议的时间范围
- 列名和顺序照旧，老的脚本不用改

```python
def export(start, end):
    for page in pages(start, end, size=500):
        yield from rows(page)
```

| 文件 | 改动 | 说明 |
| --- | --- | --- |
| `billing/export.py` | +42 −10 | 流式输出 |
| `tests/test_export.py` | +88 | 边界和转义 |

接下来检查导出按钮在窄窗口里的位置，再把文档补上。"""


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


class Filled:
    """A service filled with a heavy user's work, and the app on it. Each part is made when a measure first asks for it."""

    def __init__(self, tmp, report):
        self.tmp, home, host = tmp, os.path.join(tmp, "home"), os.path.join(tmp, "host")
        for d in (home, host, report):
            os.makedirs(d, exist_ok=True)
        stand_in_runtimes(home, sys.executable)
        stand_in_sidecar(home, sys.executable)
        self.bot = Telegram()
        env = {"JANUS_NODE": real_node(), "npm_config_registry": Registry().url, "JANUS_MAX_RUNNING_RUNS": "32", "JANUS_MAX_OPEN_CHATS": "8", "JANUS_TELEGRAM_URL": self.bot.url}
        addr = free_addr()
        self.server = Server(os.environ[SERVER_BUILT], home, os.path.join(report, "janus.log"), addr=addr, env=env, host_home=host)
        self.server.start()
        self.ctx = scenarios.Ctx(tmp=tmp, home=home, host_home=host, addr=addr, server=self.server, report=report, python=sys.executable)
        self.app = App(os.environ[APP_BUILT], home, addr, os.path.join(report, "app"), os.path.join(report, "app.log"), env={"JANUS_E2E_VISIBLE": "1", "JANUS_E2E_SMOOTH": "1"})
        self.app.ready()
        self.app.do("size 1280x860")
        self.made = {}

    def part(self, name):
        if name not in self.made:
            t = time.time()
            self.made[name] = getattr(self, name)()
            say(f"  准备好了 {name}（{time.time() - t:.0f} 秒）")
        return self.made[name]

    def close(self):
        self.app.quit()
        self.server.stop()
        self.bot.server.shutdown()

    def api(self, *a, **kw):
        return self.ctx.api(*a, **kw)

    def steward(self):
        """Set up as the person has it: a model, Telegram connected, who they are, a wiki."""
        self.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-smooth-0123456789"})
        self.api("POST", "/api/steward/consent", {"agree": True})
        self.api("POST", "/api/steward/channels/telegram/connect", {"given": {"token": TOKEN}}, timeout=60)
        telegram = lambda: next(r for r in self.api("GET", "/api/steward?lang=zh")["channels"]["rows"] if r["id"] == "telegram")  # noqa: E731
        link = wait(lambda: (telegram()["binding"] or {}).get("qr"), "Telegram 的二维码", 60)
        self.bot.says("/start " + link.split("start=")[1])
        wait(lambda: (telegram()["binding"] or {}).get("who"), "点了开始", 60)
        self.api("POST", "/api/steward/channels/telegram/confirm")
        wait(lambda: telegram()["state"] == "connected", "Telegram 连上", 60)
        self.api("PUT", "/api/steward/privacy", {"me": ["小明", "ming@example.com", "ming.work@example.com", "阿明", "Ming Li"]})

    def team(self):
        return self.ctx.team("desk", members=("m1", "m2"))

    def long_chat(self):
        """A long conversation whose person changed forty files, some of them long, in a copy of the repository."""
        t = self.part("team")
        repo = git_repo(self.ctx.path("ledger"), {f"src/part{i:02d}.py": "".join(f"value_{n} = {n}\n" for n in range(1500 if i < 4 else 60)) for i in range(20)})
        write(f"{repo}/notes.md", "写到一半\n")
        project = self.api("POST", "/api/setup/projects", {"name": "ledger", "path": repo, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"]
        chat = self.ctx.run(self.api("POST", "/api/start", {"who": {"employee": t.member("m1")}, "project": project, "text": "开始"})["id"])
        wait(lambda: self.ctx.replied(chat.id, "开始"), "对话开始", 60)
        copy = chat.detail()["run"]["workdir"]
        for i in range(20):
            lines = [f"value_{n} = {n}" for n in range(1500 if i < 4 else 60)]
            for n in range(0, len(lines), 3 if i < 4 else 7):
                lines[n] = f"value_{n} = compute({n}, rounding='half-even', currency=CURRENCY)  # 第 {n} 行改过"
            write(f"{copy}/src/part{i:02d}.py", "\n".join(lines) + "\n")
            write(f"{copy}/src/new{i:02d}.py", "".join(f"def added_{n}():\n    return {n}\n" for n in range(600 if i < 2 else 20)))
        for n in range(60):
            said = REPLY.format(n=n)
            chat.act("message", member="lead", text=said)
            wait(lambda: self.ctx.replied(chat.id, f"## 第 {n} 步做完了"), f"第 {n} 条回复", 60)
        wait(lambda: chat.has("chat.changes") and chat.has("chat.changes")[-1]["data"]["files"] >= 40, "改动都算进来了", 60)
        return chat

    def crowd(self):
        """Forty projects, and a hundred and twenty chats over them, some waiting on the person."""
        t = self.part("team")
        who = {"employee": t.member("m1")}
        projects = []
        for n in range(40):
            path = self.ctx.path("crowd", f"p{n:02d}")
            write(f"{path}/README.md", f"# 项目 {n}\n")
            projects.append(self.api("POST", "/api/setup/projects", {"name": f"项目 {n:02d} 的名字", "path": path, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"])

        def one(n):
            said = f"第 {n} 个对话，把导出的列名改成中文" + ("，[ask-once]" if n % 12 == 0 else "")
            return self.api("POST", "/api/start", {"who": who, "project": projects[n * 7 % 40], "text": said}, timeout=60)["id"]
        with concurrent.futures.ThreadPoolExecutor(8) as pool:
            chats = list(pool.map(one, range(120)))
        wait(lambda: self.ctx.replied(chats[-1], "第 119 个对话"), "最后一个对话回复了", 120)
        return projects, chats

    def steward_work(self):
        """What a steward has after some months: follow-ups, wiki pages, a long conversation."""
        self.part("steward")
        for n in range(4):
            ask(self.ctx, *(call("add_follow_up", {"text": f"第 {n * 20 + i} 条：周五前把第三季度营收报表发给王总，附上和上季度的对比"}) for i in range(20)))
        for n in range(4):
            ask(self.ctx, *(call("edit_page", {"page": f"项目 {n * 10 + i}", "kind": "project", "summary": "在做导出功能的改版，本月上线", "add": [
                {"section": "现状", "text": f"第 {k} 条：接口按天分页，每页 500 行，出错时返回 413"} for k in range(12)]}) for i in range(10)))
        for n in range(20):
            ask(self.ctx, f"第 {n} 个问题：这周有什么要我定的？\n\n" + REPLY.format(n=n))

    def run_page(self):
        """A team's goal with a dozen subtasks done."""
        t = self.part("team")
        run = t.run("把导出做成流式的")
        run.orchestrate(*({"id": f"S{n}", "title": f"第 {n} 步：导出改成分页", "instructions": "改 billing/export.py，金额按两位小数输出，时区统一用 UTC。" * 4,
                           "assignee": t.member("m1" if n % 2 else "m2"), "acceptance": ["测试通过", "列名不变"]} for n in range(12)))
        wait(lambda: len({e["subtask"] for e in run.has("subtask.succeeded")}) >= 12, "十二个子任务都做完", 180)
        return run

    def streaming(self):
        """A chat whose agent writes as it is read."""
        t = self.part("team")
        chat = self.ctx.run(self.api("POST", "/api/start", {"who": {"employee": t.member("m2")}, "text": "开始"})["id"])
        wait(lambda: self.ctx.replied(chat.id, "开始"), "对话开始", 60)
        for n in range(12):
            chat.act("message", member="lead", text=REPLY.format(n=n))
            wait(lambda: self.ctx.replied(chat.id, f"## 第 {n} 步做完了"), f"第 {n} 条回复", 60)
        return chat

    def document(self):
        path = self.ctx.path("report.md")
        write(path, "# 报告\n\n" + "\n\n".join(REPLY.format(n=n) for n in range(40)))
        return path

    def measure(self, name, *what, before=(), settle=1.0, times=1, sample=None, shot=False):
        """`what` measured `times` over after the commands `before`, and the middle of what came out."""
        found = []
        for n in range(times):
            for c in before:
                if callable(c):
                    c()
                elif c.startswith("wait "):
                    time.sleep(float(c.split()[1]))
                else:
                    self.app.do(c)
            if not what:
                return None
            time.sleep(settle)
            if shot and n == 0:
                self.app.do(f"shot-frame {name}")
            out = os.path.join(self.app.dir, f"measured-{name}.json")
            stacks = sample and n == 0 and subprocess.Popen(["sudo", "-n", "sample", str(self.app.proc.pid), "8", "1", "-file", os.path.join(sample, f"{name}.txt")],
                                                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if stacks:
                time.sleep(1.5)
            self.app.do(f"smooth measured-{name} {' '.join(w() if callable(w) else w for w in what)}", timeout=90)
            with open(out) as f:
                found.append(json.load(f))
            os.remove(out)
            if stacks:
                stacks.wait()
        return {k: statistics.median(f[k] for f in found) for k in found[0]}


def measures(f):
    """Each measure: its name, the part of the data it needs, what is measured, and the commands before it."""
    chat = lambda: f"open solo:{f.part('long_chat').id}"  # noqa: E731
    other = lambda: f"open solo:{f.part('streaming').id}"  # noqa: E731
    clear = ["window", "close-sheet", "steward-tab", "open inbox"]
    swipe, do = lambda at: ("swipe", at), lambda *c: ("do", *c)  # noqa: E731

    # What a step costs at least: compare the steps of the pages with it.
    for kind in ("appkit", "swiftui"):
        yield f"下限-{kind}", (), ("floor", kind), lambda: clear

    for tab in ("general", "permissions", "about", "agents", "employees", "presets", "steward", "library:skill", "library:mcp", "usage"):
        yield f"设置-{tab}", ("team", "steward"), swipe(PAGE), lambda tab=tab: [*clear, f"open settings:{tab}"]

    yield "对话", ("long_chat",), swipe(TALK), lambda: [*clear, chat(), "page talk", "wait 1"]
    yield "面板-改动", ("long_chat",), swipe(PANEL), lambda: [*clear, chat(), "page changes", "wait 1"]
    yield "打开-改动", ("long_chat",), do("page", "changes"), lambda: [*clear, chat(), "page talk", "wait 1"]
    deep = ["page changes", "wait 1", *(w for n in (1, 2, 3) for w in (f"click src/part0{n}.py", "wait 1")), f"smooth there down {PANEL}"]
    yield "关闭-改动", ("long_chat",), do("page", "talk"), lambda: [*clear, chat(), *deep]
    yield "关闭-改动-很深", ("long_chat",), do("page", "talk"), lambda: [*clear, chat(), *deep, *[f"smooth there down {PANEL}"] * 8]
    yield "铺满-改动", ("long_chat",), do("page", "full"), lambda: [*clear, chat(), *deep]
    yield "换标签-改动到计划", ("long_chat",), do("page", "plan"), lambda: [*clear, chat(), "page changes", "wait 1"]
    yield "拖窗口-改动", ("long_chat",), ("resize",), lambda: [*clear, chat(), "page changes", "wait 1"]
    for tab in ("plan", "files", "audit"):
        yield f"面板-{tab}", ("long_chat",), swipe(PANEL), lambda tab=tab: [*clear, chat(), f"page {tab}", "wait 1"]
    yield "拖窗口-对话", ("long_chat",), ("resize",), lambda: [*clear, chat(), "page talk", "wait 1"]

    yield "对话-正在写", ("streaming",), swipe(TALK), lambda: [*clear, other(), "page talk", lambda: f.part("streaming").act("message", member="lead", text=REPLY.format(n=99) + "\n[stream]"), "wait 1"]
    yield "换对话", ("long_chat", "streaming"), do(chat), lambda: [*clear, chat(), "wait 1", other(), "wait 1"]
    yield "打开-设置", ("long_chat", "steward"), do("open", "settings:steward"), lambda: [*clear, chat(), "wait 1"]
    yield "关闭-设置", ("long_chat", "steward"), do("open", "inbox"), lambda: [*clear, chat(), "open settings:steward", "wait 1"]
    yield "弹窗-新建项目", ("long_chat",), do("new-project"), lambda: [*clear, chat(), "wait 1"]
    yield "单独窗口-审阅", ("long_chat",), swipe("400,400"), lambda: [*clear, chat(), "review", "wait 2", "window 审阅"]
    yield "单独窗口-文档", ("document",), swipe("400,400"), lambda: [*clear, f"doc local:{f.part('document')}", "wait 2", "window report"]
    yield "单独窗口-关", ("document",), None, lambda: ["window", f"doc close:{f.part('document')}"]

    run = lambda: f"open run:{f.part('run_page').id}"  # noqa: E731
    yield "任务-对话", ("run_page",), swipe(TALK), lambda: [*clear, run(), "page talk", "wait 1"]
    for tab in ("plan", "files", "audit", "subtask:S1"):
        yield f"任务-{tab}", ("run_page",), swipe(PANEL), lambda tab=tab: [*clear, run(), f"page {tab}", "wait 1"]

    talk = [*clear, "open steward"]
    yield "管家-对话", ("steward_work",), swipe(TALK), lambda: [*talk, "wait 1"]
    for tab in ("today", "followUps", "briefs", "wiki", "sources", "activity"):
        yield f"管家-{tab}", ("steward_work",), swipe(PANEL), lambda tab=tab: [*talk, f"steward-tab {tab}", "wait 1"]
    yield "打开-管家跟进", ("steward_work",), do("steward-tab", "followUps"), lambda: [*talk, "wait 1"]
    yield "关闭-管家跟进", ("steward_work",), do("steward-tab"), lambda: [*talk, "steward-tab followUps", "wait 1"]

    yield "侧栏", ("crowd",), swipe("130,500"), lambda: [*clear, "wait 1"]
    yield "收件箱", ("crowd",), swipe(PAGE), lambda: [*clear, "wait 1"]
    yield "项目页", ("crowd",), swipe(PAGE), lambda: [*clear, f"open project:{f.part('crowd')[0][0]}", "wait 1"]
    yield "新对话页", ("crowd",), swipe(PAGE), lambda: [*clear, "open start", "wait 1"]
    yield "很多项目时-设置-steward", ("crowd", "steward_work"), swipe(PAGE), lambda: [*clear, chat(), "open settings:steward", "wait 1"]
    yield "很多项目时-对话", ("crowd", "long_chat"), swipe(TALK), lambda: [*clear, chat(), "page talk", "wait 1"]


def guest(a):
    """In the virtual machine: everything measured, into the report."""
    report = os.path.join(os.environ[SCRATCH], "report")
    with tempfile.TemporaryDirectory(prefix="janus-smooth-") as tmp:
        f = Filled(tmp, report)
        results = {}
        try:
            for name, parts, what, before in measures(f):
                if a.only and not any(w in name for w in a.only):
                    continue
                try:
                    for p in parts:
                        f.part(p)
                    found = f.measure(name, *(what or ()), before=before(), times=a.times, sample=report if a.sample else None, shot=a.shots)
                    if found:
                        results[name] = found
                        say(f"  {name}: {json.dumps(found)}")
                except Failure as e:
                    say(f"  ✗ {name}: {e}")
                write(os.path.join(report, "smoothness.json"), json.dumps(results, indent=1))
        finally:
            f.close()


def table(now, then):
    """What was measured, one to a line, with what it was before: a page's steps, and what was done once."""
    both = [(label, r) for name, m in now.items() for label, r in ((name, m), ("之前", (then or {}).get(name))) if r]
    say("\n| 滑动 | 每步微秒（中位 / 95% / 最慢 / 平均） | 每次刷新的工作（中位 / 95%，毫秒） | 掉帧 | 固定计算微秒 |\n| --- | --- | --- | --- | --- |")
    for label, r in both:
        if r.get("missing"):
            say(f"| {label} | 内容没有超出一屏，不用滑 |  |  |  |")
        elif "step50" in r:
            work = (f"{r['work50']:.1f} / {r['work95']:.1f}", f"{r['dropped']:.0f} / {r['refreshes']:.0f}") if "work50" in r else ("", "")
            steps = " / ".join(f"{r[k]:.0f}" if k in r else "" for k in ("step50", "step95", "stepMost", "step"))
            say(f"| {label} | {steps} | {work[0]} | {work[1]} | {r.get('speed', '')} |")
    say("\n| 动作 | 最长卡住（毫秒） | 到安静 | CPU | 掉帧 |\n| --- | --- | --- | --- | --- |")
    for label, r in both:
        if not r.get("missing") and "step50" not in r:
            say(f"| {label} | {r['longest']:.0f} | {r['settled']:.0f} | {r['cpu']:.0f} | {r['dropped']:.0f} / {r['refreshes']:.0f} |")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--only", action="append", default=[])
    p.add_argument("--app")
    p.add_argument("--out")
    p.add_argument("--against")
    p.add_argument("--times", type=int, default=1)
    p.add_argument("--sample", action="store_true")
    p.add_argument("--shots", action="store_true")
    a = p.parse_args()
    if vm.GUEST in os.environ:
        return guest(a)
    machine_lock("smoothness.py")
    lower_priority()
    mac, back = os.path.join(ROOT, "frontend", "macos"), os.path.join(ROOT, "backend")
    with vm.machine() as machine, concurrent.futures.ThreadPoolExecutor(2) as pool:
        server = pool.submit(run, ["cargo", "build", "--release", "--locked", "-q"], cwd=back)
        if not a.app:
            run(["swift", "build", "-c", "release", "-q"], cwd=mac)
            a.app = subprocess.run(["swift", "build", "-c", "release", "--show-bin-path"], cwd=mac, capture_output=True, text=True, check=True).stdout.strip()
        server.result()
        machine.push("smoothness", {**server_files(os.path.join(back, "target", "release", "janus")), **app_files(os.path.join(os.path.abspath(a.app), "Janus"))})
        env = {SERVER_BUILT: vm.guest_dir("smoothness", "bin", "janus"), APP_BUILT: vm.guest_dir("smoothness", "app", "Janus")}
        flags = [x for w in a.only for x in ("--only", w)] + ["--times", str(a.times)] + ["--sample"] * a.sample + ["--shots"] * a.shots
        out = tempfile.mkdtemp(prefix="janus-smoothness-")
        machine.run_test("smoothness", [f"{vm.CLT}/usr/bin/python3", "-I", "frontend/macos/e2e/smoothness.py", *flags], env, out)
    with open(os.path.join(out, "report", "smoothness.json")) as f:
        now = json.load(f)
    then = None
    if a.against:
        with open(a.against) as f:
            then = json.load(f)
    table(now, then)
    if a.out:
        write(os.path.abspath(a.out), json.dumps(now, indent=1))
    say(f"\n报告：{out}/report")


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
