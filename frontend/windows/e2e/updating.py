"""The update at the top of Settings › 通用 and what the sidebar says of it, from a stand-in for GitHub's releases to the moment the app would be replaced: that itself is
install.py's, with an app that was installed."""

import base64
import json
import os
import sys
import tempfile
from pathlib import Path

from app import drawn
from lib import wait
from releases import Releases, body, written
from scenarios import scenario

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "scripts"))
import release_files  # noqa: E402
import update_signing  # noqa: E402

OLD, NEW, CANDIDATE = "2026.12.22.2", "2026.12.23", "2026.12.24-rc.1"
PAGE = f"https://github.com/duoyuli/Janus/releases/tag/v{NEW}"
SIZE = 400_000
OLD_NOTES = """- 改进：默认数字员工有了英文名，界面是英文时显示英文名。
- 修复：侧栏里同一个任务的人颜色一样，分不清谁是谁。

- Improved: the default digital employees have English names.
- Fixed: people in one task had the same color in the sidebar."""
NEW_NOTES = """**Mac 和 Windows**

- 新功能：任务页有一条**时间线**，看得到每个人什么时候在做什么，也可以收起成一行。
- 改进：负责人在等协作者时，不再提醒你「等你回话」。只有没有你就进行不下去时才提醒。
- 修复：重启后仍处于暂停的任务，管家看不到。

**Windows**

- 安全：不再去查网络路径上的文档。

**Mac and Windows**

- New: a task has a **timeline** of who was doing what, and when.
- Improved: when the lead waits for its collaborators, you are no longer told so. You are only told when nothing goes on without you.
- Fixed: the Steward could not see a task that was still paused after a restart.

**Windows**

- Security: documents on network paths are no longer looked for."""


def publish(source, version, notes, key, size=SIZE):
    """A release of `version` with what the app for Windows takes: its package, and the list whose part for Windows `key` signs."""
    name, at, data = release_files.names("windows", version)["full"], f"{version}/list", os.urandom(size)
    source.files[name] = data
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / name).write_bytes(data)
        part = release_files.part("windows", version, "10.0.22000", Path(folder), {"full": {}})
    part["signature"] = base64.b64encode(update_signing.signature(key, part["manifest"].encode())).decode()
    source.files[at] = json.dumps({"platforms": {"mac": {"manifest": "{}"}, "windows": part}}).encode()
    source.list.insert(0, {"tag_name": f"v{version}", "draft": False, "prerelease": "-rc." in version, "html_url": f"https://github.com/duoyuli/Janus/releases/tag/v{version}",
                           "body": body(version, ["mac", "windows"], written(notes)),
                           "assets": [{"name": name, "browser_download_url": f"{source.url}/files/{name}"},
                                      {"name": release_files.MANIFEST, "browser_download_url": f"{source.url}/files/{at}"}]})


@scenario("updates")
def updates(ctx, c):
    """应用内更新：从源码运行的不更新，也没有按了没用的按钮；已是最新、检查失败、有新版本、下载中、下载坏了、下载好了，通用页和侧栏说的一样；更新内容按类分开，能换到现在这一版；两个渠道互不相见；有活在做时先问；上次没换上时说明"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    app = ctx.open()
    app.ready()
    st = app.do("open updates", "shot updates-source")
    c(not st["update"]["enabled"] and "这个 Janus 不会自己更新" in st["texts"] and "开发版" in st["texts"] and "检查更新" not in st["clickable"], "从源码运行的写明不会自己更新，没有检查的按钮（updates-source.png）")
    app.quit()

    source = Releases(ctx.path("releases"))
    keys = Path(ctx.path("keys"))
    update_signing.trial(keys)
    publish(source, OLD, OLD_NOTES, keys / "in-use.pem")
    with open(os.path.join(ctx.path("installed"), "release-notes.md"), "w", encoding="utf-8") as f:
        f.write(written(OLD_NOTES) + "\n")
    env = {"JANUS_E2E_UPDATES": json.dumps({"releases": source.url, "version": OLD, "folder": ctx.path("installed"), "keys": update_signing.public_keys(keys / "keys.json")})}
    try:
        walk(ctx, c, source, env, keys)
    finally:
        source.close()


def walk(ctx, c, source, env, keys):
    app = ctx.open(env=env, **{"janus.autoUpdate": "off"})
    app.ready()

    def until(pred, what, *lines):
        if lines:
            app.do(*lines)
        return app.until(lambda s: pred(s["update"]), what, show=lambda s: s["update"])

    def shot(name, *lines):
        app.do(*lines, f"shot {name}")
        c(drawn(app.picture(name)), f"画出来了（{name}.png）")

    st = until(lambda u: u["title"].startswith("已是最新，") and u["title"].endswith(" 检查过"), "查过，已是最新，写着什么时候查的", "check-updates")
    c(st["settingsTab"] == "general" and OLD in st["texts"] and "检查更新" in st["clickable"] and st["update"]["title"] in st["texts"] and not st["update"]["note"] and not st["update"]["channelNote"], f"「检查更新…」打开通用页去查，结果和时间写在一行（{st['update']['title']}）")
    shot("updates-latest")
    # Its button goes while it looks, and has the keyboard again when it is back.
    source.asked.clear()
    app.do("size 900x600", "mouse-down 检查更新", "mouse-up")
    app.until(lambda s: source.asked and s["update"]["action"] == "检查更新" and s["focused"] == "检查更新", "查完一次，键盘还在按钮上", show=lambda s: (s["focused"], s["update"]["title"]))
    app.do("size 1100x720")
    st = app.do("click 更新内容", "shot updates-notes-current")
    c(st["sheet"] == "whats-new" and f"{OLD} 更新了什么" in st["texts"] and {"改进", "修复"} <= set(st["texts"]) and "新版本" not in st["clickable"], "没有新版本时只有现在这一版的")
    app.do("key escape")

    # Nothing answers: said why, tried again.
    kept, source.list = source.list, None
    st = until(lambda u: u["problem"], "检查失败", "click 检查更新")
    c(st["update"]["title"] == "没能检查更新" and "重试" in st["clickable"], f"写明为什么没查成（{st['update']['problem']['title']}）")
    shot("updates-check-failed")
    source.list = kept
    # Whoever can write to the releases, and has not the key.
    publish(source, NEW, NEW_NOTES, keys / "stranger.pem")
    st = until(lambda u: u["problem"] and "签名" in u["problem"]["title"], "别人签的新版本不装", "click 重试")
    c(st["update"]["latest"] is None and "下载更新" not in st["clickable"] and "打开发布页" not in st["clickable"], f"写明为什么，也不叫人去手动装它（{st['update']['problem']['title']}）")
    shot("updates-unsigned")
    source.list.pop(0)
    publish(source, NEW, NEW_NOTES, keys / "in-use.pem")
    st = until(lambda u: u["action"] == "下载更新", "重试，发现新版本", "click 重试")
    c(st["update"]["title"] == f"有新版本 {NEW}" and st["update"]["latest"] == NEW, "关着自动更新时，由你点「下载更新」")
    shot("updates-available")
    st = app.do("click 更新内容", "shot updates-notes-new")
    said = "\n".join(st["texts"])
    c(f"{NEW} 更新了什么" in st["texts"] and [t for t in st["texts"] if t in ("新功能", "改进", "修复", "其他")] == ["新功能", "改进", "修复", "其他"], "先是新版本的，新功能、改进、修复和其他依次分开")
    c("Improved" not in said and "Janus-Installer" not in said and "改进：" not in said, "只有中文，不带下载表，每条不再重复是哪一类")
    c("Windows · 安全" in said and "details" not in said and "###" not in said and "Mac 和 Windows" not in said, "只在一个平台上有的写明是哪个；没有折叠用的标记，也没有多出来的小标题")
    c("负责人在等协作者时，不再提醒你「等你回话」。只有没有你就进行不下去时才提醒。" in st["texts"], "每条是写的那一整段，句号都在，中间不断行")
    st = app.do("click 在 GitHub 上看")
    c(st["opened"][-1].endswith(NEW), "能去 GitHub 上看")
    st = app.do("click 现在这一版", "shot updates-notes-switched")
    c(f"{OLD} 更新了什么" in st["texts"] and "新功能" not in st["texts"] and "在 GitHub 上看" not in st["clickable"], "也看得到现在这一版的")
    st = app.do("key escape", "open inbox", "shot updates-available-sidebar")
    c(st["sheet"] is None and f"有新版本 {NEW}" in st["clickable"], "Esc 关上；侧栏下面说有新版本")
    st = app.do(f"click 有新版本 {NEW}")
    c(st["settingsTab"] == "general" and st["settings"], "点它打开通用页")

    # A channel sees its own releases alone.
    st = until(lambda u: u["title"].startswith("还没有比它新的测试版，"), "换到测试版渠道", "click 手动更新 · 稳定版", "click 测试版")
    c(f"稳定版已经有 {NEW}" in st["update"]["channelNote"] and st["updateChannel"] == "rc", f"测试版渠道不收稳定版，说明怎么换（{st['update']['channelNote']}）")
    c("手动更新 · 测试版" in st["clickable"], "在面板里换了渠道，外面写的跟着变")
    app.do("shot-frame updates-rc-none", "key escape")
    c(drawn(app.picture("updates-rc-none")), "画出来了（updates-rc-none.png）")
    publish(source, CANDIDATE, NEW_NOTES, keys / "in-use.pem")
    until(lambda u: u["latest"] == CANDIDATE, "测试版渠道发现测试版", "click 检查更新")
    source.asked.clear()
    until(lambda u: u["latest"] == NEW and u["action"] == "下载更新", "换回稳定版", "click 手动更新 · 测试版", "click 稳定版")
    app.do("key escape")
    c(not any("-rc." in p for p in source.asked), "稳定版渠道不碰测试版，哪怕它更新")

    # What comes is not what was released.
    source.broken = True
    st = until(lambda u: u["action"] == "重试", "坏了的下载不装", "click 下载更新")
    c(st["update"]["title"] == f"没能更新到 {NEW}" and st["update"]["installed"] is None and "打开发布页" in st["clickable"], f"写明为什么没成功，能去发布页（{st['update']['problem']['title']}）")
    shot("updates-failed")
    st = app.do("click 打开发布页")
    c(st["opened"][-1:] == [PAGE], f"「打开发布页」打开这一版的发布页（{st['opened'][-1:]}）")
    st = app.do("open inbox", "shot updates-failed-sidebar")
    c("重试" in st["clickable"] and f"没能更新到 {NEW}" in st["texts"], "侧栏也说没更新成，能重试")
    source.broken = False

    source.allow(SIZE // 2)
    st = until(lambda u: u["progress"] and u["progress"] > 0.4, "从侧栏重试，下载到一半", "click 重试")
    c(st["update"]["title"] == f"正在下载 {NEW}" and st["update"]["progress"] <= 0.5 and st["update"]["action"] is None and " / " in st["update"]["note"], f"进度是真实收到的字节（{st['update']['note']}）")
    shot("updates-downloading-sidebar")
    # A step of the download makes no button anew: one pressed before it and let go after it was clicked.
    def step(over, what):
        source.allow(SIZE // 8)
        return until(lambda u: u["progress"] and u["progress"] > over, what)
    # Small enough to lie on the screen whole: a real pointer goes no further.
    app.do("size 800x520", "open inbox")
    app.do(f"mouse-down 正在下载 {NEW}")
    step(0.55, "按住侧栏那一行时，下载在前进")
    st = app.do("mouse-up")
    c(st["settings"] and st["settingsTab"] == "general", f"按住侧栏那一行，下载前进后松开，打开了通用页（{st['unknown']}）")
    for _ in range(40):
        if app.do("key tab")["focused"] == "更新内容":
            break
    st = step(0.68, "键盘停在「更新内容」时，下载在前进")
    c(st["focused"] == "更新内容" and f"{int(st['update']['progress'] * 100)}%" in st["texts"], f"键盘还在那里，页面写着新的进度（{st['focused']}，{st['update']['note']}）")
    app.do("mouse-down 更新内容")
    step(0.8, "按住「更新内容」时，下载在前进")
    st = app.do("mouse-up")
    c(st["sheet"] == "whats-new", f"按住「更新内容」，下载前进后松开，打开了它（{st['sheet']}，{st['unknown']}）")
    app.do("key escape", "size 1100x720")
    shot("updates-downloading")
    source.allow(None)
    st = until(lambda u: u["action"] == "重启并更新", "下载、校验好了")
    c(st["update"]["title"] == f"{NEW} 已下载" and st["update"]["installed"] is None, f"下载好了等你重启，没有自己装上（{st['update']['note']}）")
    shot("updates-ready")
    shot("updates-ready-light", "appearance light", "size 960x640")
    shot("updates-ready-sidebar", "open inbox")
    app.do("appearance dark", "size 1100x720", "open updates")

    # Something at work: asked first, and left alone on a no.
    chat = ctx.open_chat(ctx.employee)
    chat.act("message", member="lead", text="[hold] 慢慢来")
    wait(lambda: ctx.api("GET", "/api/meta")["atWork"], "对话在回答", 30)
    app.do("answer no", "click 重启并更新")
    st = app.until(lambda s: s["asked"], "有事在做，先问一句")
    c(st["asked"]["ok"] == "重启并更新" and "中断" in st["asked"]["text"] and st["update"]["action"] == "重启并更新" and st["update"]["installed"] is None, f"不答应就什么都不动（{st['asked']['title']}）")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
    app.hand("answer yes", "click 重启并更新")
    wait(lambda: app.proc.poll() is not None, "答应了，应用退出让更新器换", 30)
    c(True, "答应了就退出去换")

    # The version before opens again: it was not replaced.
    app = ctx.open(env=env, **{"janus.autoUpdate": "off", "janus.updatingTo": {"version": NEW, "page": PAGE}, "janus.language": "en"})
    app.ready()
    st = app.do("open updates", "shot updates-refused-en")
    c(st["update"]["problem"] and st["update"]["action"] == "Retry" and "Retry" in st["clickable"], f"上次没换上：说明还在用原来的版本，能重试（{st['update']['title']}：{st['update']['problem']['title']}）")
    st = app.do("click Open the Release Page")
    c(st["opened"] == [PAGE], f"还没查过新版本，就能打开那一版的发布页（{st['opened']}）")
    until(lambda u: u["latest"] == NEW and u["action"] == "Retry", "查到的还是没换上的那一版", "check-updates")
    st = app.do("click Open the Release Page")
    c(st["opened"] == [PAGE] * 2, f"查过以后，按钮还在（{st['opened']}）")
    st = app.do("click What's New", "shot updates-notes-en")
    c({"Improved", "Fixed"} <= set(st["texts"]) and "改进" not in st["texts"], "英文界面只显示英文的更新内容")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
