#!/usr/bin/env python3
"""产品场景：真实的应用和服务，装满一个重度用户的数据，做一件事，应用自己说花了多少（`frontend/macos/perf/Smooth.swift`、`frontend/windows/perf/Smooth.cs`）。
两个平台的场景同名，做法相同。

一个进程只管一个版本：起它的服务、装数据，然后每一轮重新打开应用，各个场景量一遍。起服务和装数据用的是这个版本自己的测试脚本（`--repo`），
所以旧版配旧脚本；做什么、怎么量用这一份。由 `inside.py` 起两个这样的进程，从标准输入逐行交代要做什么，结果写在以 `@@` 开头的一行里。
"""

import argparse
import concurrent.futures
import contextlib
import ctypes
import functools
import itertools
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import traceback
from dataclasses import dataclass, field

sys.dont_write_bytecode = True
WINDOWS = sys.platform == "win32"
if WINDOWS and not hasattr(os, "getuid"):
    os.getuid = lambda: 0
HERE = os.path.dirname(os.path.abspath(__file__))

# 主窗口 1280×860：页面中间、右侧面板、对话、侧栏。
PAGE, PANEL, TALK, SIDEBAR = "760,450", "-250,500", "560,400", "130,500"
LETTERS = "the quick brown fox jumps"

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


@dataclass
class Scene:
    """`parts` 是它要的数据，`before` 是量之前的命令，`how` 是怎么量（`smooth` 的参数），都可以用 `{long_chat}` 这样的写法代入数据的 id。

    `back` 有的是一开一关：`how` 和 `back` 轮着做几次，第一次不算（它做的是以后不用再做的事），两个方向各是一个场景。
    """
    name: str
    how: str
    parts: tuple = ()
    before: tuple = ()
    back: str = ""
    # 关的那个场景叫什么。
    other: str = ""
    # 做完以后应用应该是什么样：{状态里的字段: 值}，不是就说明那一下没有发生。
    then: dict = field(default_factory=dict)
    undone: dict = field(default_factory=dict)
    # 平时就量的；别的加 `--all` 才量。
    core: bool = False
    # 里面没有 Janus 的代码，是别的场景的下限：量一次就够，不比新旧。
    floor: bool = False
    only: str = ""
    # 另开一次应用来做：前面做过什么会影响它。
    fresh: bool = False

    @property
    def repeats(self):
        return 3 if self.how.startswith(("type", "hover")) else 1

    @property
    def names(self):
        return (self.name, self.other) if self.back else (self.name,)


CLEAR = ("window", "close-sheet", "steward-tab", "open inbox") if not WINDOWS else ("close-sheet", "steward-tab", "open inbox")
LONG, OTHER = "open solo:{long_chat}", "open solo:{streaming}"
CHANGES = (*CLEAR, LONG, "page changes", "wait 0.5")


def scenes():
    """按做的先后。每轮都从新打开的应用开始，前面的会影响后面的，所以顺序是固定的。"""
    mac = {"only": "darwin"}
    yield Scene("空列表-滑动", "floor list", floor=True)
    if WINDOWS:
        yield Scene("空页面-滑动", "floor page", floor=True)
    yield Scene("空面板-打开", "floor panel open", back="floor panel close", other="空面板-关闭", floor=True)
    yield Scene("对话-滑动", f"scroll {TALK}", ("long_chat",), (*CLEAR, LONG, "page talk", "wait 0.5"), core=True)
    yield Scene("改动-打开", "do page changes", ("long_chat",), (*CLEAR, LONG, "page talk", "wait 0.5"), "do page talk", "改动-关闭", {"panel": True}, {"panel": False}, core=True)
    yield Scene("改动-滑动", f"scroll {PANEL}", ("long_chat",), CHANGES, core=True)
    yield Scene("换对话-到长的", f"do {LONG}", ("long_chat", "streaming"), (*CLEAR, OTHER, "page talk", "wait 0.5"), f"do {OTHER}", "换对话-到短的",
                {"screen": "solo:{long_chat}"}, {"screen": "solo:{streaming}"}, core=True)
    yield Scene("设置-打开", "do open settings:steward", ("long_chat", "steward"), (*CLEAR, LONG, "page talk", "wait 0.5"), f"do {LONG}", "设置-关闭", {"settings": True}, {"settings": False}, core=True)
    yield Scene("管家设置-滑动", f"scroll {PAGE}", ("steward",), (*CLEAR, "open settings:steward", "wait 0.5"), core=True)
    yield Scene("打字", f"type {LETTERS}", ("long_chat",), (*CLEAR, LONG, "page talk", "draft member:lead ", "wait 0.5"), core=True)
    yield Scene("流式回复", "watch 4", ("streaming",), (*CLEAR, OTHER, "page talk", "wait 0.5", "say"), core=True)

    for tab in ("general", "agents", "employees"):
        yield Scene(f"设置-{tab}-滑动", f"scroll {PAGE}", ("team", "steward"), (*CLEAR, f"open settings:{tab}", "wait 0.5"), **mac)
    # 这几页一屏放得下，滑不动，只量打开。
    for tab in ("permissions", "presets", "library:skill", "library:mcp", "usage"):
        yield Scene(f"设置-换到{tab}", f"do open settings:{tab}", ("team", "steward"), (*CLEAR, "open settings:general", "wait 0.5"), "do open settings:general", f"设置-从{tab}换回", **mac)
    deep = (*CHANGES, *(w for n in (1, 2, 3) for w in (f"click src/part0{n}.py", "wait 0.5")), f"smooth there down {PANEL}")
    yield Scene("改动很深-关闭", "do page talk", ("long_chat",), (*deep, *[f"smooth there down {PANEL}"] * 8), **mac)
    yield Scene("改动-铺满", "do page full", ("long_chat",), deep, **mac)
    yield Scene("改动-换到计划", "do page plan", ("long_chat",), CHANGES, **mac)
    yield Scene("改动-拖窗口", "resize", ("long_chat",), CHANGES, **mac)
    yield Scene("对话-拖窗口", "resize", ("long_chat",), (*CLEAR, LONG, "page talk", "wait 0.5"), **mac)
    yield Scene("新建项目-打开", "do new-project", ("long_chat",), (*CLEAR, LONG, "page talk", "wait 0.5"), "do close-sheet", "新建项目-关闭", **mac)
    yield Scene("审阅窗口-滑动", "scroll 400,400", ("long_chat",), (*CHANGES, "smooth there review", "wait 2", "window 审阅"), **mac)
    yield Scene("文档窗口-滑动", "scroll 400,400", ("document",), (*CLEAR, "doc local:{document}", "wait 2", "window report"), **mac)

    run = ("window", "doc close:{document}", *CLEAR, "open run:{run_page}")
    yield Scene("任务-滑动", f"scroll {TALK}", ("run_page", "document"), (*run, "page talk", "wait 0.5"), **mac)
    for tab in ("plan", "files", "audit"):
        yield Scene(f"任务-{tab}-滑动", f"scroll {PANEL}", ("run_page", "document"), (*run, f"page {tab}", "wait 0.5"), **mac)

    steward = (*CLEAR, "open steward")
    yield Scene("管家对话-滑动", f"scroll {TALK}", ("steward_work",), (*steward, "wait 0.5"))
    # 别的几页就几行，滑不动。
    for tab in ("followUps", "activity"):
        yield Scene(f"管家-{tab}-滑动", f"scroll {PANEL}", ("steward_work",), (*steward, f"steward-tab {tab}", "wait 0.5"))
    yield Scene("管家-wiki-滑动", f"scroll {PANEL}", ("steward_work",), (*steward, "steward-tab wiki", "wait 0.5", "click 项目 39" if WINDOWS else "steward-wiki-open 项目 39", "wait 0.5"))
    yield Scene("管家跟进-打开", "do steward-tab followUps", ("steward_work",), (*steward, "wait 0.5"), "do steward-tab", "管家跟进-关闭")
    yield Scene("管家记录-打开", "do steward-tab activity", ("steward_work",), (*steward, "wait 0.5"), "do steward-tab", "管家记录-关闭")

    yield Scene("侧栏-滑动", f"scroll {SIDEBAR}", ("crowd",), (*CLEAR, "wait 0.5"))
    yield Scene("收件箱-滑动", f"scroll {PAGE}", ("crowd",), (*CLEAR, "wait 0.5"))
    yield Scene("项目页-滑动", f"scroll {PAGE}", ("crowd",), (*CLEAR, "open project:{crowd}", "wait 0.5"))
    yield Scene("新对话页-打开", "do open start", ("crowd", "long_chat"), (*CLEAR, LONG, "page talk", "wait 0.5"), f"do {LONG}", "新对话页-关闭", {"screen": "start"}, {"screen": "solo:{long_chat}"})
    yield Scene("很多项目时-换对话", f"do {LONG}", ("crowd", "long_chat", "streaming"), (*CLEAR, OTHER, "page talk", "wait 0.5"), f"do {OTHER}", "很多项目时-换回来")

    yield Scene("项目记忆-滑动", f"scroll {PAGE}", ("kept_busy",), (*CLEAR, "open memory:{kept_busy}", "wait 0.5"))
    yield Scene("值班页-滑动", f"scroll {PAGE}", ("kept_busy",), (*CLEAR, "open loops:{kept_busy}", "wait 0.5"))
    yield Scene("长文件-收起", "press src/new00.py", ("long_chat",), CHANGES, "press src/new00.py", "长文件-展开")
    yield Scene("长过程-展开", "do fold row:{many_calls} open", ("many_calls",), (*CLEAR, "open solo:{calling}", "page talk", "wait 0.5"), "do fold row:{many_calls} closed", "长过程-收起", **mac)
    yield Scene("侧栏-悬停", "hover 130,200 130,700", ("crowd",), (*CLEAR, "wait 0.5"))
    yield Scene("对话-悬停", "hover 560,150 560,650", ("long_chat",), (*CLEAR, LONG, "page talk", "wait 0.5"))
    yield Scene("改动-悬停", "hover -250,200 -250,700", ("long_chat",), CHANGES)

    yield Scene("空闲", "rest 3", ("long_chat",), (*CLEAR, LONG, "page talk", "wait 2"), core=True)
    # 打开过哪些页面，内存就有多大：每次都是这几页。
    yield Scene("内存", "memory", ("long_chat", "streaming", "steward"),
                (*CLEAR, LONG, "page changes", "wait 1", "page talk", OTHER, "wait 1", "open settings:steward", "wait 1", "open inbox", "wait 2"), core=True, fresh=True)


# 每轮打开应用就量到了，不用再做什么。
START = "启动"
# 每种做法里拿来下结论的数。别的（滚了多远、掉了几帧）只记下来。
STEP = ("work50", "work95", "dwm") if WINDOWS else ("step",)
# Mac 上滑动只凭「每步」：真的滑起来那几帧翻倍也分不出来。
KEPT = {"scroll": STEP, "floor list": STEP, "floor page": STEP,
        "floor panel": ("cpu", "longest", "dwm"), "do": ("cpu", "longest", "dwm"), "resize": ("cpu", "longest"), "type": ("cpu", "longest", "dwm"),
        "press": ("cpu", "longest", "dwm"), "hover": ("cpu", "longest", "dwm"), "watch": ("cpu", "work95", "dwm"), "rest": ("idle", "dwm"), "memory": ("memory",)}


def kept(how, said):
    return {k: said.get(k) for k in next(keys for start, keys in KEPT.items() if how.startswith(start)) if k in said or (k == "dwm") == WINDOWS}


# 处理器被抢走超过这个比例就重来，一共最多做几遍。平常在一成上下，超过三成的那几次量出来的数能差七成。
CALM, TRIES = 0.3, 2


class Meter:
    """处理器有没有被抢走：另起一个进程，每 10 毫秒做一遍同样的计算，记下做了多久。虚拟机被别的任务挤掉时，它也跟着变慢。

    什么时候做的用 `time.time`：Mac 虚拟机的 Python 3.9 里，`perf_counter` 从各进程自己第一次用它时算起，两个进程的对不上。"""
    CODE = """
import sys, time
while True:
    at, t = time.time(), time.perf_counter()
    for _ in range(20000): pass
    print(at, time.perf_counter() - t, flush=True)
    time.sleep(0.01)
"""

    def __init__(self, at):
        self.at = at
        with open(at, "w") as f:
            self.proc = subprocess.Popen([sys.executable, "-I", "-c", self.CODE], stdout=f)

    def robbed(self, began, ended):
        """这段时间里有多大一部分被抢走了：做同样的计算，比最快的时候多花的时间占多少。太短、一次也没记下的是 None。"""
        with open(self.at) as f:
            every = [tuple(map(float, line.split())) for line in f if line.endswith("\n")]
        took = sorted(x for _, x in every)
        here = [x for t, x in every if began <= t <= ended]
        if not here:
            return None
        least = took[len(took) // 20]
        return max(0.0, 1 - least * len(here) / sum(here))

    def close(self):
        self.proc.kill()
        self.proc.wait()


class Side:
    """一个版本：它的服务，装好的数据，和每轮新开的应用。"""

    def __init__(self, a):
        import lib
        import app as app_module
        # 问应用的话答没答，看得勤一些：平常隔 0.2 秒才看，一轮要问几十次。
        app_module.wait = functools.partial(lib.wait, every=0.02)
        self.lib, self.a, self.App = lib, a, app_module.App
        self.report = a.out
        self.tmp = tempfile.mkdtemp(prefix="janus-perf-side-")
        home, host = os.path.join(self.tmp, "home"), os.path.join(self.tmp, "host")
        for d in (home, host, self.report):
            os.makedirs(d, exist_ok=True)
        import stand_in_steward
        from stand_in_telegram import Telegram
        if WINDOWS:
            import scenarios
            scenarios.stand_in(home)
        else:
            lib.stand_in_runtimes(home, sys.executable)
        stand_in_steward.stand_in_sidecar(home, sys.executable)
        self.bot = Telegram()
        env = {"JANUS_NODE": lib.real_node(), "JANUS_MAX_RUNNING_RUNS": "32", "JANUS_MAX_OPEN_CHATS": "8", "JANUS_TELEGRAM_URL": self.bot.url,
               **({} if WINDOWS else {"npm_config_registry": lib.Registry().url})}
        addr = lib.free_addr()
        self.server = lib.Server(a.server, home, os.path.join(self.report, "service.log"), addr=addr, env=env, host_home=host)
        self.server.start()
        self.ctx = lib.Ctx(tmp=self.tmp, home=home, host_home=host, addr=addr, server=self.server, report=self.report, python=sys.executable)
        self.app, self.count, self.made = None, 0, {}
        self.meter = Meter(os.path.join(self.tmp, "meter"))

    def close(self):
        self.shut()
        self.meter.close()
        self.server.stop()
        self.bot.server.shutdown()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def api(self, *a, **kw):
        return self.ctx.api(*a, **kw)

    # ---- 数据 ----

    def part(self, name):
        if name not in self.made:
            t = time.time()
            try:
                self.made[name] = getattr(self, name)()
                self.lib.say(f"  准备好了 {name}（{time.time() - t:.0f} 秒）")
            except Exception as e:  # noqa: BLE001
                # 要它的场景都做不成，别的照做；不再试，一次就要几分钟。
                traceback.print_exc()
                self.made[name] = e
        if isinstance(self.made[name], Exception):
            raise self.lib.Failure(f"数据 {name} 没有装好：{self.made[name]}")
        return self.made[name]

    def replied(self, chat, first):
        return any(e["type"] == "member.message" and first in e["data"].get("text", "") for e in self.ctx.run(chat).events())

    def steward(self):
        """用户设好的样子：模型、接上的 Telegram、他是谁。"""
        from stand_in_telegram import TOKEN
        wait = self.lib.wait
        self.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-perf-0123456789"})
        self.api("POST", "/api/steward/consent", {"agree": True})
        self.api("POST", "/api/steward/channels/telegram/connect", {"given": {"token": TOKEN}}, timeout=60)

        def telegram():
            return next(r for r in self.api("GET", "/api/steward?lang=zh")["channels"]["rows"] if r["id"] == "telegram")
        link = wait(lambda: (telegram()["binding"] or {}).get("qr"), "Telegram 的二维码", 60)
        self.bot.says("/start " + link.split("start=")[1])
        wait(lambda: (telegram()["binding"] or {}).get("who"), "点了开始", 60)
        self.api("POST", "/api/steward/channels/telegram/confirm")
        wait(lambda: telegram()["state"] == "connected", "Telegram 连上", 60)
        self.api("PUT", "/api/steward/privacy", {"me": ["小明", "ming@example.com", "ming.work@example.com", "阿明", "Ming Li"]})

    def team(self):
        return self.ctx.team("desk", members=("m1", "m2"))

    def talked(self, chat, replies):
        for n in range(replies):
            chat.act("message", member="lead", text=REPLY.format(n=n))
            self.lib.wait(lambda n=n: self.replied(chat.id, f"## 第 {n} 步做完了"), f"第 {n} 条回复", 60, every=0.05)

    def long_chat(self):
        """一段长对话，在仓库的副本里改了四十个文件，有几个很长。"""
        t = self.part("team")
        repo = self.lib.git_repo(self.ctx.path("ledger"), {f"src/part{i:02d}.py": "".join(f"value_{n} = {n}\n" for n in range(1500 if i < 4 else 60)) for i in range(20)})
        write(f"{repo}/notes.md", "写到一半\n")
        project = self.api("POST", "/api/setup/projects", {"name": "ledger", "path": repo, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"]
        chat = self.ctx.run(self.api("POST", "/api/start", {"who": {"employee": t.member("m1")}, "project": project, "text": "开始"})["id"])
        self.lib.wait(lambda: self.replied(chat.id, "开始"), "对话开始", 60)
        copy = chat.detail()["run"]["workdir"]
        for i in range(20):
            lines = [f"value_{n} = {n}" for n in range(1500 if i < 4 else 60)]
            for n in range(0, len(lines), 3 if i < 4 else 7):
                lines[n] = f"value_{n} = compute({n}, rounding='half-even', currency=CURRENCY)  # 第 {n} 行改过"
            write(f"{copy}/src/part{i:02d}.py", "\n".join(lines) + "\n")
            write(f"{copy}/src/new{i:02d}.py", "".join(f"def added_{n}():\n    return {n}\n" for n in range(600 if i < 2 else 20)))
        self.talked(chat, 40)
        self.lib.wait(lambda: chat.has("chat.changes") and chat.has("chat.changes")[-1]["data"]["files"] >= 40, "改动都算进来了", 60)
        return chat.id

    def streaming(self):
        """一段短一些的对话，用来看它一边写一边显示。"""
        t = self.part("team")
        chat = self.ctx.run(self.api("POST", "/api/start", {"who": {"employee": t.member("m2")}, "text": "开始"})["id"])
        self.lib.wait(lambda: self.replied(chat.id, "开始"), "对话开始", 60)
        self.talked(chat, 12)
        return chat.id

    def crowd(self):
        """四十个项目，里面一共一百二十个对话，一半在第一个项目里，有几个在等用户。"""
        t = self.part("team")
        who, projects = {"employee": t.member("m1")}, []
        for n in range(40):
            path = self.lib.git_repo(self.ctx.path("crowd", f"p{n:02d}"), {"README.md": f"# 项目 {n}\n"})
            # 有没提交的东西，对话就在副本里干活；替身 Agent 靠这个认出自己在对话里。
            write(f"{path}/notes.md", "写到一半\n")
            projects.append(self.api("POST", "/api/setup/projects", {"name": f"项目 {n:02d} 的名字", "path": path, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"])

        def one(n):
            said = f"第 {n} 个对话，把导出的列名改成中文" + ("，[ask-once]" if n % 30 == 0 else "")
            return self.api("POST", "/api/start", {"who": who, "project": projects[0 if n % 2 else n // 2 % 40], "text": said}, timeout=60)["id"]
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            chats = list(pool.map(one, range(120)))
        for n, chat in enumerate(chats):
            if n % 30:
                self.lib.wait(lambda chat=chat, n=n: self.replied(chat, f"第 {n} 个对话"), f"第 {n} 个对话回复了", 120)
        return projects[0]

    def kept_busy(self):
        """一个项目，攒了八十条记忆、二十个值班。"""
        # 自己的团队：这个任务要做完，做着的会在侧栏上一直动。
        t = self.ctx.team("notes", members=("m1",))
        project, run = t.project["id"], t.run("整理记忆")
        lead = run.lead()
        for n in range(80):
            said, refused = lead.call("remember", {"kind": ("howto", "pitfall", "fact", "preference")[n % 4], "title": f"第 {n} 条：导出时先按天分页", "hook": f"第 {n} 种情况要先看时间范围",
                                                   "body": "每页 500 行，出错时返回 413，写明上限和建议的时间范围。" * 3})
            if refused:
                raise self.lib.Failure(f"记忆没有写上：{said}")
        run.finish()
        # 值班由项目主控来做，要先有 Agent。
        t.project_hub()
        for n in range(20):
            self.api("POST", f"/api/projects/{project}/loops", {"name": f"第 {n} 个值班", "prompt": "看看有什么新 issue，能修的直接修，修不了的写明卡在哪。" * 2, "schedule": {"cron": f"{n} 9 * * *"}, "wakeNow": False})
        return project

    def calling(self):
        """一个对话，一轮里跑了六百条命令。"""
        t = self.part("team")
        chat = self.ctx.run(self.api("POST", "/api/start", {"who": {"employee": t.member("m2")}, "text": "开始"})["id"])
        self.lib.wait(lambda: self.replied(chat.id, "开始"), "对话开始", 60)
        t.fake.remove("chat-go")
        chat.act("message", member="lead", text="[calls:600] 跑很多命令")
        self.lib.wait(lambda: any("part600" in json.dumps(e["data"]) for e in chat.events()), "六百条命令", 60)
        t.fake.touch("chat-go")
        self.lib.wait(lambda: self.replied(chat.id, "[calls:600]"), "这一轮做完", 60)
        return chat.id

    def many_calls(self):
        """那一轮在页面上是哪一行。"""
        chat = self.part("calling")
        rows = self.api("GET", f"{self.ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]["rows"]
        return [r for r in rows if r.get("kind") == "head"][-1]["id"]

    def steward_work(self):
        """管家用了几个月：跟进、wiki 页面、一段长对话。"""
        self.part("steward")

        def call(tool, args):
            return f"call {tool} {json.dumps(args, ensure_ascii=False)}"

        def ask(*lines):
            self.lib.ask_steward(self.api, "\n".join(lines))
        for n in range(4):
            ask(*(call("add_follow_up", {"text": f"第 {n * 20 + i} 条：周五前把第三季度营收报表发给王总，附上和上季度的对比"}) for i in range(20)))
        for n in range(4):
            ask(*(call("edit_page", {"page": f"项目 {n * 10 + i}", "kind": "project", "summary": "在做导出功能的改版，本月上线", "add": [
                {"section": "现状", "text": f"第 {k} 条：接口按天分页，每页 500 行，出错时返回 413"} for k in range(12)]}) for i in range(10)))
        for n in range(20):
            ask(f"第 {n} 个问题：这周有什么要我定的？\n\n" + REPLY.format(n=n))

    def run_page(self):
        """一个团队的任务，做完了十二个子任务。"""
        t = self.part("team")
        run = t.run("把导出做成流式的")
        run.orchestrate(*({"id": f"S{n}", "title": f"第 {n} 步：导出改成分页", "description": "改 billing/export.py，金额按两位小数输出，时区统一用 UTC。" * 4,
                           "member": t.member("m1" if n % 2 else "m2"), "accept": ["测试通过", "列名不变"]} for n in range(12)))
        self.lib.wait(lambda: len({e["subtask"] for e in run.has("subtask.succeeded")}) >= 12, "十二个子任务都做完", 180)
        return run.id

    def document(self):
        path = self.ctx.path("papers") + os.sep + "report.md"
        write(path, "# 报告\n\n" + "\n\n".join(REPLY.format(n=n) for n in range(40)))
        return path

    # ---- 应用 ----

    def open(self, env=None):
        """新开的应用，和它启动花了多少。"""
        self.shut()
        self.count += 1
        at = os.path.join(self.report, f"app-{self.count}")
        more = {"JANUS_SERVER_BIN": self.a.server, "JANUS_HOST_HOME": self.ctx.host_home} if WINDOWS else {"JANUS_E2E_VISIBLE": "1"}
        self.app = self.App(self.a.app, self.ctx.home, self.ctx.addr, at, os.path.join(self.report, "app.log"), env={"JANUS_COMPUTER_USE_URL": "file:///nonexistent/", **more, **(env or {})})
        started = os.path.join(at, "started.json")
        self.lib.wait(lambda: os.path.exists(started) or self.app.proc.poll() is not None, "应用启动完", 90, every=0.02)
        self.app.ready()
        self.unknown = 0
        if WINDOWS:
            forward(self.app.proc.pid)
        self.app.do("size 1280x860", *(["front"] if WINDOWS else []))
        with open(started, encoding="utf-8") as f:
            said = json.load(f)
        return {"ready": said["ready"], "process": said["process"]}

    def shut(self, asked=False):
        """关掉应用。`asked` 是让它自己退：被强行结束的来不及写完采样。"""
        if not self.app:
            return
        if asked and WINDOWS:
            self.app.hand("quit")
            self.app.proc.wait(60)
        self.app.quit()
        shutil.rmtree(self.app.dir, ignore_errors=True)
        self.app = None

    def told(self, text):
        return re.sub(r"\{(\w+)\}", lambda m: str(self.part(m[1])), text)

    def prepare(self, scene):
        # 连着的命令一次交给应用：问一次话就要半秒。
        for alone, commands in itertools.groupby(scene.before, lambda c: c == "say" or c.startswith("wait ")):
            commands = list(commands)
            if not alone:
                self.checked(self.app.do(*map(self.told, commands), timeout=90), "；".join(commands))
                continue
            for command in commands:
                if command == "say":
                    self.ctx.run(self.part("streaming")).act("message", member="lead", text="接着写\n[stream]")
                else:
                    time.sleep(float(command.split()[1]))

    def checked(self, state, what, then=None):
        # 应用把做不了的都记着，只看新的。
        unknown = state.get("unknown") or []
        new, self.unknown = unknown[self.unknown:], len(unknown)
        if new:
            raise self.lib.Failure(f"{what}：{str(new)[:600]}")
        for key, want in (then or {}).items():
            got = (state.get("run") or {}).get("panel") is not None if key == "panel" else state.get(key)
            if got != (self.told(want) if isinstance(want, str) else want):
                raise self.lib.Failure(f"{what} 没有发生：{key} 是 {got}")

    def smooth(self, *hows, then=None):
        """依次量 `hows`，都做完才回话：一次问一件，问话本身就要半秒。返回应用对每一件说的。"""
        state = self.app.do(*(f"smooth measured-{n} {self.told(how)}" for n, how in enumerate(hows)), timeout=90)
        self.checked(state, hows[-1], then)
        every = []
        for n, how in enumerate(hows):
            out = os.path.join(self.app.dir, f"measured-{n}.json")
            with open(out, encoding="utf-8") as f:
                every.append(json.load(f))
            os.remove(out)
            if "missing" in every[-1]:
                raise self.lib.Failure(f"{how}：{every[-1]['missing']}")
        return every

    def once(self, scene):
        """量一遍：{场景名: 应用说的}。"""
        if not scene.back:
            # 打字几秒就做完，同样连做几遍取最少的。
            every = self.smooth(*(scene.how,) * scene.repeats, then=scene.then)
            return {scene.name: min(every, key=lambda said: said.get("cpu", 0))}
        # 第一次打开做的是以后不用再做的事，不算；也在这时看它真的打开、真的关上了。
        self.smooth(scene.how, then=scene.then)
        self.smooth(scene.back, then=scene.undone)
        every = self.smooth(*(scene.how, scene.back) * 3, then=scene.undone)
        # 花掉的取几次里最少的，是没被别的事打断的那次。最长卡住取中间的：两件事有时连着做、有时分开做，最少的那次只是碰巧分开了。
        return {name: {k: (statistics.median if k == "longest" else min)(one[k] for one in every[at::2]) for k, x in every[at].items() if isinstance(x, (int, float))} for at, name in enumerate(scene.names)}

    def calm(self, measure):
        """量一遍；处理器被别的任务抢走太多就再来，几遍里留下最不受打扰的。`measure` 返回（量到的，真正开始的时刻）。"""
        kept_ = None
        for _ in range(TRIES):
            got, began = measure()
            robbed = self.meter.robbed(began, time.time())
            if kept_ is None or robbed is not None and robbed < kept_[0]:
                kept_ = robbed, got
            if robbed is None or robbed <= CALM:
                break
        robbed, got = kept_
        for said in got.values():
            if isinstance(said, dict):
                said["robbed"] = robbed
        return got

    def round(self, names):
        """开一次应用，把 `names` 里的都量一遍：{"metrics": {场景: {指标: 数}}, "seen": {场景: 全部}, "failed": {场景: 为什么}}。"""
        got, seen, failed = {}, {}, {}
        try:
            began = time.time()
            started = self.calm(lambda: ({START: self.open()}, began))[START] if START in names else self.open()
        except Exception as e:  # noqa: BLE001
            return {"metrics": {}, "seen": {}, "failed": {name: f"应用没有启动：{e}"[:600] for name in names}}
        # 第一次是空开。
        used, tell = False, self.count == 2
        if START in names:
            got[START], seen[START] = {k: started[k] for k in ("ready", "process")}, started
        for scene in scenes():
            if not set(scene.names) & set(names):
                continue
            t = time.time()
            try:
                def once(scene=scene):
                    nonlocal used
                    if scene.fresh and used:
                        self.open()
                    used = True
                    self.prepare(scene)
                    began = time.time()
                    return self.once(scene), began
                for name, said in self.calm(once).items():
                    if name in names:
                        got[name], seen[name] = kept(scene.how, said), said
            except Exception as e:  # noqa: BLE001
                # 一个场景做不了不耽误别的，原因写进报告。
                why = str(e) or traceback.format_exc()
                for name in set(scene.names) & set(names):
                    failed[name] = why[:600]
                if self.app.proc.poll() is not None:
                    self.open()
                else:
                    self.picture(scene.name)
            if tell:
                self.lib.say(f"  {scene.name}（{time.time() - t:.1f} 秒）")
        self.shut()
        return {"metrics": got, "seen": seen, "failed": failed}

    def picture(self, name):
        """没做成时页面是什么样，和日志放在一起。"""
        with contextlib.suppress(Exception):
            self.app.do("shot failed", timeout=30)
            shutil.copy(self.app.picture("failed"), os.path.join(self.report, f"{name}.png"))

    def sample(self, name, into, times=5):
        """把 `name` 连做几遍，同时采样：{"file": 栈在哪, "times": 做了几遍, "between": 采样里的哪一段}。"""
        scene = next(s for s in scenes() if name in s.names)
        file = os.path.join(into, f"{name}-{self.a.version}" + (".nettrace" if WINDOWS else ".txt"))
        if WINDOWS:
            import stacks
            self.open({**stacks.WINDOWS, "DOTNET_EventPipeOutputPath": file})
        else:
            self.open()
        self.prepare(scene)
        self.once(scene)
        began = time.perf_counter_ns()
        if not WINDOWS:
            # 虚拟机里的测试账户不能看别的进程的栈，要管理员。
            sampler = subprocess.Popen(["sudo", "-n", "sample", str(self.app.proc.pid), "600", "1", "-file", file], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            time.sleep(1)
        if scene.back:
            self.smooth(*(scene.how, scene.back) * times)
        else:
            for _ in range(times):
                if scene.how.startswith("watch"):
                    self.prepare(scene)
                self.once(scene)
        between = [began, time.perf_counter_ns()]
        if not WINDOWS:
            # 停下来它才写。
            subprocess.run(["sudo", "-n", "pkill", "-INT", "-x", "sample"], capture_output=True)
            sampler.wait(60)
        self.shut(asked=True)
        if not os.path.exists(file):
            raise self.lib.Failure(f"没有采到 {name} 的栈{'' if WINDOWS else '：' + sampler.stderr.read()[-300:]}")
        return {"file": file, "times": times * (1 if scene.back else scene.repeats), "between": between, "both": scene.names}


def forward(pid):
    """把这个进程的窗口放到前面。上一个应用收到过输入以后，Windows 不让新开的自己到前面来；刚送过输入的进程可以，所以先送一个什么也不做的。"""
    from ctypes import wintypes
    user, found = ctypes.windll.user32, []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(window, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(wintypes.HWND(window), ctypes.byref(owner))
        if owner.value == pid and user.IsWindowVisible(wintypes.HWND(window)):
            found.append(window)
        return True
    user.EnumWindows(each, 0)
    for window in found[:1]:
        # INPUT 在 64 位上 40 字节；全是 0 就是不动的鼠标。
        user.SendInput(1, ctypes.create_string_buffer(40), 40)
        user.SetForegroundWindow(wintypes.HWND(window))


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def main():
    p = argparse.ArgumentParser()
    for name in ("version", "repo", "server", "app", "out"):
        p.add_argument("--" + name, required=True)
    a = p.parse_args()
    sys.path[:0] = [os.path.join(a.repo, *at) for at in (*((("frontend", "windows", "e2e"),) if WINDOWS else ()), ("frontend", "macos", "e2e"), ("backend", "e2e"))] + [HERE]
    # 结果走真的标准输出，别的话走标准错误。
    out, sys.stdout = sys.stdout, sys.stderr
    side = Side(a)
    try:
        for line in sys.stdin:
            asked = json.loads(line)
            try:
                if asked["do"] == "fill":
                    for part in asked["parts"]:
                        with contextlib.suppress(side.lib.Failure):
                            side.part(part)
                    answer = {}
                else:
                    answer = side.round(asked["names"]) if asked["do"] == "round" else side.sample(asked["name"], asked["into"])
            except Exception as e:  # noqa: BLE001
                traceback.print_exc()
                answer = {"error": str(e)[:1000]}
            print("@@" + json.dumps(answer), file=out, flush=True)
    finally:
        side.close()


if __name__ == "__main__":
    main()
