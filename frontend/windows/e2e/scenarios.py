"""The scenarios of the Windows app. Each starts what it needs in a folder of its own and says in its first line what holds."""

import json
import os
import subprocess
import sys

import lib
from app import App, drawn
from lib import Fake, Server, free_addr, git_repo, wait

SCENARIOS = {}


def scenario(name):
    def add(fn):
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
        stand_in(self.home)

    def hire(self):
        """小周, a digital employee on the scripted agent (`fake`): someone the projects' work goes to."""
        self.fake = Fake(self.path("fake"))
        agent = self.api("POST", "/api/setup/agents", {"id": "claude-e2e", "name": "Claude Code", "kind": "claude", "auth": "apikey",
                                                       "envText": f"FAKE_DIR={self.fake.dir}\nexport ANTHROPIC_AUTH_TOKEN=e2e-token"})
        self.employee = self.api("POST", "/api/setup/employees", {"id": "zhou", "name": "小周", "duty": "记账", "agent": agent["id"]})["id"]

    def project(self, id_, name):
        return self.api("POST", "/api/setup/projects", {"id": id_, "name": name, "path": git_repo(self.path(name)), "who": {"employee": self.employee}})

    def serve(self):
        """The service, started by the test: the app finds it running."""
        self.server = self.server or Server(self.server_binary, self.home, os.path.join(self.logs, "service.log"), self.addr,
                                            host_home=self.path("host"))
        self.server.start()

    def open(self, **settings):
        """The app; without `serve` it starts the service itself."""
        n = len(self.apps) + 1
        # A test's app is one run from source, so it takes the service this names.
        app = App(self.app_binary, self.home, self.addr, os.path.join(self.tmp, f"snapshots-{n}"), os.path.join(self.logs, f"app-{n}.log"),
                  env={"JANUS_SERVER_BIN": self.server_binary, "JANUS_HOST_HOME": self.path("host"), "JANUS_COMPUTER_USE_URL": "file:///nonexistent/"},
                  settings=settings)
        self.apps.append(app)
        app.do("size 1100x720", timeout=120)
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
    """The scripted agent in the place of Claude Code's runtime (`lib.stand_in_runtimes` is the same for the Mac): the service starts it as it
    starts the real one."""
    package = lib.RUNTIME_PACKAGES["claude"]
    runtime = os.path.join(home, "cache", "runtimes", "claude")
    version = os.path.join(runtime, lib.STAND_IN_VERSION)
    at = os.path.join(version, "node_modules", *package.split("/"))
    os.makedirs(at)
    for path, text in ((os.path.join(at, "package.json"), json.dumps({"name": package, "version": lib.STAND_IN_VERSION, "bin": {package.split("/")[1]: "shim.js"}})),
                       (os.path.join(at, "shim.js"), lib.stand_in_shim(sys.executable)),
                       (os.path.join(version, ".janus-runtime.json"),
                        json.dumps({"id": "claude", "version": lib.STAND_IN_VERSION, "ref": lib.STAND_IN_VERSION, "package": package, "installedAt": 1}))):
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
    import _winapi  # Windows alone has it.
    _winapi.CreateJunction(version, os.path.join(runtime, "current"))


def runs(pid):
    listed = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True, errors="replace").stdout
    return f'"{pid}"' in listed


def names(state):
    return [p["name"] for p in state["sidebar"]["projects"]]


def leave(app):
    """Quit it as the person does, and what it exited with. It answers nothing after that, so `do` would wait in vain."""
    with open(os.path.join(app.dir, "cmd"), "w", encoding="utf-8") as f:
        f.write("quit\n")
    return wait(lambda: [app.proc.poll()] if app.proc.poll() is not None else None, "应用退出", 30)[0]


@scenario("service")
def service(ctx, c):
    """应用自己启动服务；服务意外退出时说明原因，点「重试」恢复；退出应用时服务一起停下"""
    app = ctx.open()
    st = app.ready()
    c(st["owned"] and st["backend"] == "ready", "没有服务在运行时，应用自己启动了一个")
    first = ctx.holder()
    ctx.hire()
    project = ctx.project("ledger", "账本")
    st = app.until(lambda s: names(s) == ["账本"], "别的客户端建的项目出现在侧栏")
    c(st["projects"][0]["id"] == project["id"], "别的客户端建的项目不用刷新就出现在侧栏")

    subprocess.run(["taskkill", "/F", "/PID", str(first)], capture_output=True, check=True)
    st = app.until(lambda s: s["backend"] == "failed", "应用说服务退出了")
    c("Janus 服务退出了" in st["problem"]["title"] and st["problem"]["fix"], f"服务意外退出时写明原因和怎么办（{st['problem']['title']}：{st['problem']['fix']}）")
    app.do("shot service-ended")
    c(drawn(app.picture("service-ended")), "启动页（service-ended.png）")
    app.do("click 重试")
    st = app.ready("点「重试」后重新连上")
    second = ctx.holder()
    c(second != first and names(st) == ["账本"], "点「重试」启动了新的服务，项目还在")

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
    st = app.ready()
    served = [p["name"] for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"]]
    c(not st["owned"] and names(st) == served and sorted(served) == ["官网", "账本"], f"用已经在运行的服务，侧栏的项目和它一致（{names(st)}）")
    c(st["screen"] == "start" and {"新建", "收件箱", "管家", "设置", "账本", "官网", "在 账本 里新建"} <= set(st["clickable"]), "打开就是「新建」，侧栏的每一项都有名字，能用键盘和读屏软件操作")
    app.do("appearance light", "shot window-light", "shot-frame window-frame")
    c(drawn(app.picture("window-light")) and drawn(app.picture("window-frame")), "浅色（window-light.png），连同标题栏（window-frame.png）")

    st = app.do("click 账本", "click 收件箱", "back")
    c(st["screen"] == "project:ledger" and st["history"]["forward"] == ["inbox"], "点项目、点收件箱、再后退，回到项目")
    st = app.do("forward", "click 折叠 账本", "sidebar group state")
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
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")

    leave(app)
    c(ctx.api("GET", "/api/meta")["home"], "退出应用后，不是它启动的服务继续运行")

    app = ctx.open(**{"janus.language": "en"})
    st = app.ready("英文界面连上服务")
    c({"New", "Inbox", "Steward", "Settings"} <= set(st["clickable"]) and st["language"] == "en", f"英文界面（{st['clickable'][:6]}）")
    app.do("shot window-english")
    c(drawn(app.picture("window-english")), "英文（window-english.png）")


@scenario("settings")
def settings(ctx, c):
    """设置：占满窗口，左侧分类切换页面，回到打开它之前的页面，下次打开还在上次的分类"""
    ctx.serve()
    ctx.hire()
    ctx.project("ledger", "账本")
    app = ctx.open()
    app.ready()
    st = app.do("open project:ledger", "click 设置", "shot settings")
    kinds = {"通用", "关于", "Agent", "数字员工和团队", "管家", "资源库", "用量"}
    c(st["settings"] and st["settingsTab"] == "general" and kinds <= set(st["clickable"]) and "账本" not in st["clickable"], "设置占满窗口，左侧是七个分类，侧栏让开")
    c({"应用", "谁来做", "共用"} <= set(st["texts"]), "分类按「应用」「谁来做」「共用」分组")
    c(drawn(app.picture("settings")), "设置（settings.png）")
    st = app.do("click 用量", "back")
    c(not st["settings"] and st["screen"] == "project:ledger", "返回回到打开设置之前的页面")
    st = app.do("open settings")
    c(st["settingsTab"] == "usage", "再打开设置，还在上次的分类")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
