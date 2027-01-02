"""The steward (docs/domains/20261202-steward.md): set up, sources, what its agent does
through its tools, briefs and the wiki, with a stand-in sidecar in place of the pi SDK
(backend/testdata/fake_pi.py), run by the release build's own launch path."""

import base64
import json
import os
import re
import plistlib
import sqlite3
import threading
import time
import struct
import zlib
from urllib.parse import quote

from app import drawn
from lib import ask_steward, wait
from stand_in_steward import stand_in_sidecar
from scenarios import scenario

# A 1×1 PNG: what a pasted screenshot looks like to Janus.
PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d4948445200000001000000010806000000"
    "1f15c4890000000d49444154789c6360f8cf00000301010018dd8db4000000"
    "0049454e44ae426082")



def checker_png(w, h, cell=40):
    """A w×h PNG of grey squares, with no resolution set (one point for each pixel)."""
    row = lambda y: b"\0" + b"".join(bytes([90 if (x // cell + y // cell) % 2 else 210] * 3) for x in range(w))
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(row(y) for y in range(h)))) + chunk(b"IEND", b""))


def apple_apps(ctx):
    """Whether the service has Apple's own as the steward's sources, which macOS alone has."""
    return ctx.api("GET", "/api/meta")["system"]["features"]["appleApps"]


def notification_db(path, rows, ago=300):
    """Notification Center's database as macOS keeps it (the tables and columns Janus reads; each
    notification a binary property list, with its own id): `rows` are (app, title, body), or
    dicts of those that may also give a `subtitle` and their own `ago`, delivered `ago` seconds
    ago, a second apart; added to the rows already there."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    db = sqlite3.connect(path)
    db.executescript("CREATE TABLE IF NOT EXISTS app (app_id INTEGER PRIMARY KEY, identifier VARCHAR);"
                     "CREATE TABLE IF NOT EXISTS record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, request_date REAL,"
                     " request_last_date REAL, delivered_date REAL, presented Bool, style INTEGER, snooze_fire_date REAL);")
    for i, n in enumerate(rows):
        n = n if isinstance(n, dict) else dict(zip(("app", "title", "body"), n))
        row = db.execute("SELECT app_id FROM app WHERE identifier = ?", (n["app"],)).fetchone()
        app_id = row[0] if row else db.execute("INSERT INTO app (identifier) VALUES (?)", (n["app"],)).lastrowid
        req = {"titl": n["title"], "body": n["body"]} | ({"subt": n["subtitle"]} if n.get("subtitle") else {})
        data = plistlib.dumps({"app": n["app"], "req": req}, fmt=plistlib.FMT_BINARY)
        delivered = time.time() - 978307200 - n.get("ago", ago) + i
        db.execute("INSERT INTO record (app_id, uuid, data, delivered_date) VALUES (?, ?, ?, ?)", (app_id, os.urandom(16), data, delivered))
    db.commit()
    db.close()


def system_notifications(ctx, c):
    """The system's notifications as a source, macOS's own: the card lists the apps Notification Center has
    notifications of (never Janus itself, whose banners would come back); only the ticked one is collected."""
    app = ctx.app
    usernoted = os.path.join(ctx.host_home, "Library", "Group Containers", "group.com.apple.usernoted", "db2", "db")
    notification_db(usernoted, [
        ("com.tencent.xinwechat", "王总", "明天上午十点开会，带上季度报表"),
        ("com.tencent.xinwechat", "小李", "接口文档收到了吗"),
        ("com.apple.mobilesms", "银行", "验证码 123456"),
        ("io.github.duoyuli.janus", "Janus", "Janus 有一件事告诉你"),
    ])
    note = ctx.api("POST", "/api/steward/sources", {"kind": "notifications"})
    served = ctx.api("GET", f"/api/steward/sources/{note['id']}/apps")["apps"]
    if app:
        st = app.until(lambda s: (s.get("notificationApps") or {}).get(note["id"], {}).get("apps") is not None,
                       "系统通知的卡片读出有通知的应用", "open steward", "steward-tab sources", f"steward-source-open {note['id']}")
        c(st["notificationApps"][note["id"]]["apps"] == served, "应用：系统通知的卡片列出的应用和服务端一致")
    c(served == [{"app": "com.tencent.xinwechat", "count": 2}, {"app": "com.apple.mobilesms", "count": 1}],
      f"系统通知的卡片直接列出有通知的应用和条数，没有 Janus 自己：{served}")
    press(ctx, ["open steward", f"steward-notification-app {note['id']} com.tencent.xinwechat on"],
          "PUT", f"/api/steward/sources/{note['id']}", {"app": {"app": "com.tencent.xinwechat", "collect": True}})
    wait(lambda: next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["id"] == note["id"])["apps"]
         == ["com.tencent.xinwechat"], "勾上微信：收它的通知", 30)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    view = ctx.api("GET", "/api/steward?lang=zh")
    counts = {s["kind"]: s["count"] for s in view["sources"]}
    ask(ctx, call("search_items", {"words": "季度报表"}), call("search_items", {"words": "验证码"}))
    reply = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]["text"]
    c(counts["notifications"] == 2 and "王总" in reply and "验证码" not in reply.split("\n")[1],
      f"只收了勾上的微信的通知，没勾的信息和 Janus 自己的通知没收（{counts}）")
    # Notifications are read on their own every minute of the steward's, without a look asked
    # for; the shared server's minute is 2 seconds (`product.SHORT_WAITS`).
    notification_db(usernoted, [("com.tencent.xinwechat", "王总", "改到下午三点")])
    count = lambda: next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "notifications")["count"]
    c(wait(lambda: count() == 3, "自动读一次系统通知", 30), "新来的一条微信通知自己收进来了，没有点「现在收一遍」")


def ask(ctx, *lines):
    """A message to the steward: each line one tool call of the stand-in."""
    return ask_steward(ctx.api, "\n".join(lines))


def call(tool, args):
    return f"call {tool} {json.dumps(args, ensure_ascii=False)}"


def call_unnamed(tool, args):
    """`call` with each # written escaped: the stand-in reads the call out of the person's message, which then
    names no request itself."""
    return call(tool, args).replace("#", "\\u0023")


def same_view(ctx, what, pick, *lines, want=None, show=None):
    """The app's state once the part `pick` takes of its steward page is the server's view, and what
    `want` waits for, reading it after `lines`. Without an app (`--no-app`) it is the server's view
    alone, as `{"steward": view}`, once it is what `want` waits for."""
    want = want or (lambda _: True)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    if ctx.app:
        return ctx.app.until(lambda s: s.get("steward") is not None and want(pick(s["steward"])) and pick(s["steward"]) == pick(server()),
                             what, *(lines or ("open steward",)), show=show)

    def served():
        view = server()
        try:
            return {"steward": view} if want(pick(view)) else None
        except (StopIteration, KeyError, IndexError, TypeError):
            return None  # what it looks up is not there yet, as `App.until` takes it
    return wait(served, what)


def channel(view, kind):
    """Where the chat app `kind` stands in the steward's `view`."""
    return next(r for r in view["channels"]["rows"] if r["id"] == kind)


def press(ctx, line, method, path, body=None):
    """What the person does on the steward's pages: the app told `line` (a command, or several), or
    without an app the request its button makes."""
    if ctx.app:
        return ctx.app.do(*([line] if isinstance(line, str) else line))
    return ctx.api(method, path, body, timeout=120)


def shot(ctx, c, name, what, *lines):
    """The app, after `lines`, drew the page: `what`. Nothing without an app."""
    if ctx.app:
        ctx.app.do(*lines, f"shot {name}")
        c(drawn(ctx.app.picture(name)), what)


def large_images(ctx, c, sent):
    """The app shows a picture large, of the conversation's message `sent`, of one about to be sent
    and of a document, and zooms it."""
    app = ctx.app
    # A click on a picture shows it large, and it zooms: the steward's message's picture, then one
    # about to be sent (both the same `LargeImage`), driven by its keys and a double-click.
    near = lambda a, b: a is not None and abs(a - b) < 0.001
    shown = sent["images"][0]["url"] if sent["images"] else ""
    menu = lambda on: {"放大图片": on, "缩小图片": on, "显示整张图片": on}  # noqa: E731
    st = app.do("open steward", "menu-open 放大图片")
    c(st["largeImage"] is None and st["zoomMenu"] == menu(False), f"没在看大图时，「显示」菜单的放大、缩小和显示整张图片不可用（{st['zoomMenu']}）")
    # Scenarios share the app: each try opens the page again and clicks again (the same picture
    # stays open).
    st = app.until(lambda s: s["largeImage"], "大图读出来了", "open steward", "click 第 1 张图片")
    st = app.do("menu-open 放大图片")
    c(st["zoomMenu"] == menu(True), f"看着大图时这三项可用（{st['zoomMenu']}）")
    z = st["largeImage"] or {}
    c(st["largeImageOf"] == {"served": shown} and near(z.get("magnification"), 1) and near(z.get("fit"), 1),
      f"点对话里那张图片的缩略图，弹出层里是整张大图（{z}）")
    st = app.do("large-image close")
    c(st["largeImage"] is None and st["largeImageOf"] is None, "Esc 关上大图")
    big = os.path.join(ctx.path("steward-picture"), "大图.png")
    with open(big, "wb") as f:
        f.write(checker_png(1600, 1000))
    st = app.do("open steward", "steward-tab", f"paste {big}")
    pasted = next((i["id"] for i in st["stewardImages"] if i["name"] == "大图.png"), "")
    st = app.until(lambda s: s["largeImage"], "附图的大图读出来了", "open steward", "click 图片大图.png")
    z = st["largeImage"] or {}
    c(st["largeImageOf"] == {"attachment": pasted}, f"点的是输入框上方那张附图（{st['largeImageOf']}）")
    c(near(z.get("fit"), 0.45) and near(z.get("magnification"), 0.45) and z.get("most") == 4,
      f"输入框上方那张 1600×1000 的附图点开是整张图，按 720 宽缩小（{z}）")

    def zoom(what, want, *lines):
        """Runs `lines` once (a zoom animates: run again before it ends, it would go on), then waits
        until it got there and its animation is over (`zooming`): the magnification nears the end
        before its last frames, and the next command starts from the picture as it settles. On
        timing out, the picture's state is written ahead of the cut state."""
        if lines:
            app.do(*lines)
        return app.until(lambda s: near((s["largeImage"] or {}).get("magnification"), want) and s["largeImage"].get("zooming") is None,
                         what, show=lambda s: s["largeImage"])
    middle = lambda st: all(abs(v - 0.5) < 0.01 for v in (st["largeImage"] or {}).get("middle") or [9])  # noqa: E731
    st = zoom("「显示 › 放大图片」（⌘+）放大一级", 0.45 * 1.5, "menu 放大图片")
    c(middle(st), f"从菜单放大后，看到的那一块的中心还在图的正中（{st['largeImage']['middle']}）")
    zoom("双击回到整张图", 0.45, "large-image double-click")
    st = zoom("再双击放大到图片本身的大小", 1, "large-image double-click")
    c(middle(st), f"在中间双击放大到图片本身的大小，看到的是图的中间一块（{st['largeImage']['middle']}）")
    for _ in range(6):
        app.do("menu 放大图片")
    zoom("一直放大，停在最大 4 倍", 4)
    zoom("「显示整张图片」（⌘0）回到整张图", 0.45, "menu 显示整张图片")
    st = app.do("menu 缩小图片")
    c(near((st["largeImage"] or {}).get("magnification"), 0.45), "整张图时「缩小图片」（⌘-）不再缩小")
    st = zoom("按住 ⌘ 往前转两格滚轮放大", 0.45 * 1.15 ** 2, "large-image wheel 2")
    c(middle(st), f"⌘ 加滚轮以指针为中心放大，指针在中间，看到的中心还在图的正中（{st['largeImage']['middle']}）")
    zoom("往回转三格，回到整张为止", 0.45, "large-image wheel -3")
    shot(ctx, c, "large-image-fit", "回到整张图（large-image-fit.png）")
    st = app.do("large-image close", "menu-open 放大图片")
    c(st["largeImage"] is None and [i["name"] for i in st["stewardImages"]] == ["大图.png"], "关上大图，附图还在输入框上")
    c(st["zoomMenu"] == menu(False), f"关上大图，菜单这三项又不可用（{st['zoomMenu']}）")
    app.do("open inbox", "open steward")
    st = app.do("click 图片大图.png")
    c(st["largeImageOf"] == {"attachment": pasted}, "再点开附图的大图")
    st = app.do("open inbox")
    c(st["largeImage"] is None and st["largeImageOf"] is None, "离开管家页，大图跟着关上，回来不会再弹出")
    # A picture in a Markdown document opens large in the app too: a click on it in the document
    # window, read again from its file, which 「在预览中打开」 under it opens in Preview.
    docs = ctx.path("doc-picture")
    with open(os.path.join(docs, "picture.png"), "wb") as f:
        f.write(checker_png(1600, 1000))
    md = os.path.join(docs, "说明.md")
    with open(md, "w") as f:
        f.write("# 说明\n\n![文档里的图](picture.png)\n")
    app.do(f"doc local:{md}")
    st = app.until(lambda s: s["largeImage"], "文档里的图点开了", "click 文档里的图")
    z = st["largeImage"] or {}
    c((st["largeImageOf"] or {}).get("file", "").endswith("/doc-picture/picture.png") and near(z.get("fit"), 0.45),
      f"文档窗口里 Markdown 的图片点开是整张大图（{st['largeImageOf']}，{z}）")
    st = app.do(f"doc close:{md}")
    c(st["largeImage"] is None and st["largeImageOf"] is None, "关上文档窗口，大图跟着关上")
    st = app.do("open steward", f"unattach {pasted}")
    c(st["stewardImages"] == [], "点附图右上角的 × 从输入框移除这张图")


@scenario("steward", own=True, budget=90)
def steward(ctx, c):
    """管家：应用里先选模型、再同意读取，密钥不出现在任何返回里；加文件夹和 Agent 会话两个信息源并收集，会话只收用户说的话；管家经工具把用户说的写进 Wiki 的「我」、记一条跟进，回答下列出记下的；后来的话说这件事办完了，管家关掉这条跟进并写明原因，从「操作记录」撤销后重新打开；用户在「跟进」里标成做完、再重新打开，忽略后管家不能再记它，删掉后哪里都不再列出；简报写好后对话里有一行，点开在简报页看，每天几点写也在简报页改；信息源、Wiki 和操作记录各是管家页右边的一栏；用户改了 Wiki 的一页，历史写着是用户改的，从操作记录撤销后放回原样；「现在归纳」把新内容写进「主题」文件夹的一页，列表上标着没看、打开后去掉，这次归纳记进 Wiki 的 log.md，index.md 列着这一页；归纳间隔（最长每 24 小时）和每天几点回看在 Wiki 上改；对话长了写成摘要，下一次回答从摘要和之后的对话接着，对话里在写成摘要处有一行，清空对话时摘要一起清掉；对话一直是同一个 Agent，管家回答时在应用里补的一句进了同一轮，一条回答答了两句；名字、模型在设置 › 管家里改，没起名字叫 Janus；应用显示的每一块都和服务端的视图一致"""
    # A server of its own: on the shared one, the other scenarios' runs told the steward about
    # themselves (the hub's switch is on by default) and their chats were Janus records it collected,
    # between the messages and counts checked here. Its minute is 2 seconds, as the shared server's.
    with ctx.private("steward", **ctx.short_waits) as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    wiki_page = lambda name: ctx.api("GET", f"/api/steward/wiki/page?name={quote(name)}&lang=zh")
    same = lambda what, pick: same_view(ctx, what, pick)

    st = same("应用的管家页从第一步开始", lambda a: a["setup"]["step"])
    c(st["steward"]["setup"]["step"] == "model", "管家页先选模型")
    if app:
        c("steward" in st["screen"], "应用打开了管家页")
    c((st["steward"]["setup"]["briefOn"], st["steward"]["setup"]["briefAt"]) == (True, "08:30"), "没设过时默认每天 08:30 写简报（选模型这一步不再问）")
    c(st["steward"]["name"] == "Janus", "没起名字时管家叫 Janus")
    same("应用的接口类型选项和服务端一致", lambda a: a["setup"]["apis"])
    c([a["label"] for a in st["steward"]["setup"]["apis"]] == ["OpenAI Chat Completions（/chat/completions）", "OpenAI Responses（/responses）", "Anthropic Messages（/v1/messages）"],
      "接口类型写明是哪种格式、请求哪个路径")
    shot(ctx, c, "steward-model", "应用：选模型这一步画出来了（steward-model.png）", "open steward")

    # The service writes the daily brief by itself once the steward is set up, it is past 08:30
    # and today has none (checked every minute, from 90 s after it starts), so that brief could
    # land beside the one asked for below; it stays off until today's brief is written, and 08:30
    # comes back for the briefs page.
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False})
    key = "sk-e2e-steward-0123456789"
    ctx.api("PUT", "/api/steward/settings", {"api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": key})
    view = ctx.api("GET", "/api/steward?lang=zh")
    c(view["setup"]["step"] == "consent" and view["setup"]["keySet"] and key not in json.dumps(view), "存了模型和密钥后到「同意读取」；视图只说密钥已保存，不带密钥本身")
    c(ctx.api_error("POST", "/api/steward/collect")[0] == 400, "没同意之前不收集")
    same("应用到了「同意读取」", lambda a: a["setup"]["step"])
    shot(ctx, c, "steward-consent", "应用：隐私说明和同意画出来了（steward-consent.png）", "open steward")
    if ctx.app:
        # What the person agrees to, in English too: all of it, with nothing left in Chinese.
        shot(ctx, c, "steward-consent-en", "应用：英文的隐私说明和同意画出来了（steward-consent-en.png）", "guide-language en", "open steward")
        told = ctx.app.until(lambda s: s["steward"]["setup"].get("step") == "consent", "英文的「同意读取」")["steward"]["setup"]
        c(not re.search(r"[\u4e00-\u9fff]", json.dumps(told, ensure_ascii=False)), f"应用：英文的隐私说明里没有中文（{json.dumps(told, ensure_ascii=False)[:300]}）")
        ctx.app.do("guide-language zh-Hans")
    ctx.api("POST", "/api/steward/consent", {"agree": True})

    folder = ctx.path("steward", "下载")
    with open(os.path.join(folder, "季度报表.txt"), "w") as f:
        f.write("第三季度营收报表，周五前发给王总。")
    with open(os.path.join(folder, "合同草稿.txt"), "w") as f:
        f.write("和星河公司的合作合同草稿。")
    with open(os.path.join(folder, "猫.jpg"), "wb") as f:
        f.write(b"\xff\xd8\xff")
    projects = os.path.join(ctx.host_home, ".claude", "projects", "-work-site")
    os.makedirs(projects, exist_ok=True)
    with open(os.path.join(projects, "s1.jsonl"), "w") as f:
        for line in ({"type": "user", "cwd": "/work/site", "message": {"role": "user", "content": "把首页的配色改成深色，我周四要给客户演示"}},
                     {"type": "assistant", "cwd": "/work/site", "message": {"role": "assistant", "content": [{"type": "text", "text": "AgentReplyNotCollected"}]}}):
            f.write(json.dumps(line, ensure_ascii=False) + "\n")
    # Pi keeps a session per file, the first line saying where it ran.
    pi = os.path.join(ctx.host_home, ".pi", "agent", "sessions", "--work-notes--")
    os.makedirs(pi, exist_ok=True)
    with open(os.path.join(pi, "2026-12-02T08-00-00-000Z_p1.jsonl"), "w") as f:
        for line in ({"type": "session", "version": 3, "id": "p1", "cwd": "/work/notes"},
                     {"type": "message", "message": {"role": "user", "content": [{"type": "text", "text": "把这周的周报整理成表格"}]}},
                     {"type": "message", "message": {"role": "assistant", "content": [{"type": "text", "text": "PiReplyNotCollected"}]}}):
            f.write(json.dumps(line, ensure_ascii=False) + "\n")
    ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    ctx.api("POST", "/api/steward/sources", {"kind": "sessions"})
    new = ctx.api("POST", "/api/steward/collect", timeout=60)["new"]
    view = ctx.api("GET", "/api/steward?lang=zh")
    counts = {s["kind"]: s["count"] for s in view["sources"]}
    sessions = next(s for s in view["sources"] if s["kind"] == "sessions")
    agents = [r["agent"] for r in sessions["records"]]
    janus = [(j["of"], j["on"]) for j in sessions["janus"]]
    # Counted on the sources, not by what this collection found new: the service collects on its
    # own as well (folders and sessions every 15 of its minutes, 2 seconds each here), and one
    # that ran first left this one only what came after it.
    c(counts["folder"] == 3 and counts["sessions"] == 2 and 0 <= new <= 5 and view["setup"]["step"] is None and agents == ["Claude Code", "Pi"]
      and janus == [("chats", True), ("runs", True)],
      f"同意后加了文件夹和 Agent 会话（默认读 Janus 的对话和任务 {janus}，再读 {agents} 的目录），收进 {counts}（这一次新收 {new} 条）")
    # Taken off the card as its minus does, Janus's records go and only the sessions here stay,
    # and collecting again (as the quarter hour's collection may be doing meanwhile) does not
    # bring them back.
    change = lambda source, body: press(  # noqa: E731 - a source's card saved with `body`
        ctx, ["open steward", "steward-tab sources", f"steward-source {source} {json.dumps(body, ensure_ascii=False)}"],
        "PUT", f"/api/steward/sources/{source}", body)
    change(sessions["id"], {"janus": []})

    def janus_off():
        s = next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")
        return not any(j["on"] for j in s["janus"]) and s["count"] == 2
    wait(janus_off, "关掉 Janus 的对话和任务，收进的只剩两个会话", 30)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    counts = {s["kind"]: s["count"] for s in ctx.api("GET", "/api/steward?lang=zh")["sources"]}
    c(counts["sessions"] == 2, f"关掉 Janus 的对话和任务后，收进的只剩两个 Agent 目录里的会话，再收一遍也没回来（{counts}）")
    ask(ctx, call("search_items", {"words": "演示"}), call("search_items", {"words": "AgentReplyNotCollected"}),
        call("search_items", {"words": "周报"}), call("search_items", {"words": "PiReplyNotCollected"}))
    reply = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]["text"]
    c("深色" in reply and "周报整理成表格" in reply and "/work/notes" in reply and reply.count("没有找到") == 2,
      f"Claude Code 和 Pi 的会话只收用户说的话，两个 Agent 的回复都搜不到：{reply[:120]}")
    # A second Claude Code profile (`CLAUDE_CONFIG_DIR`) and a second Codex (`CODEX_HOME`), added on
    # the sessions card as the app does, by their own folders and without saying whose: the server
    # works it out from what they hold.
    profile = os.path.join(ctx.host_home, ".claude-work")
    os.makedirs(os.path.join(profile, "projects", "-work-api"), exist_ok=True)
    with open(os.path.join(profile, "projects", "-work-api", "s2.jsonl"), "w") as f:
        f.write(json.dumps({"type": "user", "cwd": "/work/api", "message": {"role": "user", "content": "工作账号：周三前把接口文档发给小李"}}, ensure_ascii=False) + "\n")
    codex = os.path.join(ctx.host_home, "codex-work")
    os.makedirs(os.path.join(codex, "sessions", "2026", "12", "02"), exist_ok=True)
    with open(os.path.join(codex, "sessions", "2026", "12", "02", "rollout-w.jsonl"), "w") as f:
        f.write(json.dumps({"type": "event_msg", "payload": {"type": "user_message", "message": "另一个 Codex：给支付回调补日志"}}, ensure_ascii=False) + "\n")
    sessions = next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")
    records = [{"of": r["of"], "path": r["path"]} for r in sessions["records"]] + [{"path": profile}, {"path": codex}]
    change(sessions["id"], {"records": records})
    wait(lambda: len(next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")["records"]) == 4, "加上另两个目录", 30)
    found = [(r["agent"], r["path"]) for r in next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")["records"]]
    c(found == [("Claude Code", os.path.join(ctx.host_home, ".claude", "projects")), ("Pi", os.path.join(ctx.host_home, ".pi", "agent", "sessions")),
                ("Claude Code", os.path.join(profile, "projects")), ("Codex", os.path.join(codex, "sessions"))],
      f"在应用里加了另一个 Claude Code 和另一个 Codex 的根目录，没说是谁的，服务端认出了是谁、会话记录在哪：{found}")
    code, text = ctx.api_error("PUT", f"/api/steward/sources/{sessions['id']}", {"records": [{"path": folder}]})
    c(code == 400 and "认不出" in text and "Pi" in text, f"选了一个不是 Agent 的目录，服务端拒绝并说要选哪三个的目录（{code}：{text[:80]}）")

    ctx.api("POST", "/api/steward/collect", timeout=60)
    counts = {s["kind"]: s["count"] for s in ctx.api("GET", "/api/steward?lang=zh")["sources"]}
    ask(ctx, call("search_items", {"words": "接口文档"}))
    reply = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]["text"]
    c(counts["sessions"] == 4 and "工作账号" in reply, f"另两个目录的会话也收进来了（{counts}）")
    if apple_apps(ctx):
        system_notifications(ctx, c)
    else:
        code, text = ctx.api_error("POST", "/api/steward/sources", {"kind": "notifications"})
        c(code == 400 and "Mac" in text, f"系统通知只有 Mac 上能收，加的时候被拒绝（{code}：{text}）")
    st = same("应用的信息源和服务端一致", lambda a: [(s["id"], s["count"], s["line"], s["records"], s["janus"], s["apps"]) for s in a["sources"]])
    janus = [(j["label"], j["on"]) for j in next(s for s in st["steward"]["sources"] if s["kind"] == "sessions")["janus"]]
    c(janus == [("Janus 对话", False), ("Janus 任务", False)], f"Agent 会话的卡片最前面是 Janus 自己的对话和任务，关掉的也列着，可以加回：{janus}")
    rows = next(s for s in st["steward"]["sources"] if s["kind"] == "sessions")["janus"]
    c([r["reads"] for r in rows] == ["整个对话，包括 Agent 的回答", "整个任务，包括成员做了什么"]
      and all(r["tag"] == "Janus 数据库" and r["path"].endswith(os.path.join(os.sep, "data", "janus.db")) for r in rows),
      f"Janus 的对话和任务不是目录：标着「Janus 数据库」，写读其中的什么（{rows[0]['tag']} · {rows[0]['reads']}）")
    change(sessions["id"], {"janus": ["chats", "runs"]})
    same_view(ctx, "加回 Janus 的对话和任务", lambda a: [j["on"] for j in next(x for x in a["sources"] if x["kind"] == "sessions")["janus"]],
              "open steward", "steward-tab sources", want=all)
    st = same("应用的「添加」菜单、分组和选目录的说明和服务端一致", lambda a: (a["setup"]["parts"], a["sessions"]))
    parts = st["steward"]["setup"]["parts"]
    mine = parts[0]["items"]
    notifications = [(i["kind"], i["added"], i["sub"]) for p in parts for i in p["items"] if i["kind"] == "notifications"]
    c([(i["kind"], i["added"]) for i in mine] == [("folder", False), ("sessions", False)]
      and mine[1]["sub"] == "加另一个账号的目录…" and mine[1]["source"] == sessions["id"] and sessions["id"] in parts[0]["sources"]
      and notifications == ([("notifications", True, "已添加")] if apple_apps(ctx) else [])
      and all(n in st["steward"]["sessions"]["pick"] for n in ("Claude Code", "Codex", "Pi")),
      f"「添加」菜单：Agent 会话加另一个账号的目录到已有的卡片上，系统通知（只在 Mac 上有）置灰写着「已添加」，选目录的说明列出全部三个 Agent（{parts[:2]}）")
    if app:
        st = app.do("open steward", "steward-tab sources", f"steward-source-open {sessions['id']}", "shot steward-sources")
        c(drawn(app.picture("steward-sources")) and st["stewardTab"] == "sources"
          and st["settings"] is False and sessions["id"] in st["stewardSourcesOpen"],
          "应用：信息源在管家页右边的「信息源」里，不在全局设置里；Agent 会话的卡片展开了它的设置（steward-sources.png）")
    # Trying the model, in Settings › 管家: the answer and how long it took beside the button, not a toast.
    if not app:
        tried = ctx.api("POST", "/api/steward/test", timeout=60)
        c(tried["reply"] and re.fullmatch(r"用时 \d+\.\d 秒", tried["took"]) is not None, f"试连返回模型的回答和用时：{tried}")
    else:
        st = app.until(lambda s: (s.get("stewardTest") or {}).get("ok") is True, "试连有结果", "open settings:steward", "steward-test")
        c(re.fullmatch(r"模型回了「.+」· 用时 \d+\.\d 秒", st["stewardTest"]["text"]) is not None, f"应用：试连的结果写在按钮旁边，带用时：{st['stewardTest']['text']}")
        st = app.do("open settings:steward", "shot steward-model-test")
        c(drawn(app.picture("steward-model-test")) and st["settings"] is True and st["settingsTab"] == "steward" and st["sheets"] == 0,
          "应用：管家的设置是设置里「通用」之后的「管家」一栏，不是管家页上的弹窗（steward-model-test.png）")
    # How hard its model thinks: high unless lowered, picked beside the model among the levels it
    # takes; a model nothing lists the levels of takes the levels most servers take.
    setup = wait(lambda: (s := ctx.api("GET", "/api/steward?lang=zh")["setup"])["thinkings"] and s, "读到模型支持的思考级别", timeout=30)
    c(setup["thinking"] == "high" and [t["label"] for t in setup["thinkings"]] == ["关", "低", "中", "高"] and "多数模型服务支持的级别" in setup["thinkingNote"],
      f"模型的思考级别默认是高，没人写过级别的模型可选关、低、中、高（{setup['thinking']}）")
    code, _ = ctx.api_error("PUT", "/api/steward/settings", {"thinking": "max"})
    c(code == 400, f"模型不支持的级别存不进去（{code}）")
    press(ctx, ["open settings:steward", "steward-thinking medium"], "PUT", "/api/steward/settings", {"thinking": "medium"})
    st = same_view(ctx, "思考级别改成中", lambda a: a["setup"]["thinking"], "open settings:steward", want=lambda t: t == "medium")
    c(ctx.api("GET", "/api/steward?lang=zh")["setup"]["thinking"] == "medium" and st["steward"]["setup"]["thinkings"] == setup["thinkings"],
      "在设置 › 管家里把思考级别改成中，服务端存下了，可选的级别和服务端一致")
    if app:
        app.do("close-sheet")

    ask(ctx,
        call("edit_page", {"page": "我", "kind": "me", "summary": "在做网站改版", "add": [{"section": "身份与工作", "text": "周四要给客户演示网站首页"}]}),
        call("add_follow_up", {"text": "周五前把第三季度营收报表发给王总", "due": "2099-01-01"}))
    view = ctx.api("GET", "/api/steward?lang=zh")
    pages = [(view["wiki"]["me"] or {}).get("name")] + [p["name"] for g in view["wiki"]["groups"] for p in g["top"] + g["rest"]]
    me = wiki_page("我")
    items = [(sec["heading"], i["text"], i["mine"]) for sec in me["sections"] for i in sec["items"]]
    c(pages == ["我"] and items == [("身份与工作", "周四要给客户演示网站首页", True)] and me["summary"] == "在做网站改版" and me["summaryMine"],
      f"用户在对话里说的写进了 Wiki 的「我」，在它的「身份与工作」里，算用户写的（{pages}，{items}）")
    with open(os.path.join(view["wiki"]["path"], "我.md")) as f:
        on_disk = f.read()
    c(on_disk.startswith("# 我\n") and "## 身份与工作\n- 周四要给客户演示网站首页 ^i1" in on_disk,
      "Wiki 的页是 Wiki 文件夹里的 Markdown 文件，种类看它在哪个文件夹（「我」在最上层），条目带 Obsidian 的块 id")
    follow_up = view["followUps"]["open"][0]
    c(len(view["followUps"]["open"]) == 1 and follow_up["text"] == "周五前把第三季度营收报表发给王总" and follow_up["state"] == "open"
      and view["followUps"]["line"] == "1 条要跟进", f"管家记下一条跟进，写着 {view['followUps']['line']}")
    kept = [(k["label"], k["text"]) for k in view["messages"][-1]["kept"]]
    c([k for k, _ in kept] == ["Wiki", "跟进"] and kept[0][1].startswith("「我」") and kept[1][1] == "周五前把第三季度营收报表发给王总",
      f"回复下面列出这次记下的：{kept}")
    st = same("应用的对话、跟进和 Wiki 和服务端一致",
              lambda a: (a["messages"], a["followUps"], a["wiki"]))
    shot(ctx, c, "steward-home", "应用：管家页的对话和右边的「今天」画出来了（steward-home.png）", "open steward", "size 1280x900", "steward-tab today")
    if app:
        c(app.do("steward-full", "shot steward-full")["stewardPanelFull"] is True and app.do("steward-full")["stewardPanelFull"] is False,
          "应用：右边一栏铺满页面，再按一次回到并排（steward-full.png）")
        st = app.do("open steward", "steward-tab followUps", "shot steward-follow-ups")
        c(st["stewardTab"] == "followUps" and drawn(app.picture("steward-follow-ups")), "应用：跟进在右边有自己的一栏（steward-follow-ups.png）")

    # What came later says the follow-up is done: the steward closes it with its grounds, the
    # list says why, and the operations log takes it back.
    ask(ctx, call("close_follow_up", {"id": follow_up["id"], "why": "你说报表今天上午已经发给王总了"}))
    view = ctx.api("GET", "/api/steward?lang=zh")
    closed = next(f for f in view["followUps"]["settled"] if f["id"] == follow_up["id"])
    c(closed["state"] == "closed" and closed["closed"] == "管家关掉：你说报表今天上午已经发给王总了",
      f"管家按后来的信息关掉了这条跟进，列表写着原因：{closed['closed']}")
    shut = next(r for d in view["activity"] for r in d["rows"] if r["kind"] == "跟进" and r["action"] == "undo" and r["line"].startswith("关掉了跟进"))
    c(shut["line"] == "关掉了跟进「周五前把第三季度营收报表发给王总」：你说报表今天上午已经发给王总了",
      f"「操作记录」记下关掉了哪条、为什么：{shut['line']}")
    same("应用的跟进和「操作记录」和服务端一致", lambda a: (a["followUps"], a["activity"]))
    if app:
        st = app.do("open steward", "steward-tab activity", "shot steward-activity")
        c(drawn(app.picture("steward-activity")) and st["stewardTab"] == "activity",
          "应用：「操作记录」画出来了（steward-activity.png）")
    undo = lambda row: press(ctx, ["open steward", f"steward-undo {row['target']}"], "POST", f"/api/steward/activity/{row['target']}/undo")  # noqa: E731
    undo(shut)
    wait(lambda: any(f["id"] == follow_up["id"] for f in ctx.api("GET", "/api/steward?lang=zh")["followUps"]["open"]),
         "撤销后跟进重新打开", 30)
    view = ctx.api("GET", "/api/steward?lang=zh")
    reopened = next(f for f in view["followUps"]["open"] if f["id"] == follow_up["id"])
    c(reopened["closed"] is None, "在应用里撤销：这条跟进重新打开，不再写着管家关掉的原因")
    same("应用显示这一步已撤销", lambda a: [(r["id"], r["undone"]) for d in a["activity"] for r in d["rows"]])

    # Marked done on the follow-ups page, then opened again: each time the app's open and settled
    # lists are the server's.
    lists = lambda a: [(f["id"], f["state"]) for k in ("open", "settled") for f in a["followUps"][k]]
    mark = lambda state: press(ctx, ["open steward", "steward-tab followUps", f"steward-follow-up {follow_up['id']} {state}"],  # noqa: E731
                               "PUT", f"/api/steward/follow-ups/{follow_up['id']}", {"state": state})
    mark("done")
    st = same_view(ctx, "跟进页上标成做完了", lists, want=lambda l: (follow_up["id"], "done") in l)
    c(not st["steward"]["followUps"]["open"], f"标成做完后不在要跟进的里，列在「处理过的」，应用和服务端一致（{lists(st['steward'])}）")
    mark("open")
    st = same_view(ctx, "跟进页上重新打开", lists, want=lambda l: (follow_up["id"], "open") in l)
    c(not st["steward"]["followUps"]["settled"], f"重新打开后回到要跟进的里，「处理过的」空了，应用和服务端一致（{lists(st['steward'])}）")

    # On the follow-ups page the person ignores it. It says so, and the steward cannot note it again;
    # deleted, it is in no list.
    settle = lambda to, state: press(ctx, ["open steward", "steward-tab followUps", f"steward-follow-up {follow_up['id']} {'delete' if to == 'deleted' else to}"],  # noqa: E731
                                     "POST", "/api/steward/follow-ups/settle", {"to": to, "followUps": [{"id": follow_up["id"], "state": state}]})
    settle("dismissed", "open")
    taken = wait(lambda: next((f for f in ctx.api("GET", "/api/steward?lang=zh")["followUps"]["settled"] if f["id"] == follow_up["id"]), None),
                 "跟进页上忽略这条跟进", 30)
    c(taken["state"] == "dismissed" and taken["closed"].startswith("忽略于"), f"忽略后列在「处理过的」，写着 {taken['closed']}")
    ask(ctx, call("add_follow_up", {"text": "周五前把第三季度营收报表发给王总"}))
    view = ctx.api("GET", "/api/steward?lang=zh")
    c(view["followUps"]["open"] == [] and view["followUps"]["line"] == "没有要跟进的", "管家再记同一条被拒绝，没有新的跟进")
    same("应用的跟进页和服务端一致", lambda a: a["followUps"])
    settle("deleted", "dismissed")
    wait(lambda: ctx.api("GET", "/api/steward?lang=zh")["followUps"]["settled"] == [], "删掉的跟进不再列出", 30)
    same("应用的跟进页去掉了删掉的那条", lambda a: a["followUps"])

    ctx.api("POST", "/api/steward/brief", timeout=120)
    ctx.api("PUT", "/api/steward/settings", {"briefOn": True})
    view = ctx.api("GET", "/api/steward?lang=zh")
    brief = view["brief"] or {}
    c(brief.get("text", "").startswith("今日简报：") and brief.get("title") == "今天的简报" and len(view["briefs"]) == 1,
      f"写了今天的简报，在简报列表里：{brief.get('text', '')[:60]}")
    line = next((m for m in view["messages"] if m["kind"] == "brief"), {})
    c(line.get("text") == "写了今天的简报" and (line.get("parts") or {}).get("brief") == brief.get("id"),
      f"对话里有一行「写了今天的简报」，点开是简报页的这一份：{line}")
    c(any(r["action"] == "brief" and r["target"] == brief.get("id") for r in view["activity"][0]["rows"]), "「操作记录」里有写简报这一行，能点过去看")
    same("应用的简报和服务端一致", lambda a: (a["brief"], a["briefs"]))
    if app:
        st = app.until(lambda s: s.get("stewardWikiPage") is not None and s["stewardWikiPage"] == wiki_page("我"),
                       "应用打开的 Wiki 页和服务端一致", "open steward", "steward-tab wiki", "steward-wiki-open 我")
        c(st["stewardTab"] == "wiki" and st["stewardWikiName"] == "我", "应用：「Wiki」打开了「我」这一页")
        app.do("shot steward-wiki", "steward-tab briefs", "shot steward-briefs")
        c(drawn(app.picture("steward-wiki")) and drawn(app.picture("steward-briefs")),
          "应用：「Wiki」（「我」这一页）和简报画出来了（steward-wiki.png、steward-briefs.png）")

    # The person edits the page (as the app's editor saves it): theirs in the history, the new
    # line numbered, and undone from the operations log.
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "我", "base": on_disk, "text": on_disk.replace("^i1\n", "^i1\n- 喜欢简洁的界面\n", 1)})
    me = wiki_page("我")
    items = [(i["id"], i["text"], i["mine"]) for sec in me["sections"] for i in sec["items"]]
    c(items[-1] == ("i2", "喜欢简洁的界面", True) and me["history"][0]["who"] == "你" and me["history"][0]["canUndo"],
      f"用户改的这一页：新的一行编了号，历史写着是你改的，能撤销（{items}）")
    view = ctx.api("GET", "/api/steward?lang=zh")
    edited = next(r for d in view["activity"] for r in d["rows"] if r["kind"] == "Wiki" and r["action"] == "undo" and "你改了这一页" in r["line"])
    undo(edited)
    me = wait(lambda: (lambda p: p if len([i for sec in p["sections"] for i in sec["items"]]) == 1 else None)(
        wiki_page("我")), "撤销用户的修改", 30)
    with open(os.path.join(view["wiki"]["path"], "我.md")) as f:
        c(f.read() == on_disk and me["history"][0]["line"] == "撤销了一次修改", "在应用里撤销这次修改：这一页回到原样，撤销本身也记在历史里")

    # How often it organizes what came in is chosen on the wiki itself, from 15 minutes to 24 hours
    # (half an hour by default), and when it reviews the pages each night (03:00 by default), each
    # in a line saying what it does.
    st = same("应用的归纳间隔和服务端一致", lambda a: a["setup"]["organizeMinutes"])
    choices = [x["label"] for x in st["steward"]["setup"]["organizeChoices"]]
    status = st["steward"]["wiki"]["status"]
    c(st["steward"]["setup"]["organizeMinutes"] == 30
      and choices == ["每 15 分钟", "每 30 分钟", "每小时", "每 2 小时", "每 4 小时", "每 6 小时", "每 8 小时", "每 12 小时", "每 24 小时"],
      f"Wiki 上能选多久归纳一次新内容，默认每 30 分钟：{choices}")
    nights = [x["label"] for x in st["steward"]["setup"]["revisitChoices"]]
    c(st["steward"]["setup"]["revisitAt"] == "03:00" and len(nights) == 24 and nights[3] == "每天 03:00",
      f"Wiki 上能选每天几点回看，整点，默认 03:00：{nights[:4]}…")
    c("没有新内容、也没有到期的文件夹就不调用模型" in status["note"] and "合并重复的" in status["revisitNote"] and "inspect" not in status,
      f"两个选项后面各写着归纳做什么、夜里的回看做什么，回看没有手动的按钮：{status['note']} / {status['revisitNote']}")
    press(ctx, ["open steward", "steward-tab wiki", "steward-organize-minutes 1440", "steward-revisit-at 05:00"],
          "PUT", "/api/steward/settings", {"organizeMinutes": 1440, "revisitAt": "05:00"})
    st = same("应用改了归纳间隔和回看时间，和服务端一致", lambda a: (a["setup"]["organizeMinutes"], a["setup"]["revisitAt"]))
    c((st["steward"]["setup"]["organizeMinutes"], st["steward"]["setup"]["revisitAt"]) == (1440, "05:00"),
      "把归纳新内容设成每 24 小时、回看设成每天 05:00，服务端存下了")
    press(ctx, ["open steward", "steward-tab wiki", "steward-organize-minutes 60"], "PUT", "/api/steward/settings", {"organizeMinutes": 60})
    st = same("应用改了归纳间隔，和服务端一致", lambda a: a["setup"]["organizeMinutes"])
    c(st["steward"]["setup"]["organizeMinutes"] == 60, "把归纳新内容设成每小时，服务端存下了")
    shot(ctx, c, "steward-organize", "应用：Wiki 画出来了，底部没有说明（steward-organize.png）", "open steward", "steward-tab wiki")

    # 「现在归纳」: what came in goes into a page of its kind's folder, marked for the person until
    # they open it; the look's changes and the pages it let be go in the wiki's log.md, and the
    # index lists the page.
    with open(os.path.join(folder, "改版笔记.txt"), "w") as f:
        f.write("这一条值得记下：网站改版下周上线。")
    status = ctx.api("GET", "/api/steward?lang=zh")["wiki"]["status"]
    c(status["action"] == "现在归纳" and status["busy"] is False, f"Wiki 上面一行写着归纳的时间，旁边是「现在归纳」：{status['line']}")
    ctx.api("POST", "/api/steward/organize")
    topic = "主题/看过的新内容"
    log_md = os.path.join(view["wiki"]["path"], "log.md")
    view = wait(lambda: (lambda v: v if os.path.exists(log_md) and not v["wiki"]["status"]["busy"]
                         and any(p["name"] == topic for g in v["wiki"]["groups"] for p in g["top"]) else None)(ctx.api("GET", "/api/steward?lang=zh")),
                "现在归纳写了一页", 60)
    group = next(g for g in view["wiki"]["groups"] if g["kind"] == "topic")
    row = next(p for p in group["top"] if p["name"] == topic)
    c(group["label"] == "主题" and group["count"] == 1 and row["title"] == "看过的新内容" and row["unseen"] is True
      and os.path.exists(os.path.join(view["wiki"]["path"], "主题", "看过的新内容.md")),
      f"「现在归纳」后管家把新内容写进「主题」文件夹的一页，列表上标着你还没看：{row}")
    c(re.fullmatch(r"\d\d:\d\d 归纳过 · 下次：.+", view["wiki"]["status"]["line"]) is not None,
      f"Wiki 上面一行写着刚归纳过和下一次的时间：{view['wiki']['status']['line']}")
    with open(log_md) as f:
        logged = f.read()
    with open(os.path.join(view["wiki"]["path"], "index.md")) as f:
        index = f.read()
    c("「看过的新内容」：新增 1 条" in logged and "没建「猫」：只出现过一次" in logged and "## 主题\n\n- [[看过的新内容]]" in index,
      "这次归纳写进了 Wiki 的 log.md（改了哪页、哪页没建和原因），index.md 列着这一页")
    c(group["fresh"] == "1 新", f"「主题」这一类写着有一页是新的：{group['fresh']}")
    st = same("应用的 Wiki 列表和服务端一致", lambda a: a["wiki"])
    if app:
        # The journal is folded to start with; what the person folds or opens stays so.
        c(app.do("open steward", "steward-tab wiki")["stewardWikiFolded"] == ["journal"], "应用：Wiki 的目录里，只有日记一开始收着")
        shot(ctx, c, "steward-wiki-folded", "应用：收起「主题」，只剩类名、几页新的和总数（steward-wiki-folded.png）", "click 折叠主题")
        c(app.do("open inbox", "open steward", "steward-tab wiki")["stewardWikiFolded"] == ["journal", "topic"], "应用：收起的一类，离开再回来还收着")
        c(app.do("click 展开主题")["stewardWikiFolded"] == ["journal"], "应用：再点一次就展开")
    # Opened, the page is no longer marked.
    page = (app.until(lambda s: s.get("stewardWikiName") == topic and s.get("stewardWikiPage") is not None,
                      "应用打开了新写的一页", "open steward", "steward-tab wiki", f"steward-wiki-open {topic}")["stewardWikiPage"]
            if app else wiki_page(topic))
    refs = [r["n"] for sec in page["sections"] for i in sec["items"] for r in i["refs"]]
    c(page["kind"] == "topic" and page["meta"].startswith("管家改过 · ") and refs == [1] and page["sections"][0]["heading"] == "概述",
      f"这一页的出处标成编号，不露出 id；页头写着谁改的：{page['meta']}")
    view = wait(lambda: (lambda v: v if not any(p["unseen"] for g in v["wiki"]["groups"] for p in g["top"]) else None)(ctx.api("GET", "/api/steward?lang=zh")),
                "打开后不再标着没看", 30)
    same("应用的 Wiki 列表跟着去掉了没看的标记", lambda a: a["wiki"])
    shot(ctx, c, "steward-wiki-topic", "应用：Wiki 左边按种类分组、带图标，右边是新写的一页（steward-wiki-topic.png）", "open steward", "steward-tab wiki", f"steward-wiki-open {topic}")

    # What the app tells the person comes in at the top right, worded by the server.
    st = press(ctx, ["open steward", "steward-tab sources", "steward-collect", "shot steward-notice"], "POST", "/api/steward/collect")
    told = st["toast" if app else "note"] or ""
    c(re.fullmatch(r"收进 \d+ 条新内容|没有新内容", told) is not None, f"「现在收一遍」之后说收进了几条：「{told}」")
    if app:
        c(drawn(app.picture("steward-notice")), "应用：右上角的通知写着服务端给的这一句（steward-notice.png）")
    st = same("「现在收一遍」收完后按钮回来，和服务端一致", lambda a: a["look"])
    c(st["steward"]["look"] == {"label": "现在收一遍", "busy": False} and st["steward"]["working"] is None,
      "收完之后「现在收一遍」又能点；收集不算对话里的 Agent 在干活，对话里不写")
    # When the brief is written: the time at the top of the daily brief opens a panel with it,
    # saved by 「保存」; the switch beside it only pauses, and the time stays.
    daily = lambda a: (a["setup"]["briefOn"], a["setup"]["briefAt"], a["briefRows"][0])  # noqa: E731
    c(daily(st["steward"])[2]["kind"] == "daily" and st["steward"]["briefRows"][0]["line"] == "每天 08:30", "简报页左边第一份是每日简报，写着「每天 08:30」")
    press(ctx, ["open steward", "steward-tab briefs", "steward-schedule open", "steward-brief-at 07:45"], "PUT", "/api/steward/settings", {"briefAt": "07:45"})
    st = same("应用改了简报时间，和服务端一致", daily)
    c(st["steward"]["setup"]["briefAt"] == "07:45" and st["steward"]["briefRows"][0]["line"] == "每天 07:45",
      "把每天写简报的时间改成 07:45，服务端存下了，左边跟着改")
    if app:
        c(st["stewardScheduleOpen"] is True and st["settings"] is False, "应用：改时间在简报页的面板上，不在设置里")
    press(ctx, ["open steward", "steward-brief-at off", "steward-schedule"], "PUT", "/api/steward/settings", {"briefOn": False})
    st = same("应用关掉了每日简报，和服务端一致", daily)
    c(st["steward"]["setup"]["briefOn"] is False and st["steward"]["briefRows"][0]["line"] == "每天 07:45 · 已暂停",
      f"开关关掉后不再每天写，左边写着「已暂停」，时间还留着（{st['steward']['briefRows'][0]['line']}）")
    c(ctx.api_error("PUT", "/api/steward/settings", {"briefAt": ""})[0] == 400, "时间不能存成空的")

    # A brief deleted from the briefs page is gone, but 记录 still says it was written.
    press(ctx, ["open steward", "steward-tab briefs", f"steward-drop-brief {brief['id']}"], "DELETE", f"/api/steward/briefs/{brief['id']}")
    st = same("应用删了简报，和服务端一致", lambda a: (a["briefs"], a["brief"]))
    view = ctx.api("GET", "/api/steward?lang=zh")
    wrote = [r for d in view["activity"] for r in d["rows"] if r["kind"] == "简报"]
    c(st["steward"]["briefs"] == [] and wrote and wrote[0]["line"].endswith("（已删除）") and wrote[0]["action"] is None,
      f"在简报页删掉了今天的简报，「操作记录」里还记着：{wrote[0]['line'] if wrote else None}")

    # A picture pasted into the conversation as ⌘V does, sent alone with the send key: the model
    # is shown it, and the app draws it from the server's address for it.
    pic = os.path.join(ctx.path("steward-picture"), "截图.png")
    with open(pic, "wb") as f:
        f.write(PNG)
    before = len(ctx.api("GET", "/api/steward?lang=zh")["messages"])
    if app:
        app.do("open steward", "steward-tab", f"paste {pic}", "press command-return")
    else:
        ask_steward(ctx.api, "", [{"data": base64.b64encode(PNG).decode(), "name": "截图.png"}])
    wait(lambda: len(ctx.api("GET", "/api/steward?lang=zh")["messages"]) >= before + 2, "图片那条回答了", 60)
    start = json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))
    sent = next(m for m in reversed(ctx.api("GET", "/api/steward?lang=zh")["messages"]) if m["kind"] == "user")
    c([i["mimeType"] for i in start["images"]] == ["image/png"] and start["prompt"] == "[图片 1 张]",
      f"贴进对话框的图片随这条发给了模型（{[i['mimeType'] for i in start['images']]}，提示「{start['prompt']}」）")
    _, served, headers = ctx.api("GET", sent["images"][0]["url"], raw=True) if sent["images"] else (0, b"", {})
    kind = {k.lower(): v for k, v in headers.items()}.get("content-type")
    c(served == PNG and kind == "image/png", f"服务端按消息里的地址给出这张图片（{len(served)} 字节，{kind}）")
    st = same("应用里带图片的消息和服务端一致", lambda a: a["messages"])
    if app:
        app.do("open steward", "shot steward-picture")
        c(drawn(app.picture("steward-picture")) and st["steward"]["messages"][-2]["images"] == sent["images"],
          "应用：对话里那条消息画着图片的缩略图（steward-picture.png）")

    if app:
        large_images(ctx, c, sent)

    # A long conversation folded into a summary (the sidecar's `compacted`): the next answer goes
    # on from it and what came after, and the conversation shows where it was folded, worded by
    # the server.
    ask(ctx, "compact 用户提过周四要给客户演示，还有季度报表")
    ask(ctx, "摘要之后的一句")
    start = json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))
    c(start["summary"] == "用户提过周四要给客户演示，还有季度报表" and [h["text"] for h in start["history"]][:1] == ["compact 用户提过周四要给客户演示，还有季度报表"],
      f"写成摘要之后再问，带着摘要和摘要之后的对话（{len(start['history'])} 条），更早的不再逐句带上")
    st = same("应用里对话的摘要行和服务端一致", lambda a: a["messages"])
    row = next((m for m in st["steward"]["messages"] if m["kind"] == "summary"), None)
    c(row is not None and row["line"] == "之前的对话已写成摘要" and "清空对话时一起清掉" in row["detail"],
      f"对话里在摘要处有一行「{row and row['line']}」，点开写着服务端给的说明和摘要")
    shot(ctx, c, "steward-summary", "应用：对话里画着摘要那一行（steward-summary.png）", "open steward", "steward-tab")

    # The conversation's agent stays from one message to the next, and a message written in the
    # app while it answers goes into that run: the run's one answer answers both.
    agent = start["pid"]
    go = os.path.join(ctx.path("steward-steer"), "go")
    # Half way the model's provider fails, and the run waits for it.
    failing = 'waiting {"message": "502", "status": 502, "passing": true, "tries": 1, "reason": "502", "ms": 1000}'
    slow = threading.Thread(target=ask, args=(ctx, f"wait {go}-first\n{failing}\nwait {go}"))
    slow.start()
    wait(lambda: ctx.api("GET", "/api/steward?lang=zh")["working"] is not None, "管家在回答", 30)
    c(isinstance(ctx.api("GET", "/api/steward?lang=zh")["workingSince"], int), "管家回答时，视图里写着这一轮从什么时候开始")
    # While it answers, the conversation counts how long it has been thinking.
    if app:
        st = app.until(lambda s: re.fullmatch(r"正在想… · [1-9]\d* 秒", s.get("stewardWorking") or "") is not None,
                       "应用：正在想后面带着已用的时间", "open steward", "steward-tab", timeout=30)
        app.do("shot steward-thinking")
        c(drawn(app.picture("steward-thinking")),
          f"应用：管家回答时对话里写着想了多久（{st['stewardWorking']}），从服务端给的开始时间算起（steward-thinking.png）")
    open(f"{go}-first", "w").close()
    waits = "模型的服务商出错了，等它恢复就接着做…"
    wait(lambda: ctx.api("GET", "/api/steward?lang=zh")["working"] == waits, "等服务商恢复时写着在等什么", 30)
    c(ctx.api("GET", "/api/steward?lang=en")["working"] == "The model's provider is failing; going on once it recovers…", "英文也写着")
    if app:
        st = app.until(lambda s: (s.get("stewardWorking") or "").startswith(waits), "应用：写着在等服务商恢复", "open steward", "steward-tab", timeout=30)
        app.do("shot steward-waits")
        c(drawn(app.picture("steward-waits")), f"应用：等服务商恢复时写着「{st['stewardWorking']}」，还能再发消息（steward-waits.png）")
    before = len(ctx.api("GET", "/api/steward?lang=zh")["messages"])
    added = None
    if app:
        app.do("open steward", "steward-tab", "steward-draft 回答的时候再补一句", "press command-return")
    else:
        added = threading.Thread(target=ask, args=(ctx, "回答的时候再补一句"))
        added.start()
    wait(lambda: len(ctx.api("GET", "/api/steward?lang=zh")["messages"]) == before + 1, "补的那句进了对话", 30)
    time.sleep(0.5)
    open(go, "w").close()
    slow.join(120)
    if added:
        added.join(120)
    wait(lambda: ctx.api("GET", "/api/steward?lang=zh")["working"] is None, "回答完了", 60)
    msgs = ctx.api("GET", "/api/steward?lang=zh")["messages"]
    tail = [(m["kind"], m["text"]) for m in msgs[-3:]]
    start = json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))
    c(tail[0][0] == "user" and tail[1] == ("user", "回答的时候再补一句") and tail[2][0] == "reply"
      and start["prompt"] == "回答的时候再补一句" and start["pid"] == agent,
      f"管家回答时补的一句进了同一轮，一条回答答了两句（{[k for k, _ in tail]}），还是同一个 Agent")
    st = same("应用里插进来的那句和服务端一致", lambda a: a["messages"])
    c([m["text"] for m in st["steward"]["messages"][-2:]] == [tail[1][1], tail[2][1]], "对话里补的那句后面跟着这一轮的回答")
    shot(ctx, c, "steward-steer", "应用：补了一句的对话画出来了（steward-steer.png）", "open steward", "steward-tab")

    # Clearing the conversation: its messages go and are not sent again; what it kept stays. The
    # pages are read just before (an organizing pass of its own may have added one since the last
    # read), and every one of them is still there after: one more may come meanwhile.
    pages = lambda v: {p["name"] for g in v["wiki"]["groups"] for p in g["top"] + g["rest"]} | {(v["wiki"]["me"] or {}).get("name")}
    kept = pages(ctx.api("GET", "/api/steward?lang=zh"))
    press(ctx, ["open steward", "steward-tab", "steward-clear"], "DELETE", "/api/steward/messages")
    st = same("应用清空了对话，和服务端一致", lambda a: a["messages"])
    left = pages(ctx.api("GET", "/api/steward?lang=zh"))
    c(st["steward"]["messages"] == [] and kept <= left and len(kept) > 1,
      f"清空了对话，Wiki 还在（清空前 {sorted(kept, key=str)}，清空后 {sorted(left, key=str)}）")
    ask(ctx, "清空之后的第一句")
    start = json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))
    history = start["history"]
    c(all("周四要给客户演示" not in h["text"] and "季度报表" not in h["text"] for h in history) and start["summary"] is None,
      f"清空之后再问，之前的对话和它的摘要都不再带上（带了 {len(history)} 条）")

    # Its name, set in Settings › 管家: the sidebar and its pages say it; emptied, it is Janus again.
    press(ctx, ["open steward", "steward-name 小周"], "PUT", "/api/steward/settings", {"name": "小周"})
    st = same("应用里管家改了名字，和服务端一致", lambda a: (a["name"], a["setup"]["name"]))
    c(st["steward"]["name"] == "小周", "设置里把管家改名「小周」，服务端存下了")
    press(ctx, ["open steward", "steward-name"], "PUT", "/api/steward/settings", {"name": ""})
    st = same("应用里管家的名字清空，和服务端一致", lambda a: a["name"])
    c(st["steward"]["name"] == "Janus", "名字清空后又叫 Janus")
