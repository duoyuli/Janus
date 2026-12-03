"""The app on a Janus home with no server running: it starts one, and stops it when it quits."""

import os

from app import App
from lib import ApiError, free_addr, http, wait
from scenarios import scenario

ADDR = free_addr()


@scenario("app-server", own=True)
def app_server(ctx, c):
    """应用自己启动服务：没有服务在运行时，应用启动服务程序（打包版用内置的），退出时把它停掉"""
    if ctx.no_app:
        c(True, "（--no-app：跳过）")
        return
    home = ctx.path("app-server", "home")
    # From source the app looks for JANUS_SERVER_BIN; Janus.app runs the server inside the bundle.
    # The server it starts takes its environment: the stand-in home folder, as every test server's.
    env = {"JANUS_HOST_HOME": ctx.host_home}
    if not ctx.packaged:
        env.update(JANUS_SERVER_BIN=ctx.server_bin, JANUS_NODE=ctx.node)
    app = App(ctx.app_bin, home, ADDR, os.path.join(ctx.report, "app-server"), os.path.join(ctx.report, "app-server.log"), env)
    try:
        st = app.ready("应用连上自己启动的服务")
        # The roles load apart from the connections: wait for them, without taking their arrival for a check.
        st = app.until(lambda s: {"zhang-yiming", "qiu-bojun"} <= {r["id"] for r in s.get("roles") or []}, "应用读到新 home 的数字员工", timeout=30)
        meta = http(ADDR, "GET", "/api/meta")
        c(os.path.realpath(meta["home"]) == os.path.realpath(home), f"应用在 {ADDR} 上为这个 Janus home 启动了服务")
        c({"zhang-yiming", "qiu-bojun"} <= {r["id"] for r in st["roles"]}, "应用读到新 home 的默认数字员工")
        c(os.path.exists(os.path.join(home, "data", "janus.db")), "数据写进这个 Janus home 的 data/")
        app.do("shot first-launch")
    finally:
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
