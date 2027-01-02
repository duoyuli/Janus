"""The update at the top of Settings › 通用, from a stand-in for GitHub's
releases (`releases.Releases`) to a stand-in for the installed app: everything but the swap is real."""

import json
import os

from app import drawn
from lib import wait
from releases import Releases, bundle
from scenarios import scenario

ICON = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../../../docs/assets/icon.png"))
OLD, NEW = "2026.12.22.2", "2026.12.23"
CANDIDATE = "2026.12.24-rc.1"
OLD_NOTES = """- 改进：默认团队里的产品经理换了新头像，职责、指令和分组不变，已有的团队、项目和值班里也跟着换。
- 改进：默认数字员工有了英文名，界面是英文时显示英文名，是中文时显示中文名；`janus employee bind` 两种名字都认。
- 修复：侧栏里同一个任务的人颜色一样，分不清谁是谁。

- Improved: the product manager in the default team has a new picture. The duty, instructions and group stay the same.
- Improved: the default digital employees have English names, such as Yiming (张一鸣) and Pony (马化腾); `janus employee bind` accepts both.
- Fixed: people in one task had the same color in the sidebar."""
# A change that takes several lines, with code and a version in it.
LONG = "直接改你的文件夹还是在副本里改，团队任务自己选。项目是 Git 仓库、没有未提交的内容、也没有别的活在直接改时，直接改你的文件夹，交付时一起提交到当前分支；否则在副本里改，不碰你手上的内容。提交只在本地，不推送，`janus runs show` 看得到选了哪一种。从 v2.1 升级的，更新前已有的任务不变。"
LONG_EN = "A team's task chooses whether to work in your folder or in a copy. When the project is a Git repository with nothing uncommitted and nothing else is changing it directly, the task works in your folder and commits to the current branch on delivery; otherwise it works in a copy and leaves what you have at hand alone. Commits stay local, and `janus runs show` tells which it chose. Tasks from before an update from v2.1 stay as they are."
NEW_NOTES = f"""**Mac 和 Windows**

- 新功能：任务页有一条**时间线**，看得到每个人什么时候在做什么，没人干活的时间缩成窄带，也可以收起成一行。
- 新功能：{LONG}
- 改进：负责人派完活、只是在等协作者时，不再提醒你「等你回话」。只有没有你就进行不下去时才提醒。
- 改进：你自己暂停的任务不再出现在提醒里，重启 Janus 之后也一样；什么时候继续由你决定。
- 改进：负责人空闲时也能接管。接管期间协作者交回的结果和提问会留着，放开后由负责人接着处理。
- 改进：协作者向负责人提问时，写明在等负责人回答；负责人把问题转给你了，才写在等你。
- 改进：值班跟着设置走，给值班的数字员工换了 Agent、模型或指令，下一次开工就用新的。
- 修复：重启后仍处于暂停的任务，管家看不到。
- 修复：整理记忆时漏掉开始得早、交付得晚的任务。
- 修复：短时间内改动很多数字员工时，之后的变化要过几十秒才显示。
- 修复：资源库的来源更新到一半中断，再更新补不齐。

**Windows**

- 安全：不再去查网络路径上的文档。

**Mac**

- 修复：窄窗口里页签放不下。

**Mac and Windows**

- New: a task has a **timeline** of who was doing what, and when. Time when nobody worked shrinks to a narrow band.
- New: {LONG_EN}
- Improved: when the lead is only waiting for its collaborators, you are no longer told that it is waiting for your reply.
- Improved: a task you paused yourself no longer shows up as a reminder, also after Janus restarts.
- Improved: you can take over a lead that is idle. Results that arrive meanwhile are kept, and the lead goes on with them.
- Improved: when a collaborator asks the lead a question, it says that it is waiting for the lead's answer.
- Improved: a Loop follows the settings of the digital employee that keeps it.
- Fixed: the Steward could not see a task that was still paused after a restart.
- Fixed: tidying memories left out tasks that started early and were delivered late.
- Fixed: after many changes to digital employees in a short time, later ones took tens of seconds to show.
- Fixed: a library source interrupted halfway through an update could not be completed by updating again.

**Windows**

- Security: documents on network paths are no longer looked for.

**Mac**

- Fixed: tabs that did not fit a narrow window."""


@scenario("updates", app=True, own=True, budget=60)
def updates(ctx, c):
    """应用内更新：点「更新内容」弹出一页，写着哪一版、按新功能、改进、修复分开，有新版本时先是新版本的，能换到现在这一版，关闭按钮和 Esc 都能关；发现新版本后点「下载更新」，下载中有一条合起来的真实进度；下载好后点「重启并更新」，有事在做时先确认；下载坏了写明原因、能重试；更新内容只有界面语言的那一份、不带下载表；稳定版和测试版两个渠道互不相见，换渠道时丢掉另一个渠道下载好的。装好以后清掉装过的，只留上一版。发布源和装着的应用都是替身，不替换任何 Janus.app"""
    source = Releases(ctx.path("updates", "releases"))
    installed = bundle(ctx.path("updates", "installed"), OLD, OLD_NOTES)
    source.publish(OLD, OLD_NOTES)
    stand_in = json.dumps({"version": OLD, "bundle": installed, "icon": ICON, "releases": source.url})
    # What installing OLD left, as the app finds it when it opens, and a newer one never installed.
    downloads = ctx.path("updates", "home", "cache", "updates")
    for version in ("2026.12.21", OLD, "2026.12.22.10", "previous"):
        os.makedirs(os.path.join(downloads, version, "Janus.app"))
    open(os.path.join(downloads, "install.sh"), "w").close()
    try:
        with ctx.private("updates", app_env={"JANUS_E2E_UPDATES": stand_in}) as ctx:
            wait(lambda: set(os.listdir(downloads)) == {"2026.12.22.10", "previous"}, "清掉装过的更新", 20)
            c(True, "应用打开后，装过的更新和安装脚本清掉了，还没装的和上一版留着")
            walk(ctx, c, source, installed)
    finally:
        source.close()


def walk(ctx, c, source, installed):
    app = ctx.app

    def until(pred, what, *lines):
        return app.until(lambda s: pred(s["update"]), what, *lines)["update"]

    def shot(name, *lines):
        app.do(*lines, f"shot {name}")
        c(drawn(app.picture(name)), f"画出来了（{name}.png）")

    def notes(what, *lines):
        """The open sheet of what changed, and all it says."""
        w = app.until(lambda s: s["whatsNew"], what, *lines)["whatsNew"]
        return w, {g["kind"]: g["changes"] for g in w["groups"]}, json.dumps(w["groups"], ensure_ascii=False)

    def closed(what, *lines):
        st = app.until(lambda s: s["sheet"] is None, what, *lines)
        c(st["whatsNew"] is None and st["update"]["title"], what)

    # Nothing newer: the version running, and what it changed, from the app itself.
    app.do("size 1200x900", "appearance dark", "auto-update off", "check-updates")
    st = until(lambda u: u["title"].startswith("已是最新，今天 "), "查过，已是最新")
    c(st["title"].endswith(" 检查过") and st["note"] == "" and st["action"] == "检查更新", f"写着什么时候查过，旁边能再查（{st['title']}）")
    c(st["channelNote"] == "" and "手动更新 · 稳定版" in app.do()["clickable"], "最上面写着「手动更新 · 稳定版」，跟着稳定版时不写说明")
    shot("updates-latest")
    w, kinds, said = notes("点「更新内容」，看得到现在这一版更新了什么", "click 更新内容")
    c(w["versions"] == [OLD] and w["shown"] == OLD and {k: len(v) for k, v in kinds.items()} == {"改进": 2, "修复": 1},
      f"没有新版本时只有现在这一版的，改进和修复分开（{ {k: len(v) for k, v in kinds.items()} }）")
    c("默认数字员工有了英文名" in said and "Improved" not in said and "改进：" not in said, "只有中文，每条不再重复是哪一类")
    shot("updates-notes-current")
    at = app.do()["mainLayout"]["sheet"]
    # The middle of 「关闭」, at the trailing end of the footer.
    closed("点「关闭」关上，回到通用页", f"click-at {at['x'] + at['width'] - 45},{at['y'] + at['height'] - 29}")

    # A newer one, downloaded by hand: automatic updates are off.
    total = source.publish(NEW, NEW_NOTES)
    app.do("click 检查更新")
    st = until(lambda u: u["title"] == f"有新版本 {NEW}", "发现新版本")
    c(st["action"] == "下载更新" and st["latest"] == NEW, "关着自动更新时，由你点「下载更新」")
    shot("updates-available")
    w, kinds, said = notes("有新版本时点「更新内容」", "click 更新内容")
    c(w["versions"] == [NEW, OLD] and w["shown"] == NEW and list(kinds) == ["新功能", "改进", "修复", "其他"] and [len(v) for v in kinds.values()] == [2, 5, 5, 1],
      "先是新版本的，新功能、改进、修复和其他依次分开")
    c("Improved" not in said and "Janus-Installer" not in said and w["text"] == "" and w["page"].endswith(NEW), "只有中文，不带下载表，能去 GitHub 上看")
    c(kinds["修复"][-1].startswith("**macOS** · 窄窗口") and kinds["其他"][0].startswith("**Windows** · 安全") and "**" not in kinds["改进"][0], "只在一个平台上有的写明是哪个，都有的不写")
    c("details" not in said and "###" not in said and "**Mac" not in said, "没有折叠用的标记，也没有多出来的小标题")
    c(kinds["新功能"][1] == LONG and kinds["改进"][0].endswith("「等你回话」。只有没有你就进行不下去时才提醒。"), f"每条是写的那一整段，句号都在，中间不断行（{kinds['新功能'][1]}）")
    shot("updates-notes-new")
    w = app.until(lambda s: s["whatsNew"]["shown"] == OLD, "换到现在这一版", "click 现在这一版")["whatsNew"]
    c([g["kind"] for g in w["groups"]] == ["改进", "修复"], "也看得到现在这一版的")
    shot("updates-notes-switched")
    closed("按 Esc 关上", "press-sheet escape")

    channels(app, c, source, until, shot, os.path.join(ctx.home, "cache", "updates"))

    # What comes is not what was released: refused, said why, and tried again.
    source.broken = True
    app.do("click 下载更新")
    st = until(lambda u: u["action"] == "重试", "坏了的下载不装")
    c(st["title"] == f"没能更新到 {NEW}" and "不完整" in st["problem"]["title"] and st["installed"] == [], f"写明为什么没成功（{st['problem']['title']}）")
    shot("updates-failed", "open inbox", "open settings:updates")
    source.broken = False

    # Half of it comes, over both parts.
    half = total // 2
    source.allow(half)
    app.do("click 重试")
    st = until(lambda u: u["done"] and u["done"] > half * 0.9, "下载到一半")
    c(st["total"] == total and st["done"] <= half and st["title"] == f"正在下载 {NEW}" and st["action"] is None,
      f"进度是真实收到的字节，两个部分合成一条（{st['done']} / {st['total']}，放行了 {half}）")
    c(" / " in st["note"], f"写着已下载和总大小（{st['note']}）")
    shot("updates-downloading", "open inbox", "open settings:updates")
    shot("updates-downloading-sidebar", "close-sheet", "open inbox")
    source.allow(None)
    st = until(lambda u: u["action"] == "重启并更新", "下载、校验好了", "open settings:updates")
    c(st["title"] == f"{NEW} 已下载" and st["installed"] == [], f"下载好了等你重启，没有自己装上（{st['note']}）")
    shot("updates-ready")
    # The same in English, in light, and in a window as narrow as it gets.
    app.do("guide-language en")
    st = until(lambda u: u["action"] == "Restart and Update", "换成英文")
    shot("updates-ready-en")
    w, kinds, said = notes("英文的更新内容", "click What's New")
    c(list(kinds) == ["New", "Improved", "Fixed", "Other"] and w["text"] == "" and "details" not in said and "改进" not in said and "Time when nobody worked" in said, "英文界面只显示英文的更新内容")
    c(kinds["New"][1] == LONG_EN, "英文的也是一整段")
    c({"New Version", "Current Version"} <= set(app.do()["clickable"]), "切换版本的两项也是英文")
    shot("updates-notes-en")
    app.do("press-sheet escape", "guide-language zh-Hans", "appearance light")
    until(lambda u: u["action"] == "重启并更新", "换回中文")
    shot("updates-ready-light")
    shot("updates-notes-light", "click 更新内容")
    app.do("press-sheet escape")
    shot("updates-ready-narrow", "appearance dark", "size 980x640")
    shot("updates-notes-narrow", "click 更新内容")
    app.do("press-sheet escape")
    app.do("size 1200x900")
    app.do("close-sheet", "open inbox", "shot updates-ready-sidebar", "auto-update on", "open settings:updates")
    st = app.do()["update"]
    c("没有事在做时会自己装上" in st["note"], f"开着自动更新时写明空闲时会自己装上（{st['note']}）")
    shot("updates-ready-auto")
    app.do("auto-update off")

    # Something at work: asked first, and left alone on a no.
    t = ctx.team("updates")
    chat = ctx.open_chat(t.member("m1"))
    chat.act("message", member="lead", text="[hold] 慢慢来")
    wait(lambda: ctx.api("GET", "/api/meta")["atWork"], "对话在回答", 30)
    st = app.do("open settings:updates", "answer no", "click 重启并更新")
    st = app.until(lambda s: s["asked"], "有事在做，先问一句")
    c(st["asked"]["ok"] == "重启并更新" and "中断" in st["asked"]["text"] and st["update"]["installed"] == [] and st["update"]["action"] == "重启并更新",
      f"有事在做时先确认，不答应就什么都不动（{st['asked']['title']}）")
    app.do("shot-asked updates-asked", "answer yes", "click 重启并更新")
    st = until(lambda u: u["installed"], "答应了就换上")
    new = os.path.join(ctx.home, "cache", "updates", NEW, "Janus.app")
    c([os.path.realpath(p) for p in st["installed"]] == [os.path.realpath(new)] and st["title"] == "正在重开 Janus…",
      "换上的是下载、校验过的那一份")
    shot("updates-restarting")
    c(os.path.isdir(installed), "装着的应用（替身）没有被动过")


def channels(app, c, source, until, shot, downloads):
    """Each channel sees its own releases alone; leaving one drops what it had downloaded. Starts and
    ends on stable with NEW found."""
    # RC with no candidate newer than what runs: no update, only word that the stable version is out.
    # Each pressed once: `until` would press it again and undo it.
    app.do("open settings:updates", "click 手动更新 · 稳定版")
    app.until(lambda s: "测试版（RC）" in s["clickable"], "点开更新方式")
    st = until(lambda u: u["title"].startswith("还没有比它新的测试版，"), "测试版渠道没有新的", "click 测试版（RC）")
    c("手动更新 · 测试版" in app.do()["clickable"], "在面板里换了渠道，外面写的跟着变")
    c(st["action"] == "检查更新" and st["latest"] is None and st["problem"] is None, "测试版渠道看不到更新的稳定版，没有测试版也不算出错")
    c(f"稳定版已经有 {NEW}" in st["channelNote"], f"说明想用稳定版就换渠道（{st['channelNote']}）")
    shot("updates-rc-none")
    app.do("click 手动更新 · 测试版")
    app.until(lambda s: "测试版（RC）" not in s["clickable"], "收起面板")

    source.publish(CANDIDATE, NEW_NOTES)
    until(lambda u: u["latest"] == CANDIDATE, "测试版渠道发现测试版", "click 检查更新")
    until(lambda u: u["action"] == "重启并更新", "测试版下载好了", "click 下载更新")
    c(sorted(os.listdir(downloads)) == [CANDIDATE, "previous"], "测试版渠道下载的是测试版")
    shot("updates-rc-ready")

    source.asked.clear()
    st = until(lambda u: u["latest"] == NEW, "换回稳定版，重新检查", "update-channel stable")
    c(st["action"] == "下载更新" and st["installed"] == [] and os.listdir(downloads) == ["previous"], "换回稳定版：下载好的测试版丢掉了，不能再装上")
    c(not any("-rc." in p for p in source.asked), "稳定版渠道不碰测试版，哪怕它更新")
