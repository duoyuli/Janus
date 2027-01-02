"""The scenarios of the Windows app. Each starts what it needs in a folder of its own and says in its first line what holds."""

import json
import os
import re
import struct
import subprocess
import sys
import threading
import zlib

import host_windows
import lib
from app import App, drawn
from lib import Fake, Server, free_addr, git_repo, wait

SCENARIOS = {}


def scenario(name, beside=False, menus=False):
    """`beside`: it uses no real key or mouse, no clipboard, nothing else there is one of on a desktop, and does not care whether its window is in front, so others
    run at the same time. The app refuses such a scenario the real keys and mouse (`Hand`). `menus`: it does, and opens menus or what else a click beside it closes. Windows
    closes those as another window comes in front, so none may open meanwhile: it runs with others of its kind, which all open their one window before any goes on."""
    def add(fn):
        fn.beside, fn.menus = beside or menus, menus
        SCENARIOS[name] = fn
        return fn
    return add


class Ctx(lib.Ctx):
    """A scratch Janus home, the service on it and the apps that look at it."""

    def __init__(self, server, app, tmp, shots):
        super().__init__(tmp=tmp, shots=shots, addr=free_addr())
        self.server_binary, self.app_binary = server, app
        # A space and Chinese, as a person's folder may have.
        self.home, self.logs = self.path("janus home 中文"), self.path("logs")
        self.apps, self.server, self.fake, self.employee = [], None, None, None
        self.beside = False
        # Set once its window is open; `among` has those of all that run with it and open menus, its own too.
        self.opened, self.among = threading.Event(), []
        stand_in(self.home)

    def hire(self):
        """小周, a digital employee on the scripted agent (`fake`): someone to give work to. The projects' work goes to that agent itself."""
        self.fake = Fake(self.path("fake"))
        agent = self.api("POST", "/api/setup/agents", {"id": "claude-e2e", "name": "Claude Code", "kind": "claude", "auth": "apikey",
                                                       "envText": f"FAKE_DIR={self.fake.dir}\nexport ANTHROPIC_AUTH_TOKEN=e2e-token"})
        self.employee = self.api("POST", "/api/setup/employees", {"id": "zhou", "name": "小周", "duty": "记账", "agent": agent["id"]})["id"]

    def checked(self):
        """The scripted agent passed its check: work can be given to 小周."""
        self.api("POST", "/api/agents/claude-e2e/check")
        wait(lambda: self.api("GET", "/api/setup")["agents"][0]["phase"] == "ok", "Agent 检查通过", 90)

    def project_hub(self, agent="claude-e2e"):
        """项目主控 on the scripted agent, so that it can take the projects' work; or on none."""
        now = next(e for e in self.api("GET", "/api/setup")["employees"] if e["id"] == "project-hub")
        self.api("POST", "/api/setup/employees", {k: v for k, v in now.items() if k != "seedUpdates"} | {"agent": agent})

    def project(self, id_, folder, name=None):
        return self.api("POST", "/api/setup/projects", {"id": id_, "name": name or folder, "path": git_repo(self.path(folder)), "who": {"agent": "claude-e2e"}})

    def serve(self, **env):
        """The service, started by the test: the app finds it running. `env` is for the first start and those after it."""
        self.server = self.server or Server(self.server_binary, self.home, os.path.join(self.logs, "service.log"), self.addr,
                                            host_home=self.path("host"), env=env)
        self.server.start()

    def open(self, size="1100x720", env=None, **settings):
        """The app; without `serve` it starts the service itself. `size` is what its window is made, None to leave it as it opens."""
        if self.among and self.opened.is_set():
            raise lib.Failure("它和别的场景同时跑，都开着菜单：再开一个窗口会收起别人的菜单，去掉这个场景的 menus")
        n = len(self.apps) + 1
        # A test's app is one run from source, so it takes the service this names.
        app = App(self.app_binary, self.home, self.addr, os.path.join(self.tmp, f"snapshots-{n}"), os.path.join(self.logs, f"app-{n}.log"),
                  env={"JANUS_SERVER_BIN": self.server_binary, "JANUS_HOST_HOME": self.path("host"), "JANUS_COMPUTER_USE_URL": "file:///nonexistent/",
                       **({"JANUS_SNAPSHOT_BESIDE": "1"} if self.beside else {}), **(env or {})},
                  settings=settings)
        self.apps.append(app)
        app.do(*([f"size {size}"] if size else []), timeout=120)
        self.opened.set()
        for other in self.among:
            other.wait()
        return app

    def holder(self):
        """The process id of the service that holds the home."""
        with open(os.path.join(self.home, "janus.pid"), encoding="utf-8") as f:
            return int(f.read())

    def close(self):
        for app in self.apps:
            app.quit()
            app.collect_shots(self.shots)
        if self.server:
            self.server.stop()
        noted = os.path.join(self.home, "logs", "app.log")
        if os.path.exists(noted):
            os.replace(noted, os.path.join(self.logs, "app-errors.log"))


def stand_in(home):
    """The scripted agent in the place of Claude Code's and Codex's runtimes (`lib.stand_in_runtimes` is the same for the Mac): the service starts it as it
    starts the real one."""
    for name, package in lib.RUNTIME_PACKAGES.items():
        stand_in_runtime(home, name, package)


def stand_in_runtime(home, name, package, number=lib.STAND_IN_VERSION):
    """The one of runtime `name`, as its version `number`: the very one Janus fixes, for those in `lib.FIXED_RUNTIMES`."""
    runtime = os.path.join(home, "cache", "runtimes", name)
    version = os.path.join(runtime, number)
    at = os.path.join(version, "node_modules", *package.split("/"))
    os.makedirs(at)
    for path, text in ((os.path.join(at, "package.json"), json.dumps({"name": package, "version": number, "bin": {package.split("/")[-1]: "shim.js"}})),
                       (os.path.join(at, "shim.js"), lib.stand_in_shim(sys.executable)),
                       (os.path.join(version, ".janus-runtime.json"),
                        json.dumps({"id": name, "version": number, "ref": number, "package": package, "installedAt": 1}))):
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
    import _winapi  # Windows alone has it.
    _winapi.CreateJunction(version, os.path.join(runtime, "current"))


def runs(pid):
    listed = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True, errors="replace").stdout
    return f'"{pid}"' in listed


def names(state):
    return [p["name"] for p in state["sidebar"]["projects"]]


def leave(app, *first):
    """Quit it as the person does, right after `first`, and what it exited with, 0: anything else is a crash as it left. It answers nothing after that, so `do` would
    wait in vain. It asks first about work still going: yes."""
    app.hand("answer yes", *first, "quit")
    try:
        code = wait(lambda: [app.proc.poll()] if app.proc.poll() is not None else None, "应用退出", 30)[0]
    except lib.Failure as late:
        st = app.do()
        raise lib.Failure(f"{late}；它还在回应，问了 {st['asked']}，没做成的命令 {st['unknown']}") from late
    if code:
        raise lib.Failure(f"应用退出时崩溃了，退出码 {code:#x}")
    return code


def fits(app, c, what):
    """No words and no button of the page in front reach over its edge, in a window wider than the page's column, in a usual one and in the smallest."""
    for size in ("1440x900", "1280x800", "1024x768"):
        over = app.do(f"size {size}")["beyond"]
        c(not over, f"{what}在 {size} 的窗口里没有被切掉的字和按钮" + (f"（切掉了 {over[:8]}）" if over else ""))
    app.do("size 1100x720")


@scenario("service", beside=True)
def service(ctx, c):
    """应用自己启动服务；服务意外退出时说明原因，点「重试」恢复；退出应用时服务一起停下"""
    app = ctx.open()
    st = app.ready()
    c(st["owned"] and st["backend"] == "ready", "没有服务在运行时，应用自己启动了一个")
    first = ctx.holder()
    ctx.hire()
    project = ctx.project("ledger", "账本")
    # The sidebar and the projects set up are two reads: made in between, it is in one a moment before the other.
    st = app.until(lambda s: names(s) == ["账本"] and s["projects"], "别的客户端建的项目出现在侧栏和设置里", show=lambda s: (names(s), s["projects"]))
    c([p["id"] for p in st["projects"]] == [project["id"]], "别的客户端建的项目不用刷新就出现在侧栏")

    subprocess.run(["taskkill", "/F", "/PID", str(first)], capture_output=True, check=True)
    st = app.until(lambda s: s["backend"] == "failed", "应用说服务退出了")
    c("Janus 服务退出了" in st["problem"]["title"] and st["problem"]["fix"], f"服务意外退出时写明原因和怎么办（{st['problem']['title']}：{st['problem']['fix']}）")
    st = app.do("shot service-ended")
    c(st["detail"] and st["detail"]["scrolls"] > 0 and st["detail"]["below"] < 2, f"日志停在最后一行，那里写着原因（{st['detail']}）")
    c(drawn(app.picture("service-ended")), "启动页（service-ended.png）")
    app.do("click 重试")
    app.ready("点「重试」后重新连上")
    app.until(lambda s: names(s) == ["账本"], "项目还在", show=names)
    second = ctx.holder()
    c(second != first, "点「重试」启动了新的服务，项目还在")

    code = leave(app)
    c(code == 0 and wait(lambda: not runs(second), "服务停下", 15), f"退出应用（退出码 {code}），它启动的服务也停下了")


@scenario("window")
def window(ctx, c):
    """主窗口：连上已经在运行的服务，侧栏和服务一致，前进后退、折叠和分组，断开后自己连上并补上错过的变化，深浅色，英文；退出时不停别人启动的服务"""
    ctx.serve()
    ctx.hire()
    ctx.project("ledger", "账本")
    ctx.project("site", "官网")
    app = ctx.open()
    app.ready()
    # The sidebar calls the steward by its name, once it has read it.
    steward = ctx.api("GET", "/api/steward?lang=zh")["name"]
    st = app.until(lambda s: s["steward"] and steward in s["clickable"], f"侧栏写着管家的名字（{steward}）", show=lambda s: s["clickable"])
    served = [p["name"] for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"]]
    c(not st["owned"] and names(st) == served and sorted(served) == ["官网", "账本"], f"用已经在运行的服务，侧栏的项目和它一致（{names(st)}）")
    c(st["screen"] == "start" and {"新建", "收件箱", steward, "设置", "账本", "官网", "在账本里新建"} <= set(st["clickable"]), "打开就是「新建」，侧栏的每一项都有名字，能用键盘和读屏软件操作")
    app.do("appearance light", "shot window-light", "shot-frame window-frame")
    c(drawn(app.picture("window-light")) and drawn(app.picture("window-frame")), "浅色（window-light.png），连同标题栏（window-frame.png）")

    c(host_windows.has_icon(app.proc.pid, "Janus"), "窗口有 Janus 的图标，任务栏的预览和切换窗口时看得到")

    st = app.do("click 账本", "click 收件箱", "back")
    c(st["screen"] == "project:ledger" and st["history"]["forward"] == ["inbox"], "点项目、点收件箱、再后退，回到项目")
    st = app.do("forward", "click 折叠账本", "sidebar group state")
    c(st["screen"] == "inbox" and st["sidebar"]["folded"] == ["ledger"] and st["sidebar"]["grouping"] == "state", "前进回到收件箱，项目折起，侧栏改为按状态分组")
    app.do("sidebar group project")

    ctx.server.stop()
    app.until(lambda s: not s["connected"], "应用知道服务断开了")
    app.do("shot window-lost")
    ctx.serve()
    ctx.project("notes", "笔记")
    st = app.until(lambda s: s["connected"] and "笔记" in names(s), "重新连上，补上错过的项目")
    c(not st["problems"], "服务重启后自己连上，错过的项目补上了，没有留下出错提示")

    app.do("appearance dark", "shot window-dark")
    c(drawn(app.picture("window-dark")), "深色（window-dark.png）")
    st = app.do()
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")
    scale, room = st["place"]["scale"], st["room"]

    leave(app)
    c(ctx.api("GET", "/api/meta")["home"], "退出应用后，不是它启动的服务继续运行")

    # In the screen's own pixels. At 200% the least the window can be may be all of a small screen.
    width, height = min(round(740 * scale), room["width"]), min(round(485 * scale), room["height"])
    left = {"x": min(60, room["width"] - width), "y": min(10, room["height"] - height), "width": width, "height": height, "scale": scale, "filled": False}
    app = ctx.open(size=None, **{"janus.window": left})
    at = app.ready("再打开一次")["place"]
    c(at == left, f"窗口回到上次关上时的位置和大小（{at}）")
    app.do("size 800x490")
    kept = app.until(lambda s: s["kept"] and s["kept"]["width"] != left["width"], "记下新的大小", show=lambda s: s["kept"])
    c(kept["kept"] == kept["place"], f"改了大小就记下来（{kept['kept']}）")
    leave(app, "size 760x500")
    kept = host_windows.kept_settings(ctx.home, app.suite)["janus.window"]
    c(0 <= kept["width"] - 760 * scale < 40 * scale and 0 <= kept["height"] - 500 * scale < 60 * scale, f"改完大小马上退出，也记下来（{kept}）")
    app = ctx.open(size=None)
    at, (x, y, right, bottom) = app.ready("第一次打开")["place"], host_windows.free_screen()
    c(x <= at["x"] and y <= at["y"] and at["x"] + at["width"] <= right and at["y"] + at["height"] <= bottom, f"第一次打开时整个窗口都在屏幕里，没有压着任务栏（{at}，能用的是 {x, y, right, bottom}）")
    leave(app)
    app = ctx.open(size=None, **{"janus.window": {**left, "x": -9000, "filled": True}})
    at = app.ready("上次在一块已经拔掉的屏幕上，而且最大化")["place"]
    c(at["filled"] and at["x"] > -100, f"在现有的屏幕上最大化（{at}）")
    leave(app)

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    steward = ctx.api("GET", "/api/steward?lang=en")["name"]
    st = app.until(lambda s: s["steward"] and steward in s["clickable"], f"英文的侧栏写着管家的名字（{steward}）", show=lambda s: s["clickable"])
    c({"New", "Inbox", steward, "Settings"} <= set(st["clickable"]) and st["language"] == "en", f"英文界面（{st['clickable'][:6]}）")
    app.do("shot window-english")
    c(drawn(app.picture("window-english")), "英文（window-english.png）")
    # What the person named stays as they wrote it, and the title of a consolidation as it was stored.
    said = [t for t in app.do()["texts"] if re.search("[\u4e00-\u9fff]", re.sub("笔记|官网|账本|小周|整理项目记忆", "", t))]
    c(not said, f"除了用户起的名字，页面上没有中文（{said}）")


def dark(path):
    """How many pixels of the list on the left are almost black: its words are few, and the frame round what the keyboard is on adds hundreds."""
    with open(path, "rb") as f:
        data, at, packed = f.read(), 8, b""
    while at < len(data):
        size, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + size]
        if kind == b"IHDR":
            width, height, _, colour = struct.unpack(">IIBB", body[:10])
        elif kind == b"IDAT":
            packed += body
        at += size + 12
    deep = {2: 3, 6: 4}[colour]
    rows, above, count = zlib.decompress(packed), bytearray(width * deep), 0
    for y in range(height):
        start = y * (width * deep + 1)
        how, row = rows[start], bytearray(rows[start + 1:start + 1 + width * deep])
        for i in range(len(row)):
            left, up, corner = row[i - deep] if i >= deep else 0, above[i], above[i - deep] if i >= deep else 0
            guess = left + up - corner
            near = min((abs(guess - left), 0, left), (abs(guess - up), 1, up), (abs(guess - corner), 2, corner))[2]
            row[i] = (row[i] + (0, left, up, (left + up) // 2, near)[how]) & 255
        # Off the window's edge, where the screen behind it is black.
        count += sum(max(row[x * deep:x * deep + 3]) < 50 for x in range(20, 240)) if 60 < y < height - 20 else 0
        above = row
    return count


@scenario("settings")
def settings(ctx, c):
    """设置：占满窗口，左侧分类切换页面，回到打开它之前的页面，下次打开还在上次的分类"""
    ctx.serve()
    ctx.hire()
    ctx.project("ledger", "账本")
    app = ctx.open()
    app.ready()
    st = app.do("open project:ledger", "click 设置", "shot settings")
    kinds = {"通用", "权限", "Agent", "团队", "管家", "资源库", "用量"}
    c(st["settings"] and st["settingsTab"] == "general" and kinds <= set(st["clickable"]) and "账本" not in st["clickable"], "设置占满窗口，左侧是七个分类，侧栏让开")
    c("关于" not in st["texts"], "没有「关于」，它的内容在通用里")
    c({"应用", "谁来做", "共用"} <= set(st["texts"]), "分类按「应用」「谁来做」「共用」分组")
    c(drawn(app.picture("settings")), "设置（settings.png）")
    app.do("appearance light", "mouse 用量", "shot-frame settings-by-mouse", "mouse 权限", "key tab", "key shift-tab", "shot-frame settings-by-keyboard")
    by_mouse, by_keyboard = dark(app.picture("settings-by-mouse")), dark(app.picture("settings-by-keyboard"))
    c(by_keyboard > by_mouse + 400, f"用鼠标点分类没有焦点框，用键盘时有（深色像素 {by_mouse}、{by_keyboard}；settings-by-mouse.png、settings-by-keyboard.png）")
    st = app.do("click 用量", "back")
    c(not st["settings"] and st["screen"] == "project:ledger", "返回回到打开设置之前的页面")
    st = app.do("open settings")
    c(st["settingsTab"] == "usage", "再打开设置，还在上次的分类")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")


def field(state, name):
    """What is written in the field called `name`."""
    return next(f["text"] for f in state["fields"] if f["name"] == name)


def tab_to(app, name, key="tab"):
    """Go to the control called `name` with the Tab key, as a person without a mouse does."""
    went = []
    for _ in range(40):
        st = app.do(f"key {key}")
        if st["focused"] == name:
            return st
        went.append(st["focused"])
    raise lib.Failure(f"按 {key} 到不了「{name}」，经过 {went}")


def left_to_person(run, *subtasks):
    """The approvals `subtasks` asked for, by subtask, once they are the person's: the lead has each first, and leaves it to them as it reads its board on without an answer."""
    asked = {s: run.wait_event("approval.requested", subtask=s) for s in subtasks}

    lead = run.lead()

    def left():
        # It reads them, is at something else, and reads on. Only a call its agent reports counts as one: the scripted one's are made for it from here.
        lead.call("wait", {"timeout_sec": 1})
        if not any(os.path.exists(os.path.join(run.fake.dir, f"lead-call{x}")) for x in ("", "-end")):
            run.fake.touch("lead-call-end")
            run.fake.touch("lead-call", json.dumps({"kind": "read", "title": "Read README.md", "rawInput": {"path": "README.md"}}))
        lead.call("wait", {"timeout_sec": 1})
        return {e["data"]["key"] for e in asked.values()} <= {e["data"]["key"] for e in run.has("question.returned")}
    wait(left, f"负责人没答，{'、'.join(subtasks)} 的审批交给用户", 60)
    return asked


def served(ctx, kind):
    return {x["id"]: x for x in ctx.api("GET", "/api/setup?lang=zh")[kind]}


def staff(ctx):
    """小周 on an Agent that was checked, 林舟 who can lead, 韩松 beside them, and the team of 林舟 and 韩松."""
    ctx.serve()
    ctx.hire()
    ctx.fake.touch("models")
    ctx.api("POST", "/api/agents/claude-e2e/check")
    wait(lambda: served(ctx, "agents")["claude-e2e"]["phase"] == "ok", "Agent 检查通过", 90)
    for id_, fields in {"lin": {"name": "林舟", "duty": "写后端代码", "lead": True, "group": "研发"}, "han": {"name": "韩松", "duty": "审查变更", "group": "研发"}}.items():
        ctx.api("POST", "/api/setup/employees", {"id": id_, "agent": "claude-e2e", **fields})
    lin = {"employee": "lin"}
    ctx.api("POST", "/api/setup/presets", {"id": "duo", "name": "两人组", "lead": lin, "seats": [lin, {"employee": "han"}]})


@scenario("presets")
def presets(ctx, c):
    """团队预设：打开选人列表，按分组列出、没有「对话」那组，整组加进来再去掉，搜索，用键盘选中，加进队伍、换负责人、开分身，存下来和服务端一致；删除前先问"""
    staff(ctx)
    app = ctx.open()
    app.ready()
    st = app.do("appearance light", "open settings:employees", "click 团队预设 1", "shot presets")
    c("两人组" in st["clickable"] and "还没有这一页" not in " ".join(st["texts"]), "团队预设列出已有的一支队伍（presets.png）")
    st = app.do("click 新建预设", "shot preset-new")
    c(st["sheet"] == "preset" and field(st, "名字") == "", "新建预设的面板打开，名字空着（preset-new.png）")

    st = app.do("fill 名字 发布小队", "click 选人", "shot-frame people-list")
    people = served(ctx, "employees")
    groups = ctx.api("GET", "/api/setup?lang=zh")["employeeGroups"]
    fixed = {people[e]["name"] for g in groups if g["fixed"] for e in g["employees"]}
    offered = [e["name"] for e in people.values() if not e.get("archived") and e["name"] not in fixed]
    unbound = [e["name"] for e in people.values() if not e.get("agent") and e["name"] not in fixed]
    c("Claude Code" in st["clickable"] and set(unbound) & set(st["texts"]) and "还没有绑定 Agent" in st["texts"] and not set(unbound) & set(st["clickable"]), f"选人列表里有 Agent 和数字员工，没绑 Agent 的写明原因、不能选（people-list.png，共 {len(offered)} 位）")
    c(st["focused"] == "找人", f"列表打开后焦点在搜索框（{st['focused']}）")
    c({"小周", "林舟", "韩松"} <= set(st["clickable"]) and set(offered) <= set(st["texts"]) and not any(b.startswith("其余 ") for b in st["clickable"]), f"直接列出全部 {len(offered)} 位，绑了 Agent 的都能选")
    c(fixed and not fixed & set(st["texts"] + st["clickable"]), f"没有「对话」分组的人（{sorted(fixed)}）")
    titles = [g["title"] for g in groups if g["employees"] and not g["fixed"]]
    # The panel and the page behind it have words of their own: the headings are the last that say so.
    at = [len(st["texts"]) - st["texts"][::-1].index(t) for t in ["Agent", *sorted(titles, key=lambda t: t == "未分组")] if t in st["texts"]]
    c(len(at) == len(titles) + 1 and at == sorted(at), f"Agent 在最前，然后一组一节，未分组在最后（{titles}）")
    c("全选研发" in st["clickable"] and not {"全选未分组", "全选 Agent"} & set(st["clickable"]), "分组能整组选，未分组和 Agent 不能")
    st = app.do("fill 找人 研发", "click 全选研发", "shot-frame people-group")
    c({"移除林舟", "移除韩松", "取消全选研发"} <= set(st["clickable"]) and "移除小周" not in st["clickable"], "搜组名列出整组，「全选」把整组加进来，按钮变成「取消全选」（people-group.png）")
    st = app.do("click 取消全选研发")
    c("全选研发" in st["clickable"] and not {"移除林舟", "移除韩松"} & set(st["clickable"]), "「取消全选」把整组去掉")
    st = app.do("fill 找人 ", "letters 审查", "shot-frame people-search")
    c("韩松" in st["clickable"] and "小周" not in st["clickable"] and "全选研发" not in st["clickable"], "输入「审查」，按职责只剩韩松，不是整组所以没有「全选」（people-search.png）")
    st = app.do("key down")
    c(st["focused"] == "韩松", f"按 ↓ 从搜索框到第一个能选的人（{st['focused']}）")
    st = app.do("key up")
    c(st["focused"].startswith("没有合适的人"), f"再按 ↑ 到排在人上面的招聘顾问（{st['focused']}）")
    app.do("key down")
    st = app.do("key enter", "shot-frame people-picked")
    c("移除韩松" in st["clickable"] and "找人" in [f["name"] for f in st["fields"]], "按回车把韩松加进队伍，列表还开着（people-picked.png）")
    st = app.do("fill 找人 林舟", "click 林舟", "fill 找人 小周", "click 小周", "key escape", "shot preset-crew")
    c(st["sheet"] == "preset" and "找人" not in [f["name"] for f in st["fields"]], "Esc 只关上列表，面板还在（preset-crew.png）")
    c({"移除林舟", "移除韩松", "移除小周"} <= set(st["clickable"]) and "负责人" in st["texts"], "三个人都在队伍里，能当负责人的林舟是负责人")
    tab_to(app, "小周加一个分身")
    st = app.do("key space", "appearance dark", "shot preset-crew-dark")
    c("×2" in st["texts"] and st["focused"] == "小周加一个分身", f"小周开两个分身，焦点还在原来的按钮（{st['focused']}，preset-crew-dark.png）")
    st = app.do("click 加人", "shot-frame people-dark", "key escape")
    app.do("click 保存")
    st = app.until(lambda s: s["sheet"] is None, "面板关上")
    made = next(p for p in served(ctx, "presets").values() if p["name"] == "发布小队")
    seats = {s["employee"]: s.get("clones", 1) for s in made["seats"]}
    c(made["lead"] == {"employee": "lin"} and seats == {"han": 1, "lin": 1, "zhou": 2}, f"服务端存下的队伍和面板里一样（{seats}）")

    st = app.do("click 发布小队的更多操作", "click 删除…")
    c("发布小队" in st["asked"]["title"] and made["id"] in served(ctx, "presets"), f"删除前先问（{st['asked']['title']}），没答应就还在")
    app.do("answer yes", "click 发布小队的更多操作", "click 删除…")
    c(made["id"] not in served(ctx, "presets"), "答应之后删掉了")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")


@scenario("asking")
def asking(ctx, c):
    """确认框开着时窗口的快捷键不起作用：页面不换、侧栏不收、不开别的窗口；用 Esc 答了「取消」以后又能用，用 Tab 和回车能答应"""
    staff(ctx)
    app = ctx.open()
    app.ready()
    app.do("appearance light", "open inbox", "open settings:employees", "click 小周", "answer person")
    # The app reads the setup again before it asks.
    app.do("click 小周的更多操作", "click 删除…")
    st = app.until(lambda s: s["asked"] and s["focused"] == "取消", "确认框出来，键盘在「取消」上", show=lambda s: (s["asked"], s["focused"]))
    app.do("shot-screen asking")
    before = {key: st[key] for key in ("screen", "settings", "settingsTab", "sheet", "sidebar")}
    for key in ("ctrl-n", "ctrl-shift-t", "ctrl-shift-n", "ctrl-b", "alt-left", "ctrl-comma"):
        now = app.do(f"key {key}")
        # The arrows go between the two buttons of a Windows dialog, with Alt held too.
        c({k: now[k] for k in before} == before and now["asked"] and now["focused"] in ("取消", "删除"), f"确认框开着时按 {key}，什么也没变（{ {k: now[k] for k in before if k != 'sidebar'} }，键盘在「{now['focused']}」）")
    st = app.do("key escape", "shot asking-closed")
    c("zhou" in served(ctx, "employees") and st["focused"] != "取消", "Esc 就是取消，人还在")
    st = app.until(lambda s: s["screen"].startswith("start") and not s["settings"], "关上以后 Ctrl+N 又能用", "key ctrl-n", show=lambda s: s["screen"])
    app.do("open settings:employees", "click 小周", "click 小周的更多操作", "click 删除…")
    app.until(lambda s: s["focused"] == "取消", "确认框又出来", show=lambda s: s["focused"])
    tab_to(app, "删除")
    app.do("key enter")
    app.until(lambda s: "小周" not in s["clickable"], "小周从列表里消失")
    c("zhou" not in served(ctx, "employees"), "走到「删除」按回车，才删掉")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    leave(app)


@scenario("employees")
def employees(ctx, c):
    """数字员工：找人和分组，改职责和模型、Ctrl+S 保存，别人同时改的不丢，历史和还原，归档，删除；新建"""
    staff(ctx)
    app = ctx.open()
    app.ready()
    st = app.do("appearance light", "open settings:employees", "click 韩松", "shot employees")
    c({"小周", "林舟", "韩松"} <= set(st["clickable"]) and "研发" in st["texts"] and field(st, "职责") == "审查变更", "列表按分组列出每个人，右边是韩松的职责和指令（employees.png）")
    st = app.until(lambda s: not s["employeeEdit"]["judged"] is None, "服务端看过草稿")
    c("模型" in st["clickable"], "Agent 报出的模型可以选")
    st = app.do("click 模型", "click Deep", "click 推理强度", "shot-frame employee-effort", "click Max", "shot employee-model")
    c({k: st["employeeEdit"]["draft"].get(k) for k in ("model", "effort")} == {"model": "deep", "effort": "max"}, "选了模型，再选它才有的推理强度（employee-effort.png、employee-model.png）")
    app.do("click 放弃")
    # Who does it and what it may do are under the fold: the Tab key goes there, and the page along with it.
    app.do("fill 找人 审查")
    st = tab_to(app, "可以担任负责人")
    app.do("shot employee-form", "appearance dark", "shot employee-form-dark", "appearance light")
    c({"由谁来做", "可以担任负责人"} <= set(st["texts"]), "用 Tab 走到表单最下面：由谁来做、能做什么（employee-form.png、employee-form-dark.png）")
    st = app.do("fill 找人 后端")
    c("林舟" in st["clickable"] and "小周" not in st["clickable"], "按职责找到林舟")

    st = app.do("fill 找人 ", "click 韩松", "fill 职责 审查变更，找反例", "shot employees-unsaved")
    c(st["employeeEdit"]["dirty"] and {"保存", "放弃"} <= set(st["clickable"]) and "没保存" in st["texts"], "改了以后出现保存和放弃，列表里也标出来（employees-unsaved.png）")
    ctx.api("POST", "/api/setup/employees", {**served(ctx, "employees")["han"], "prompt": "先读测试。"})
    st = app.until(lambda s: field(s, "指令") == "先读测试。", "别的客户端改的指令出现在表单里")
    c(field(st, "职责") == "审查变更，找反例", "别的客户端改了指令，这里写了没存的职责还在")
    st = app.do("click 林舟", "click 韩松")
    c(field(st, "职责") == "审查变更，找反例", "去看别人再回来，写了没存的还在")
    app.do("key ctrl-s")
    st = app.until(lambda s: not s["employeeEdit"]["dirty"], "保存好了")
    now = served(ctx, "employees")["han"]
    c((now["duty"], now["prompt"]) == ("审查变更，找反例", "先读测试。"), "Ctrl+S 保存，服务端两处都是新的")

    mine = os.path.join(ctx.tmp, "头像.png")
    with open(mine, "wb") as f:
        f.write(delivering.png(64, 64))
    for _ in range(2):
        app.do("click 换头像")
        app.until(lambda s: "默认头像" in s["clickable"], "列出默认头像")
        app.do("shot-frame employee-faces", "key escape")
    app.do("click 换头像", f"pick-file {mine}", "click 选择图片…")
    st = app.until(lambda s: s["employeeEdit"]["picture"], "选了自己的图片")
    c(not st["problems"] and st["employeeEdit"]["dirty"], "头像打开两次、选图片，都能用，现在的那个圈出来（employee-faces.png）")
    app.do("click 放弃")

    st = app.do("click 历史版本", "shot employee-history")
    versions = ctx.api("GET", "/api/employees/han/history?lang=zh")["versions"]
    c(len(versions) >= 3 and {v["title"] for v in versions} <= set(st["texts"]), f"历史列出 {len(versions)} 个版本（employee-history.png）")
    st = app.do(f"click {versions[-1]['title']}")
    st = app.until(lambda s: "恢复到这一版" in s["clickable"] or None, "打开最早的一版")
    app.do("shot employee-version", "click 恢复到这一版")
    app.until(lambda s: field(s, "职责") == "审查变更", "表单回到最早的职责")
    c(served(ctx, "employees")["han"]["duty"] == "审查变更", "恢复最早的一版，表单和服务端都回去了")

    st = app.do("click 归档")
    c(st["problems"] and served(ctx, "employees")["han"].get("archived") is not True, f"还在预设里的不能归档，写明在哪（{st['problems'][0]['title']}）" if st["problems"] else "还在预设里的不能归档")
    app.do("shot employee-in-use")
    st = app.do("click 小周", "click 归档")
    st = app.until(lambda s: "已归档" in s["texts"], "小周归档")
    c(served(ctx, "employees")["zhou"]["archived"], "没人用的可以归档，列在最后")
    # The app reads the setup again before it asks.
    st = app.until(lambda s: s["asked"], "删除先问", "click 小周的更多操作", "click 删除…")
    c("小周" in st["asked"]["title"] and "zhou" in served(ctx, "employees"), "删除前先问，没答应就还在")
    app.do("answer yes", "click 小周的更多操作", "click 删除…")
    app.until(lambda s: "小周" not in s["clickable"], "小周从列表里消失")
    c("zhou" not in served(ctx, "employees"), "答应之后删掉了")

    st = app.do("appearance dark", "click 新建数字员工", "fill 名字 顾遥", "fill 职责 写文档", "shot employee-new")
    c(st["sheet"] == "employee" and st["employeeEdit"]["draft"]["agent"] == "claude-e2e", "新建的面板，Agent 已经选好能用的（employee-new.png，深色）")
    app.do("click 创建")
    st = app.until(lambda s: s["sheet"] is None and "顾遥" in s["clickable"], "创建好了")
    c(field(st, "名字") == "顾遥", "创建以后页面就在新人这里")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    leave(app)

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    st = app.do("size 1024x768", "appearance light", "open settings:employees", "shot employees-english", "click Team Presets 1", "shot presets-english")
    c("New Team Preset" in " ".join(st["clickable"]) or "Team Presets 1" in st["clickable"], "英文，1024×768（employees-english.png、presets-english.png）")


def library_items(ctx):
    return {i["name"]: i for i in ctx.api("GET", "/api/library?lang=zh")["resources"]}


@scenario("library", beside=True)
def library(ctx, c):
    """资源库：Skill 新建、编辑、从文件夹导入、只读查看；MCP 添加、准备好、编辑，已存的值不出现在界面上、不改就保持原样；粘贴多个；删除前先问；推荐"""
    ctx.serve()
    app = ctx.open()
    app.ready()
    st = app.do("appearance light", "open settings:library", "shot library-empty")
    c({"Skill 0", "MCP 0"} <= set(st["clickable"]) and "还没有 Skill。粘贴一个 GitHub 链接，或者从下面的推荐里挑。" in st["texts"], "空的资源库说清楚从哪开始（library-empty.png）")
    st = app.until(lambda s: "推荐" in s["texts"], "推荐列出来")
    # A space comes before a name only where it does not start in Chinese.
    names = [r["title"] for r in ctx.api("GET", "/api/library/recommended?lang=zh")["skills"]]
    listed = [n for n in names if {f"添加 {n}", f"添加{n}"} & set(st["clickable"])]
    c(len(names) > 6 and listed == names[:6], f"推荐先列 6 个（{listed}）")
    st = app.do("fill GitHub 链接 https://example.com/x", "click 导入")
    st = app.until(lambda s: s["problems"], "说明链接为什么不行")
    c(field(st, "GitHub 链接") == "https://example.com/x", f"不行的链接说明原因，留着给人改（{st['problems'][0]['title']}）")

    # What was said of the link goes first: over a sheet its 「关闭」 is another than the sheet's.
    st = app.do("click 关闭")
    c(not st["problems"], "说明看过可以关掉")
    st = app.do("fill GitHub 链接 ", "click 新建 Skill", "fill 名称 release-notes", "fill 什么时候用 写发布说明时使用", "fill 怎么做 先看提交记录。", "shot skill-new")
    c(st["sheet"] == "skill", "新建 Skill 的面板（skill-new.png）")
    app.do("click 保存")
    st = app.until(lambda s: s["sheet"] is None and "release-notes" in s["clickable"], "Skill 列出来")
    made = library_items(ctx)["release-notes"]
    c(made["description"] == "写发布说明时使用" and "在 Janus 里新建的" in st["texts"], "服务端存下了，列在「在 Janus 里新建的」下面")
    st = app.do("click release-notes", "shot skill-open")
    c(made["usageText"] in st["texts"] and "编辑" in st["clickable"], f"展开看到详情（{made['usageText']}，skill-open.png）")
    st = app.do("click 编辑")
    st = app.until(lambda s: s["sheet"] == "skill", "打开编辑")
    c("先看提交记录。" in field(st, "SKILL.md"), "编辑时是 SKILL.md 全文")
    app.do("shot skill-edit", "close-sheet")

    folder = ctx.path("skills")
    for name, text in {"triage": "分拣 issue 时使用", "review": "审查代码时使用"}.items():
        with open(os.path.join(ctx.path("skills", name), "SKILL.md"), "w", encoding="utf-8") as f:
            f.write(f"---\nname: {name}\ndescription: {text}\n---\n\n# {name}\n\n先读说明。\n")
    app.do(f"pick-folder {folder}", "click 从文件夹导入")
    st = app.until(lambda s: "导入 2 个" in s["clickable"], "列出文件夹里的两个 Skill，都选好了")
    st = app.do("click review", "shot skill-offers")
    c("导入 1 个" in st["clickable"] and "review" not in library_items(ctx), "去掉一个，剩 1 个要导入（skill-offers.png）")
    app.do("click 导入 1 个")
    st = app.until(lambda s: "移除 triage" in s["clickable"], "导入好了")
    c("review" not in library_items(ctx) and library_items(ctx)["triage"]["origin"]["type"] == "folder", "只导入了选中的那个")
    app.do("click triage", "click 查看")
    st = app.until(lambda s: s["sheet"] == "skill-text", "打开只读的 SKILL.md")
    c("先读说明。" in " ".join(st["texts"]) and "保存" not in st["clickable"] and "取消" not in st["clickable"], "从文件夹来的 Skill 只能看，不能改")
    app.do("shot skill-text", "click 关闭")
    app.until(lambda s: s["sheet"] is None, "看完关上")
    st = app.do("fill 搜索 Skill 分拣")
    c("triage" in st["clickable"] and "release-notes" not in st["clickable"], "按描述搜到 triage")
    app.do("fill 搜索 Skill ", "click 移除 triage")
    c("triage" in app.do()["asked"]["title"] and "triage" in library_items(ctx), "删除前先问，没答应就还在")
    app.do("answer yes", "click 移除 triage")
    app.until(lambda s: "移除 triage" not in s["clickable"], "从列表里消失")
    c("triage" not in library_items(ctx), "答应之后删掉了")

    # A server that starts, with a value nobody may see again.
    secret = "e2e-secret-7f3a"
    stand_in_mcp = os.path.abspath(os.path.join(lib.ROOT, "backend", "testdata", "fake_mcp.py"))
    st = app.do("answer no", "click MCP 0", "click 添加服务器")
    app.until(lambda s: s["sheet"] == "mcp", "打开添加服务器")
    st = app.do("fill 名称 probe", f'fill 命令 "{sys.executable}" "{stand_in_mcp}"', "click 加一个", "fill 环境变量 1 TOKEN", f"fill 值 1 {secret}", "shot mcp-new")
    c(field(st, "环境变量 1") == "TOKEN" and secret not in json.dumps(st, ensure_ascii=False), "填好名称、命令和环境变量，值显示成圆点（mcp-new.png）")
    app.do("click 保存")
    app.until(lambda s: s["sheet"] is None and "probe" in s["clickable"], "服务器列出来")
    wait(lambda: (library_items(ctx)["probe"].get("warm") or {}).get("state") == "ready", "服务器准备好", 60)
    probe = library_items(ctx)["probe"]
    app.do("click probe")
    st = app.until(lambda s: probe["warmStatus"]["text"] in s["texts"] and probe["toolsTitle"] in s["clickable"], "不用刷新就看到准备好了")
    st = app.do(f"click {probe['toolsTitle']}", "shot mcp-open")
    c({t["name"] for t in probe["tools"]} <= set(st["texts"]), f"展开看到它的工具（{probe['toolsTitle']}，mcp-open.png）")

    def saved():
        return {v["name"]: v["value"] for v in ctx.api("GET", f"/api/library/mcp/{probe['id']}/draft")["draft"]["vars"]}

    c(saved() == {"TOKEN": secret}, "服务端存下了填的值")
    app.do("click 编辑 probe")
    app.until(lambda s: s["sheet"] == "mcp", "打开编辑")
    st = app.do("fill 什么时候用 测试时用", "shot mcp-edit", "click JSON")
    st = app.until(lambda s: any(f["name"] == "JSON" for f in s["fields"]), "切到 JSON")
    c('"TOKEN"' in field(st, "JSON") and secret not in json.dumps(st, ensure_ascii=False), "表单和 JSON 里都没有已存的值（mcp-edit.png、mcp-json.png）")
    st = app.do("appearance dark", "shot mcp-json", "fill JSON {")
    st = app.until(lambda s: "这不是 MCP 服务器的 JSON" in s["texts"], "说明 JSON 哪里不对")
    c("保存" in st["texts"] and "保存" not in st["clickable"], "JSON 不对时不能保存")
    app.do("shot mcp-bad", "click 表单")
    c(any(f["name"] == "JSON" for f in app.do()["fields"]), "JSON 不对时留在 JSON（mcp-bad.png）")
    app.do("answer yes", "click 取消")
    app.until(lambda s: s["sheet"] is None, "放弃修改")
    app.do("answer no", "click 编辑 probe")
    app.until(lambda s: s["sheet"] == "mcp", "再打开编辑")
    app.do("fill 什么时候用 测试时用", "click 保存")
    app.until(lambda s: s["sheet"] is None, "保存好了")
    c(saved() == {"TOKEN": secret} and library_items(ctx)["probe"]["description"] == "测试时用", "不碰那个值，保存后它保持原样，别的改动存下了")

    app.do("click 添加服务器")
    app.until(lambda s: s["sheet"] == "mcp", "再打开添加")
    app.do("click JSON")
    app.until(lambda s: any(f["name"] == "JSON" for f in s["fields"]), "切到 JSON")
    several = {"mcpServers": {n: {"type": "stdio", "command": sys.executable, "args": [stand_in_mcp]} for n in ("one", "two")}}
    app.do(f"fill JSON {json.dumps(several)}")
    app.until(lambda s: "添加 2 个服务器" in s["clickable"], "认出两个服务器")
    st = app.do("click 表单", "shot mcp-several")
    c("这里有多个服务器，表单一次只能编辑一个" in st["texts"] and "添加 2 个服务器" in st["clickable"], "切到表单时说明为什么不行，仍然能添加（mcp-several.png）")
    app.do("click 添加 2 个服务器")
    app.until(lambda s: s["sheet"] is None, "都添加了")
    c({"one", "two", "probe"} <= set(library_items(ctx)), "一次粘贴两个，都添加了")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    app.do("shot mcp-dark")
    leave(app)

    app = ctx.open(**{"janus.language": "en", "janus.libraryKind": "mcp"})
    app.ready("英文界面连上服务")
    st = app.do("size 1024x768", "appearance light", "open settings:library", "shot library-english")
    c("MCP 3" in st["clickable"] and "Add Server" in st["clickable"], "英文，1024×768，打开就是上次看的 MCP 一页（library-english.png）")


@scenario("proposal", menus=True)
def proposal(ctx, c):
    """招聘顾问提议的数字员工：看指令、改名字、去掉不要的、选 Agent，确认前什么都不保存，关掉再打开还在；提议修改已有的人时写明改了什么、和原来的指令对照"""
    staff(ctx)
    ctx.api("POST", "/api/setup/employees", {**{k: v for k, v in served(ctx, "employees")["recruiter"].items() if k != "seedUpdates"}, "agent": "claude-e2e"})
    ctx.api("POST", "/api/setup/employees", {"id": "han", **{k: v for k, v in served(ctx, "employees")["han"].items() if k != "seedUpdates"}, "prompt": "先读变更，再看测试。"})
    chat = ctx.open_chat("recruiter").id

    def propose(team, text):
        with open(os.path.join(ctx.fake.dir, "team.json"), "w", encoding="ascii") as f:
            json.dump(team, f)
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": f"{text} [team]"})
        return wait(lambda: ctx.api("GET", f"/api/chats/{chat}/proposal?lang=zh"), "招聘顾问交出一批", 60)

    first = propose([{"name": "店铺负责人", "duty": "统筹店铺运营", "group": "电商运营", "lead": True, "instructions": "你负责店铺运营。"},
                     {"name": "文案", "duty": "写商品详情和活动文案", "group": "电商运营", "instructions": "你写文案。"},
                     {"name": "林舟", "duty": "回答买家的问题", "group": "电商运营", "instructions": "你做客服。"}], "开一家网店")
    app = ctx.open()
    app.ready()
    st = app.do("appearance light", f"proposal {chat} {first['proposal']}")
    st = app.until(lambda s: (s["sheet"] or "").startswith("proposal"), "确认的面板打开")
    c({"店铺负责人", "文案", "林舟", "电商运营", "已有同名"} <= set(st["texts"]) and "创建 2 位" in st["clickable"], "按分组列出三位，和已有的人同名的那位没有勾选")
    st = app.do("click 指令「文案」", "shot proposal")
    c("你写文案。" in st["texts"], "展开看到文案的指令（proposal.png）")
    st = app.do("click 修改「店铺负责人」", "fill 名字 店长", "fill 指令 你是店长，负责店铺运营。", "shot proposal-edit")
    c("还原「店长」" in st["clickable"] and "已修改" in st["texts"], "改了名字和指令，标出已修改（proposal-edit.png）")
    c(not any(e["group"] == "电商运营" for e in served(ctx, "employees").values()), "确认之前一个也没有创建")
    app.do("close-sheet")
    st = app.do(f"proposal {chat} {first['proposal']}")
    st = app.until(lambda s: (s["sheet"] or "").startswith("proposal"), "再打开")
    c(field(st, "名字") == "店长", "关掉再打开，改过的还在")
    st = app.do("click 由谁来做", "click 稍后再选", "click 创建文案")
    c("创建 1 位" in st["clickable"], "去掉文案，只剩一位")
    st = app.do("click 创建店长")
    c("创建 0 位" in st["texts"] and "创建 0 位" not in st["clickable"] and (st["sheet"] or "").startswith("proposal"), "一位都不选时不能创建")
    app.do("click 创建店长", "appearance dark", "shot proposal-dark", "click 创建 1 位")
    app.until(lambda s: s["sheet"] is None, "创建好了，面板关上")
    made = [e for e in served(ctx, "employees").values() if e["group"] == "电商运营"]
    c([(e["name"], e["prompt"], e["lead"], e.get("agent") or "") for e in made] == [("店长", "你是店长，负责店铺运营。", True, "")], "只创建了店长，按改过的名字和指令，Agent 稍后再选")

    st = app.do(f"proposal {chat} {first['proposal']}")
    c(st["sheet"] is None and "已经处理过" in (st["toast"] or ""), f"处理过的不能再打开（{st['toast']}）")

    second = propose([{"name": "主播", "duty": "按脚本直播带货", "instructions": "你做直播。"}, {"id": "han", "instructions": "先读测试，再找反例。"}], "再加个主播")
    st = app.do("appearance light", f"proposal {chat} {second['proposal']} 2")
    st = app.until(lambda s: (s["sheet"] or "").startswith("proposal"), "打开第二批，直接在韩松这里改")
    change = second["employees"][1]["change"]["summary"]
    c({"修改已有", change} <= set(st["texts"]) and field(st, "指令") == "先读测试，再找反例。", f"写明是修改已有的人、改了什么（{change}）")
    st = app.do("click 还原「韩松」", "click 指令「韩松」", "shot proposal-change")
    c({"改成", "先读测试，再找反例。", "原来的指令", "先读变更，再看测试。"} <= set(st["texts"]) and "保存 2 位" in st["clickable"], "新指令和原来的指令对照（proposal-change.png）")
    app.do("click 保存 2 位")
    app.until(lambda s: s["sheet"] is None, "保存好了")
    han = served(ctx, "employees")["han"]
    c((han["prompt"], han["duty"], han["agent"]) == ("先读测试，再找反例。", "审查变更", "claude-e2e"), "韩松只改了指令，职责和 Agent 不变")
    c(any(e["name"] == "主播" for e in served(ctx, "employees").values()), "新的人也创建了")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    leave(app)


import delivering  # noqa: E402,F401  What an agent hands over.
import reviewing  # noqa: E402,F401  What the person answers and reviews; it adds its scenarios here.
import talking  # noqa: E402,F401  Starting work and talking about it; it adds its scenarios here.
import dispatching  # noqa: E402,F401  A chat that hands work out.
import subagents  # noqa: E402,F401  The agents an agent hands work to by itself.
import passing  # noqa: E402,F401  What dispatched work asks, on its way to the person.
import starting  # noqa: E402,F401  A team put together on the start page.
import project_hub  # noqa: E402,F401  Straight to a chat with the project hub; the default employees that always stay.
import overview  # noqa: E402,F401  The inbox and the projects; it adds its scenarios here.
import preferences  # noqa: E402,F401  Settings; it adds its scenarios here.
import solos  # noqa: E402,F401  The Loops and the memory; it adds its scenarios here.
import accessible  # noqa: E402,F401  A contrast theme, twice as large, the keyboard alone.
import teaming  # noqa: E402,F401  A team's task.
import stewarding  # noqa: E402,F401  The steward's page and its settings.
import routines  # noqa: E402,F401  What the steward was asked to write from then on.
import wiki  # noqa: E402,F401  The steward's wiki.
import updating  # noqa: E402,F401  The updates, from the page to the end of the app.
import staying  # noqa: E402,F401  The icon by the clock, and the ways the app ends.
import reaching  # noqa: E402,F401  A team's task enlarged, in a contrast theme and by the keyboard alone.
import enduring  # noqa: E402,F401  What comes from others and must not end the app.
