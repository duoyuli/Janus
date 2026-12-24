"""Runtime updates: Janus checks for a newer version itself shortly after it starts, installs it in
the background and keeps the previous one for switching back; picking a version pins it until the
person resumes automatic updates. The app is
left on 「设置 › Agent」 the whole time: every state below is what the open page read by itself,
never a `reload` that would hide a page that does not refresh."""

import os
import shutil
import threading

from app import drawn
from lib import RUNTIME_PACKAGES, Registry, STAND_IN_VERSION, read_file, wait
from scenarios import scenario

CLAUDE = RUNTIME_PACKAGES["claude"]
NEW = "9.10.0"
# This scenario's server checks for updates this long after it starts, not after the built-in 45
# seconds: after the restart below, the app shows the resumed version well before the next check
# could tell it. The first check still waits on the registry until the app has shown the version
# before the update (`Registry.held`): racing it with the app opening the settings page lost under
# load.
CHECK_AFTER = 15


@scenario("runtime-updates", own=True, budget=40)
def runtime_updates(ctx, c):
    """运行组件自动升级：服务启动后自己发现并安装新版本，旧版本保留；设置页开着时自己刷新；切回旧版本即固定，重启服务后仍固定；恢复自动更新回到最新；菜单里「重新安装」当前版本换上新下载的一份"""
    reg = Registry()
    reg.latest[CLAUDE] = NEW
    # The server's check gets no answer about claude until the page shows the version before it.
    before = reg.held[CLAUDE] = threading.Event()
    # A failed download is not tried again: the install that fails below would otherwise spend
    # 70 seconds in npm's own retries.
    with ctx.private("runtimes", npm_config_registry=reg.url, npm_config_fetch_retries="0",
                     JANUS_RUNTIME_CHECK_AFTER_MS=str(CHECK_AFTER * 1000)) as ctx:
        def claude():
            return next(a for a in ctx.api("GET", "/api/runtimes")["runtimes"] if a["id"] == "claude")

        # One Agent of each kind, so the settings page has both cards with their runtime lines.
        # Saving an Agent does not start its check, so nothing else touches the runtimes. This
        # happens before the server's own check, so the page below can stay open while the update
        # arrives: the app never asks for it.
        fake = ctx.path("runtimes", "fake")
        ctx.api("POST", "/api/setup/agents", {
            "id": "claude-1", "kind": "claude", "name": "Claude", "auth": "apikey", "envText": f"FAKE_DIR={fake}",
        })
        ctx.api("POST", "/api/setup/agents", {
            "id": "codex-1", "kind": "codex", "name": "Codex", "auth": "apikey",
            "apiKey": "sk-e2e-not-a-key", "envText": f"FAKE_DIR={fake}",
        })

        if ctx.app:
            # The new Agents are read once (the app was already running when they were created),
            # then the page stays open. From here on the app is only asked for `state` until the
            # automatic update has shown up: no `reload` may hide a page that does not refresh.
            st = ctx.app.until(
                lambda s: any(x["id"] == "claude" for x in s.get("runtimes", [])),
                "设置 › Agent 显示运行组件一行", "reload", "open settings:agents", timeout=30)
            row = next(x for x in st["runtimes"] if x["id"] == "claude")
            c(row["current"] == STAND_IN_VERSION and row["state"] == "idle",
              f"应用：自动升级前显示 {STAND_IN_VERSION}，没有状态词（{row['current']}/{row['state']}）")
            # Now the check may find the new version and install it.
            before.set()

            # The server checks `CHECK_AFTER` seconds after start and installs by itself. The app
            # is told nothing: the new version can only show because the open page reads again.
            st = ctx.app.until(
                lambda s: any(x["id"] == "claude" and x["current"] == NEW and STAND_IN_VERSION in x["versions"]
                              for x in s.get("runtimes", [])),
                "设置页开着时自己显示自动升级到的新版本（没有 reload）", timeout=CHECK_AFTER + 45)
            c(st["settings"] is True and st["settingsTab"] == "agents", "等待期间设置 › Agent 页一直开着")

        # Nobody asks for anything: the server checks on its own `CHECK_AFTER` seconds after start
        # and installs what it finds. This is the automatic path, through a real `npm install`.
        def upgraded():
            a = claude()
            return a if a["current"] == NEW else None

        before.set()  # without the app, nothing to wait for
        a = wait(upgraded, f"服务自动把 claude 升到 {NEW}（不需要手动触发）", 60)
        c(not a["pinned"], "自动升级后不是固定状态")
        c(any(v["version"] == STAND_IN_VERSION for v in a["versions"]), f"旧版本 {STAND_IN_VERSION} 保留，可以切回")
        c((a["job"] or {}).get("action") == "auto" and a["job"]["state"] == "ok",
          f"这次升级记为自动任务（{a['job']['action']}/{a['job']['state']}）")
        c(a["latest"] == NEW and not a["updateAvailable"], "升级后已是最新，没有可升级项")
        c(CLAUDE in reg.asked, "服务自己向 registry 查询了 claude 的最新版本")

        if ctx.app:
            st = ctx.app.do()
            claude_row = next(x for x in st["runtimes"] if x["id"] == "claude")
            c(claude_row["state"] == "autoUpdated", f"应用：刚自动更新完显示「已自动更新」（{claude_row['state']}）")
            c(claude_row["menu"] == [f"switch:{STAND_IN_VERSION}", f"reinstall:{NEW}"],
              f"应用：菜单里是切回 {STAND_IN_VERSION} 和重新安装 {NEW}（{claude_row['menu']}）")
            codex_row = next(x for x in st["runtimes"] if x["id"] == "codex")
            c(codex_row["menu"] == [f"reinstall:{STAND_IN_VERSION}"], f"应用：只装过一个版本的，菜单里只有重新安装（{codex_row['menu']}）")
            ctx.app.do("shot runtime-line")
            c(drawn(ctx.app.picture("runtime-line")), "应用：设置 › Agent 的运行组件一行画出来了（runtime-line.png）")
            # The reminder that used to sit in the sidebar is gone with the automatic update.
            c("adapterUpdates" not in ctx.app.do("open start"),
              "应用状态里不再有侧栏的适配器更新提醒（adapterUpdates）")
            ctx.app.do("open settings:agents")

        # The menu's 「切回」 does the same thing as this call: switch and pin. The page is open,
        # so the pinned state has to arrive through its own read (no reload).
        ctx.api("POST", "/api/runtimes/claude/use", {"version": STAND_IN_VERSION})
        a = claude()
        c((a["current"], a["pinned"], a["latest"]) == (STAND_IN_VERSION, True, NEW),
          f"切回 {STAND_IN_VERSION} 后固定，仍知道最新是 {NEW}（{a['current']}/{a['pinned']}/{a['latest']}）")
        pin = os.path.join(ctx.home, "cache", "runtimes", "claude", "pinned")
        c(os.path.exists(pin) and read_file(pin).strip() == STAND_IN_VERSION,
          "固定的版本号记在 cache/runtimes/claude/pinned 里")

        if ctx.app:
            st = ctx.app.until(
                lambda s: any(x["id"] == "claude" and x["current"] == STAND_IN_VERSION and x["pinned"]
                              for x in s.get("runtimes", [])),
                "应用在设置页开着时显示切回后的固定版本（没有 reload）", timeout=60)
            claude_row = next(x for x in st["runtimes"] if x["id"] == "claude")
            c(claude_row["state"] == "idle" and claude_row["menuShown"] is True,
              f"应用：固定后没有状态词，菜单里可以恢复自动更新（{claude_row['state']}/{claude_row['menu']}）")
            c(claude_row["menu"] == [f"resume:{NEW}", f"switch:{NEW}", f"reinstall:{STAND_IN_VERSION}"],
              f"应用：固定时菜单首项是恢复自动更新（{claude_row['menu']}）")
            ctx.app.do("shot runtime-pinned")
            c(drawn(ctx.app.picture("runtime-pinned")), "应用：固定状态画出来了（runtime-pinned.png）")

        # Pinned state is on disk, not in the process: a restart keeps it, and the open page
        # reads it back by itself.
        ctx.server.stop()
        ctx.server.start()
        a = wait(lambda: (lambda x: x if (x["current"], x["pinned"]) == (STAND_IN_VERSION, True) else None)(claude()),
                 "重启服务后仍是切回的版本，仍然固定", 30)
        c(True, "重启服务后仍是切回的版本，仍然固定")
        if ctx.app:
            ctx.app.until(
                lambda s: any(x["id"] == "claude" and x["current"] == STAND_IN_VERSION and x["pinned"]
                              for x in s.get("runtimes", [])),
                "应用在服务重启后仍显示固定版本（没有 reload）", timeout=90)
            c(True, "应用：服务重启后固定版本仍然显示")

        # 恢复自动更新: unpin and go back to the newest version, already on disk.
        ctx.api("POST", "/api/runtimes/claude/install", {})

        def resumed():
            x = claude()
            return x if x["current"] == NEW and not x["pinned"] and (x["job"] or {}).get("state") == "ok" else None

        a = wait(resumed, "恢复自动更新后回到最新的已安装版本", 60)
        c(a["job"]["action"] == "install", "恢复自动更新是一次手动安装任务")
        c(not os.path.exists(pin), "恢复后不再固定")
        c(any(v["version"] == STAND_IN_VERSION for v in a["versions"]), "旧版本仍保留，随时可以再切回")
        c(a["latest"] == NEW and not a["updateAvailable"], "恢复后已是最新")
        if ctx.app:
            # The install ended while the app's stream was still away after the restart, so its
            # notice never reached the app: the page shows it because the app reads the runtimes
            # again when the stream is back, well before this server's next check would tell it.
            st = ctx.app.until(
                lambda s: any(x["id"] == "claude" and x["current"] == NEW and not x["pinned"]
                              for x in s.get("runtimes", [])),
                "应用在设置页开着时显示恢复自动更新后的版本（没有 reload）", timeout=CHECK_AFTER - 5)
            c(next(x for x in st["runtimes"] if x["id"] == "claude")["state"] == "idle",
              "应用：手动恢复自动更新后没有状态词")

        # 「重新安装」 in the menu: the newly downloaded copy takes the place of the one on disk, here
        # a broken one whose program is still there.
        pkg = os.path.join(ctx.home, "cache", "runtimes", "claude", NEW, "node_modules", *CLAUDE.split("/"), "package.json")
        whole = read_file(pkg)
        with open(pkg, "w") as f:
            f.write(whole.replace(NEW, "0.0.0-broken"))
        if ctx.app:
            ctx.app.do("runtime-menu claude reinstall")
        else:
            ctx.api("POST", "/api/runtimes/claude/reinstall")
        a = wait(lambda: (lambda x: x if x["job"]["action"] == "reinstall" and x["job"]["state"] != "running" else None)(claude()),
                 "重新安装当前版本", 60)
        c(a["job"]["state"] == "ok" and a["current"] == NEW and not a["pinned"], f"重新安装当前版本成功（{a['job']}）")
        c(read_file(pkg) == whole, "重装后用的是新下载的那一份")
        c(any(v["version"] == STAND_IN_VERSION for v in a["versions"]), "重装不清掉可以切回的旧版本")
        if ctx.app:
            st = ctx.app.until(lambda s: f"已重新安装 {NEW}" in (s.get("toast") or ""), "应用：装完说一声", timeout=10)
            c(next(x for x in st["runtimes"] if x["id"] == "claude")["state"] == "idle", "应用：重装完没有状态词")

        # An Agent whose runtime is not installed: the line says so, with a light 安装 link. The
        # server's check looks only at installed runtimes, so it stays missing for the app.
        os.remove(os.path.join(ctx.home, "cache", "runtimes", "codex", "current"))
        shutil.rmtree(os.path.join(ctx.home, "cache", "runtimes", "codex", STAND_IN_VERSION))
        a = wait(lambda: (lambda x: x if not x["current"] and not x["versions"] else None)(
            next(x for x in ctx.api("GET", "/api/runtimes")["runtimes"] if x["id"] == "codex")),
            "服务把没有安装的运行组件报成未安装", 30)
        c(a["pinned"] is False and a["job"] is None, "未安装的运行组件没有固定状态，也没有遗留任务")
        if ctx.app:
            # Files removed behind the service's back send no notice: the page shows it when it
            # opens again, as after any change made outside Janus.
            st = ctx.app.until(
                lambda s: any(x["id"] == "codex" and not x["current"] and not x["versions"] for x in s.get("runtimes", [])),
                "应用重新打开设置的 Agent 页时显示未安装的运行组件", "open settings:general", "open settings:agents", timeout=60)
            row = next(x for x in st["runtimes"] if x["id"] == "codex")
            c(row["state"] == "notInstalled" and row["menuShown"] is False,
              f"应用：未安装时只写「运行组件还没装」，没有切换入口（{row['state']}/{row['menuShown']}）")
            ctx.app.do("shot runtime-missing")
            c(drawn(ctx.app.picture("runtime-missing")), "应用：未安装状态画出来了（runtime-missing.png）")

        # A failed install shows only Janus's own wording. Stopping the registry makes the real
        # `npm install` fail; the popover would render the reason and the recent notes, which the
        # app state carries, and none of them may name npm, the package or `node_modules`.
        reg.close()
        ctx.api("POST", "/api/runtimes/claude/install", {"version": "9.11.0"})
        failed = wait(lambda: (lambda x: x if (x["job"] or {}).get("state") == "error" else None)(claude()),
                      "安装失败记在 job 上", 30)
        detail = failed["job"]["detail"]
        c(not any(bad in detail.lower() for bad in ("npm", "@agentclientprotocol", "node_modules", "$ ")),
          f"失败原因只有 Janus 的措辞，不出现 npm、包名或命令行（{detail}）")
        c(failed["current"] == NEW, "升级失败不影响当前版本")
        raw = read_file(os.path.join(ctx.home, "logs", "runtimes", "claude.log"))
        c("npm" in raw.lower(), "原始日志里仍有安装工具的输出，供「查看日志」打开")
        if ctx.app:
            st = ctx.app.until(
                lambda s: any(x["id"] == "claude" and x["state"] == "failed" for x in s.get("runtimes", [])),
                "应用在设置页开着时显示「更新没成功」", timeout=60)
            row = next(x for x in st["runtimes"] if x["id"] == "claude")
            shown = [row.get("reason") or ""] + list(row.get("recent") or [])
            c(not any(bad in text.lower() for text in shown
                      for bad in ("npm", "@agentclientprotocol", "node_modules", "$ ")),
              f"失败弹层显示的原因和最近日志不含 npm、包名或命令行（{shown}）")

        # 装的比 npm 上的还新时不算新版本 is decided by the same comparison the backend test
        # covers (`only_a_later_version_is_an_update`); a check here would wait 6 hours.
