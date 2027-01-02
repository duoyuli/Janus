"""Janus with its window closed: it stays in the menu bar, and its menu there brings the window back."""

import time

from scenarios import scenario


@scenario("menu-bar", app=True, own=True, mac=True)
def menu_bar(ctx, c):
    """关掉主窗口后 Janus 还在运行，菜单栏图标也还在；从图标的菜单打开 Janus，窗口回来，还在原来的页面；再关、再打开也一样"""
    # Shown, not kept out of the way: only then has the app its icon, and quits or stays as the person's does.
    with ctx.private("menu-bar", app_env={"JANUS_E2E_VISIBLE": "1"}) as own:
        app = own.app
        st = app.do("open inbox")
        c(st["windows"] == 1 and st["menuBar"] and st["dock"], f"应用打开时有主窗口，菜单栏和 Dock 都有图标（窗口 {st['windows']}，菜单栏 {st['menuBar']}，Dock {st['dock']}）")
        for closing in ("关掉主窗口", "再关一次"):
            app.do("close-window")
            app.until(lambda s: s["windows"] == 0, "窗口关上", timeout=10)
            # An app that quits with its last window does so once the window is gone.
            time.sleep(2)
            c(app.proc.poll() is None, f"{closing}，过两秒应用还在运行（退出码 {app.proc.poll()}）")
            st = app.do("menu-bar")
            c(st["windows"] == 0 and st["menuBar"] and not st["dock"] and "打开 Janus" in st["rightClicked"],
              f"只剩菜单栏图标，菜单里有「打开 Janus」（窗口 {st['windows']}，菜单栏 {st['menuBar']}，Dock {st['dock']}，{st['rightClicked']}）")
            app.do("menu-bar 打开 Janus")
            st = app.until(lambda s: s["windows"] == 1, "从菜单打开 Janus，窗口回来", timeout=10)
            c(st["screen"] == "inbox" and st["menuBar"] and st["dock"], f"从菜单打开 Janus，窗口回来，还在原来的页面（{st['screen']}）")
