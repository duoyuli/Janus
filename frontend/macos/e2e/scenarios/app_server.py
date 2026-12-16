"""The app on a Janus home with no server answering: it starts one, and stops it when it quits;
a Janus that holds the home but is stuck it waits for, then stops when asked."""

import os
import signal
import subprocess
import sys

from app import App, drawn
from lib import ApiError, free_addr, http, wait
from scenarios import scenario

ADDR = free_addr()
HELD_ADDR = free_addr()

# A Janus stuck before it serves: it holds the lock on janus.pid (as the server's `lock_home`),
# answers nothing, and ignores SIGTERM.
STUCK = """
import fcntl, os, signal, sys, time
signal.signal(signal.SIGTERM, signal.SIG_IGN)
f = open(sys.argv[1], "a+")
fcntl.flock(f, fcntl.LOCK_EX)
f.truncate(0); f.write(str(os.getpid())); f.flush()
print("locked", flush=True)
time.sleep(600)
"""


def own_app(ctx, name, home, addr):
    """An app on `home` that starts its own server. From source it looks for JANUS_SERVER_BIN;
    Janus.app runs the server inside the bundle. The server it starts takes its environment: the
    stand-in home folder, as every test server's."""
    env = {"JANUS_HOST_HOME": ctx.host_home}
    if not ctx.packaged:
        env.update(JANUS_SERVER_BIN=ctx.server_bin, JANUS_NODE=ctx.node)
    return App(ctx.app_bin, home, addr, os.path.join(ctx.report, name), os.path.join(ctx.report, f"{name}.log"), env)


@scenario("app-server", own=True)
def app_server(ctx, c):
    """应用自己启动服务：没有服务在运行时，应用启动服务程序（打包版用内置的），退出时把它停掉；上次留下的 janus.pid 指向别的进程也不挡"""
    if ctx.no_app:
        c(True, "（--no-app：跳过）")
        return
    home = ctx.path("app-server", "home")
    # The janus.pid a stopped Janus left behind, its pid now another live process's (as after a
    # restart of the Mac): nobody holds its lock, so it is no Janus and the app starts its own.
    other = subprocess.Popen(["sleep", "300"])
    with open(os.path.join(home, "janus.pid"), "w") as f:
        f.write(str(other.pid))
    app = own_app(ctx, "app-server", home, ADDR)
    try:
        st = app.ready("应用连上自己启动的服务")
        meta = http(ADDR, "GET", "/api/meta")
        c(os.path.realpath(meta["home"]) == os.path.realpath(home), f"应用在 {ADDR} 上为这个 Janus home 启动了服务")
        # The employees load apart from the agents: wait until the app's are the server's.
        served = {r["id"] for r in http(ADDR, "GET", "/api/setup")["employees"]}
        app.until(lambda s: {r["id"] for r in s.get("employees") or []} == served, "应用读到新 home 的数字员工", "shot first-launch", timeout=30)
        c({"zhang-yiming", "qiu-bojun"} <= served and drawn(app.picture("first-launch")),
          f"应用读到的数字员工和新 home 的服务端一致，有默认的数字员工（{len(served)} 个，first-launch.png）")
        c(os.path.exists(os.path.join(home, "data", "janus.db")), "数据写进这个 Janus home 的 data/")
        c(other.poll() is None, "janus.pid 里留下的进程号属于别的进程时，应用不把它当成 Janus，也不去停它")
    finally:
        other.kill()
        other.wait()
        app.quit()
        app.collect_shots(os.path.join(ctx.report, "app"))

    def stopped():
        try:
            http(ADDR, "GET", "/api/meta", timeout=1)
            return False
        except (OSError, ApiError):
            return True
    wait(stopped, "应用退出后服务停止", 20)
    c(True, "应用退出后，它启动的服务也停止了")


@scenario("app-held", own=True, budget=60)
def app_held(ctx, c):
    """另一个 Janus 占着 home 却不应答：应用先等它一会儿，等不到就提示，点「停止它并重试」后停掉它（不理 SIGTERM 的也停掉），启动自己的服务"""
    if ctx.no_app:
        c(True, "（--no-app：跳过）")
        return
    home = ctx.path("app-held", "home")
    stuck = subprocess.Popen([sys.executable, "-I", "-c", STUCK, os.path.join(home, "janus.pid")], stdout=subprocess.PIPE, text=True)
    app = None
    try:
        c(stuck.stdout.readline().strip() == "locked", "一个卡住的 Janus 持有 janus.pid 的锁")
        app = own_app(ctx, "app-held", home, HELD_ADDR)
        st = app.until(lambda s: s.get("backend") == "held", "应用等不到应答，提示那个 Janus 可能卡住了", timeout=60)
        c(st["backend"] == "held" and stuck.poll() is None, "应用等过之后提示它没有应答，没有自己去停它")
        app.do("stop-running")
        app.ready("停掉卡住的 Janus 后，应用连上自己启动的服务")
        wait(lambda: stuck.poll() is not None, "卡住的 Janus 退出", 10)
        c(stuck.returncode == -signal.SIGKILL, f"卡住的 Janus 不理 SIGTERM，应用接着用 SIGKILL 停掉了它（退出码 {stuck.returncode}）")
        meta = http(HELD_ADDR, "GET", "/api/meta")
        c(os.path.realpath(meta["home"]) == os.path.realpath(home), f"应用在 {HELD_ADDR} 上为这个 Janus home 启动了服务")
    finally:
        if stuck.poll() is None:
            stuck.kill()
        stuck.wait()
        if app:
            app.quit()
            app.collect_shots(os.path.join(ctx.report, "app"))
