"""开机时打开 in Settings › General: Janus.app as a login item, off until the person turns it on
(docs/architecture/20261031-frontend.md#launch_at_login). An app a test drives keeps the switch in
memory, so this Mac's login items stay as they are."""

from app import drawn
from scenarios import scenario


@scenario("launch-at-login")
def launch_at_login(ctx, c):
    """开机时打开：设置 › 通用里有这个开关，默认关闭；打开、关上都跟着变，测试驱动的应用不碰这台 Mac 的登录项"""
    if not ctx.app:
        c(True, "没有应用，跳过")
        return
    st = ctx.app.do("open settings:general")
    c(st["launchAtLogin"] == "off", f"应用：开机时打开默认关闭（{st['launchAtLogin']}）")
    st = ctx.app.do("launch-at-login on", "open settings:general", "shot launch-at-login")
    c(st["launchAtLogin"] == "on", f"应用：打开开关后，开机时打开（{st['launchAtLogin']}）")
    c(drawn(ctx.app.picture("launch-at-login")), "应用：设置 › 通用里的「开机时打开」画出来了（launch-at-login.png）")
    st = ctx.app.do("launch-at-login off", "close-sheet")
    c(st["launchAtLogin"] == "off", f"应用：关上开关后，不再开机时打开（{st['launchAtLogin']}）")
