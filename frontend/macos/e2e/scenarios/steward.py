"""The steward (docs/domains/20261202-steward.md): set up, sources, what its agent does
through its tools, and approving folder changes, with a stand-in sidecar in place of the pi SDK
(backend/testdata/fake_pi.py), run by the release build's own launch path."""

import hashlib
import json
import os
import re
import plistlib
import sqlite3
import time
from urllib.parse import quote

from app import drawn
from lib import ROOT, wait
from scenarios import scenario

# A 1×1 PNG: what a pasted screenshot looks like to Janus.
PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d4948445200000001000000010806000000"
    "1f15c4890000000d49444154789c6360f8cf00000301010018dd8db4000000"
    "0049454e44ae426082")

FAKE_PI = os.path.join(ROOT, "backend", "testdata", "fake_pi.py")
SIDECAR = os.path.join(ROOT, "backend", "steward")


def stand_in_sidecar(home, python, lines=None):
    """The sidecar as Janus finds it installed (`cache/steward/<version>/`, its marker written):
    a script for Janus's Node that hands stdio to fake_pi.py, so no npm install runs. The version is
    computed as `steward::sidecar::version` does. `lines` is a lines file for fake_pi.py."""
    h = hashlib.sha256()
    for name in ("sidecar.mjs", "package.json", "package-lock.json"):
        with open(os.path.join(SIDECAR, name), "rb") as f:
            h.update(f.read())
        h.update(b"\0")
    d = os.path.join(home, "cache", "steward", h.hexdigest()[:12])
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "sidecar.mjs"), "w") as f:
        f.write("// Stand-in steward sidecar for Janus's end-to-end test.\n"
                "import { spawnSync } from 'node:child_process';\n"
                f"const r = spawnSync({json.dumps(python)}, {json.dumps([FAKE_PI] + ([lines] if lines else []))}, {{ stdio: 'inherit' }});\n"
                "process.exit(r.status === null ? 1 : r.status);\n")
    with open(os.path.join(d, ".janus-sidecar.json"), "w") as f:
        f.write("{}")


def notification_db(path, rows, ago=300):
    """Notification Center's database as macOS keeps it (the tables and columns Janus reads; each
    notification a binary property list, with its own id): `rows` are (app, title, body),
    delivered `ago` seconds ago, a second apart; added to the rows already there."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    db = sqlite3.connect(path)
    db.executescript("CREATE TABLE IF NOT EXISTS app (app_id INTEGER PRIMARY KEY, identifier VARCHAR);"
                     "CREATE TABLE IF NOT EXISTS record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, request_date REAL,"
                     " request_last_date REAL, delivered_date REAL, presented Bool, style INTEGER, snooze_fire_date REAL);")
    for i, (app, title, body) in enumerate(rows):
        row = db.execute("SELECT app_id FROM app WHERE identifier = ?", (app,)).fetchone()
        app_id = row[0] if row else db.execute("INSERT INTO app (identifier) VALUES (?)", (app,)).lastrowid
        data = plistlib.dumps({"app": app, "req": {"titl": title, "body": body}}, fmt=plistlib.FMT_BINARY)
        delivered = time.time() - 978307200 - ago + i
        db.execute("INSERT INTO record (app_id, uuid, data, delivered_date) VALUES (?, ?, ?, ?)", (app_id, os.urandom(16), data, delivered))
    db.commit()
    db.close()


def ask(ctx, *lines):
    """A message to the steward: each line one tool call of the stand-in."""
    return ctx.api("POST", "/api/steward/messages", {"text": "\n".join(lines)}, timeout=120)


def call(tool, args):
    return f"call {tool} {json.dumps(args, ensure_ascii=False)}"


@scenario("steward", budget=100)
def steward(ctx, c):
    """管家：应用里先选模型、再同意读取，密钥不出现在任何返回里；加文件夹和 Agent 会话两个信息源并收集，会话只收用户说的话；管家经工具把用户说的写进 Wiki 的「我」、记一条跟进，回答下列出记下的；后来的话说这件事办完了，管家关掉这条跟进并写明原因，从「操作记录」撤销后重新打开；管家不再整理文件夹；简报在简报页看，每天几点写也在简报页改；信息源、Wiki 和操作记录在管家页的「上下文」上，三张卡片的数字是服务端写的；用户改了 Wiki 的一页，历史写着是用户改的，从操作记录撤销后放回原样；「现在整理」把新内容写进「主题」文件夹的一页，列表上标着没看、打开后去掉，这次整理记进 Wiki 的 log.md，index.md 列着这一页；整理间隔在 Wiki 上改；名字、模型在设置 › 管家里改，没起名字叫 Janus；系统通知的应用设成「主动判断」后，用户空闲时管家判断来的事，急的主动告诉、其余不打扰，通知信息源的卡片写着今天的数字，主动提醒的开关和安静时段也在这张卡片上；应用显示的每一块都和服务端的视图一致"""
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    wiki_page = lambda name: ctx.api("GET", f"/api/steward/wiki/page?name={quote(name)}&lang=zh")
    same = lambda what, pick: app.until(lambda s: s.get("steward") is not None and pick(s["steward"]) == pick(ctx.api("GET", "/api/steward?lang=zh")), what, "open steward")

    st = same("应用的管家页从第一步开始", lambda a: a["setup"]["step"])
    c(st["steward"]["setup"]["step"] == "model" and "steward" in st["screen"], "应用打开管家页，先选模型")
    c(st["steward"]["setup"]["briefAt"] == "08:30", "没设过时默认每天 08:30 写简报（选模型这一步不再问）")
    c(st["steward"]["name"] == "Janus", "没起名字时管家叫 Janus")
    same("应用的接口类型选项和服务端一致", lambda a: a["setup"]["apis"])
    c([a["label"] for a in st["steward"]["setup"]["apis"]] == ["OpenAI Chat Completions（/chat/completions）", "OpenAI Responses（/responses）", "Anthropic Messages（/messages）"],
      "接口类型写明是哪种格式、请求哪个路径")
    app.do("open steward", "shot steward-model")
    c(drawn(app.picture("steward-model")), "应用：选模型这一步画出来了（steward-model.png）")

    # The service writes the daily brief by itself once the steward is set up, it is past 08:30
    # and today has none (checked every minute, from 90 s after it starts). In a full run the
    # server has been up for minutes, so that brief could land beside the one asked for below;
    # it stays off until today's brief is written, and 08:30 comes back for the briefs page.
    ctx.api("PUT", "/api/steward/settings", {"briefAt": ""})
    key = "sk-e2e-steward-0123456789"
    ctx.api("PUT", "/api/steward/settings", {"api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": key})
    view = ctx.api("GET", "/api/steward?lang=zh")
    c(view["setup"]["step"] == "consent" and view["setup"]["keySet"] and key not in json.dumps(view), "存了模型和密钥后到「同意读取」；视图只说密钥已保存，不带密钥本身")
    c(ctx.api_error("POST", "/api/steward/collect")[0] == 400, "没同意之前不收集")
    same("应用到了「同意读取」", lambda a: a["setup"]["step"])
    app.do("open steward", "shot steward-consent")
    c(drawn(app.picture("steward-consent")), "应用：隐私说明和同意画出来了（steward-consent.png）")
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
                     {"type": "assistant", "cwd": "/work/site", "message": {"role": "assistant", "content": [{"type": "text", "text": "AGENT-REPLY-NOT-COLLECTED"}]}}):
            f.write(json.dumps(line, ensure_ascii=False) + "\n")
    # Pi keeps a session per file, the first line saying where it ran.
    pi = os.path.join(ctx.host_home, ".pi", "agent", "sessions", "--work-notes--")
    os.makedirs(pi, exist_ok=True)
    with open(os.path.join(pi, "2026-12-02T08-00-00-000Z_p1.jsonl"), "w") as f:
        for line in ({"type": "session", "version": 3, "id": "p1", "cwd": "/work/notes"},
                     {"type": "message", "message": {"role": "user", "content": [{"type": "text", "text": "把这周的周报整理成表格"}]}},
                     {"type": "message", "message": {"role": "assistant", "content": [{"type": "text", "text": "PI-REPLY-NOT-COLLECTED"}]}}):
            f.write(json.dumps(line, ensure_ascii=False) + "\n")
    ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    ctx.api("POST", "/api/steward/sources", {"kind": "sessions"})
    new = ctx.api("POST", "/api/steward/collect", timeout=60)["new"]
    view = ctx.api("GET", "/api/steward?lang=zh")
    counts = {s["kind"]: s["count"] for s in view["sources"]}
    sessions = next(s for s in view["sources"] if s["kind"] == "sessions")
    agents = [r["agent"] for r in sessions["records"]]
    janus = [(j["of"], j["on"]) for j in sessions["janus"]]
    # Other scenarios share the server and may have chats and teams of their own: those are read
    # too, so the count is at least the two sessions here.
    c(new >= 5 and counts["folder"] == 3 and counts["sessions"] >= 2 and view["setup"]["step"] is None and agents == ["Claude Code", "Pi"]
      and janus == [("chats", True), ("teams", True)],
      f"同意后加了文件夹和 Agent 会话（默认读 Janus 的对话和团队 {janus}，再读 {agents} 的目录），收进 {new} 条（{counts}）")
    # Taken off the card as its minus does, Janus's records go and only the sessions here stay.
    app.do("open steward", "steward-page sources", f"steward-source {sessions['id']} {json.dumps({'janus': []})}")
    wait(lambda: not any(j["on"] for j in next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")["janus"]),
         "关掉 Janus 的对话和团队", 30)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    counts = {s["kind"]: s["count"] for s in ctx.api("GET", "/api/steward?lang=zh")["sources"]}
    c(counts["sessions"] == 2, f"关掉 Janus 的对话和团队后，收进的只剩两个 Agent 目录里的会话（{counts}）")
    ask(ctx, call("search_items", {"words": "演示"}), call("search_items", {"words": "AGENT-REPLY-NOT-COLLECTED"}),
        call("search_items", {"words": "周报"}), call("search_items", {"words": "PI-REPLY-NOT-COLLECTED"}))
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
    app.do("open steward", "steward-page sources", f"steward-source {sessions['id']} {json.dumps({'records': records}, ensure_ascii=False)}")
    wait(lambda: len(next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")["records"]) == 4, "加上另两个目录", 30)
    found = [(r["agent"], r["path"]) for r in next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "sessions")["records"]]
    c(found == [("Claude Code", os.path.join(ctx.host_home, ".claude", "projects")), ("Pi", os.path.join(ctx.host_home, ".pi", "agent", "sessions")),
                ("Claude Code", os.path.join(profile, "projects")), ("Codex", os.path.join(codex, "sessions"))],
      f"在应用里加了另一个 Claude Code 和另一个 Codex 的根目录，没说是谁的，服务端认出了是谁、会话记录在哪：{found}")
    code, text = ctx.api_error("PUT", f"/api/steward/sources/{sessions['id']}", {"records": [{"path": folder}]})
    c(code == 400 and "认不出" in text and "Pi" in text, f"选了一个不是 Agent 的目录，服务端拒绝并说要选哪三个的目录（{code}：{text[:80]}）")

    # System notifications: the card lists the apps Notification Center has notifications of (never
    # Janus itself, whose banners would come back); only the ticked one is collected.
    usernoted = os.path.join(ctx.host_home, "Library", "Group Containers", "group.com.apple.usernoted", "db2", "db")
    notification_db(usernoted, [
        ("com.tencent.xinwechat", "王总", "明天上午十点开会，带上季度报表"),
        ("com.tencent.xinwechat", "小李", "接口文档收到了吗"),
        ("com.apple.mobilesms", "银行", "验证码 123456"),
        ("io.github.duoyuli.janus", "Janus", "Janus 有一件事告诉你"),
    ])
    note = ctx.api("POST", "/api/steward/sources", {"kind": "notifications"})
    served = ctx.api("GET", f"/api/steward/sources/{note['id']}/apps")["apps"]
    st = app.until(lambda s: (s.get("notificationApps") or {}).get(note["id"], {}).get("apps") is not None,
                   "系统通知的卡片读出有通知的应用", "open steward", "steward-page sources")
    c(st["notificationApps"][note["id"]]["apps"] == served == [{"app": "com.tencent.xinwechat", "count": 2}, {"app": "com.apple.mobilesms", "count": 1}],
      f"应用：系统通知的卡片直接列出有通知的应用和条数，和服务端一致，没有 Janus 自己：{served}")
    app.do("open steward", f"steward-notice-app {note['id']} com.tencent.xinwechat collect")
    wait(lambda: [(a["app"], a["tier"]) for a in next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["id"] == note["id"])["apps"]]
         == [("com.tencent.xinwechat", "collect")], "勾上微信：只收集", 30)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    view = ctx.api("GET", "/api/steward?lang=zh")
    counts = {s["kind"]: s["count"] for s in view["sources"]}
    ask(ctx, call("search_items", {"words": "季度报表"}), call("search_items", {"words": "验证码"}), call("search_items", {"words": "接口文档"}))
    reply = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]["text"]
    c(counts["notifications"] == 2 and counts["sessions"] == 4 and "王总" in reply and "验证码" not in reply.split("\n")[1] and "工作账号" in reply,
      f"只收了勾上的微信的通知，没勾的信息和 Janus 自己的通知没收；另两个目录的会话也收进来了（{counts}）")
    # Notifications are read on their own every minute of the steward's, without a look asked
    # for; the shared server's minute is 2 seconds (`product.SHORT_WAITS`).
    notification_db(usernoted, [("com.tencent.xinwechat", "王总", "改到下午三点")])
    count = lambda: next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["kind"] == "notifications")["count"]
    c(wait(lambda: count() == 3, "自动读一次系统通知", 30), "新来的一条微信通知自己收进来了，没有点「现在看一遍」")
    st = same("应用的信息源和服务端一致", lambda a: [(s["id"], s["count"], s["line"], s["records"], s["janus"], s["apps"]) for s in a["sources"]])
    janus = [(j["label"], j["on"]) for j in next(s for s in st["steward"]["sources"] if s["kind"] == "sessions")["janus"]]
    c(janus == [("Janus 对话", False), ("Janus 团队", False)], f"Agent 会话的卡片最前面是 Janus 自己的对话和团队，关掉的也列着，可以加回：{janus}")
    rows = next(s for s in st["steward"]["sources"] if s["kind"] == "sessions")["janus"]
    c([r["reads"] for r in rows] == ["你在对话里发的消息", "团队的目标和你之后发的消息"]
      and all(r["tag"] == "Janus 数据库" and r["path"].endswith("/data/janus.db") for r in rows),
      f"Janus 的对话和团队不是目录：标着「Janus 数据库」，写读其中的什么（{rows[0]['tag']} · {rows[0]['reads']}）")
    app.do("open steward", "steward-page sources", f"steward-source {sessions['id']} {json.dumps({'janus': ['chats', 'teams']})}")
    st = app.until(lambda s: all(j["on"] for j in next(x for x in s["steward"]["sources"] if x["kind"] == "sessions")["janus"]),
                   "加回 Janus 的对话和团队", "open steward", "steward-page sources")
    st = same("应用的「添加」菜单、分组和选目录的说明和服务端一致", lambda a: (a["setup"]["parts"], a["sessions"]))
    parts = st["steward"]["setup"]["parts"]
    mine, notices = parts[0]["items"], parts[1]["items"][0]
    c([(i["kind"], i["added"]) for i in mine] == [("folder", False), ("sessions", False)]
      and mine[1]["sub"] == "加另一个账号的目录…" and mine[1]["source"] == sessions["id"] and sessions["id"] in parts[0]["sources"]
      and (notices["kind"], notices["added"], notices["sub"]) == ("notifications", True, "已添加")
      and all(n in st["steward"]["sessions"]["pick"] for n in ("Claude Code", "Codex", "Pi")),
      f"「添加」菜单：Agent 会话加另一个账号的目录到已有的卡片上，系统通知置灰写着「已添加」，选目录的说明列出全部三个 Agent（{parts[:2]}）")
    st = app.do("open steward", "steward-page sources", f"steward-source-open {sessions['id']}", "shot steward-sources")
    c(drawn(app.picture("steward-sources")) and st["stewardPage"] == "context" and st["stewardContext"] == "sources"
      and st["settings"] is False and st["stewardSourcesOpen"] == [sessions["id"]],
      "应用：信息源在管家页「上下文」的「信息源」里，不在全局设置里；Agent 会话的卡片展开了它的设置（steward-sources.png）")
    # Trying the model, in Settings › 管家: the answer and how long it took beside the button, not a toast.
    st = app.until(lambda s: (s.get("stewardTest") or {}).get("ok") is True, "试连有结果", "open settings:steward", "steward-test")
    c(re.fullmatch(r"模型回了「.+」· 用时 \d+\.\d 秒", st["stewardTest"]["text"]) is not None, f"应用：试连的结果写在按钮旁边，带用时：{st['stewardTest']['text']}")
    st = app.do("open settings:steward", "shot steward-model-test")
    c(drawn(app.picture("steward-model-test")) and st["settings"] is True and st["settingsTab"] == "steward" and st["sheets"] == 0,
      "应用：管家的设置是设置里「通用」之后的「管家」一栏，不是管家页上的弹窗（steward-model-test.png）")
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
    follow_up = view["today"]["followUps"][0]
    c(len(view["today"]["followUps"]) == 1 and follow_up["text"] == "周五前把第三季度营收报表发给王总" and not follow_up["done"], "管家记下一条跟进")
    kept = [(k["label"], k["text"]) for k in view["messages"][-1]["kept"]]
    c([k for k, _ in kept] == ["Wiki", "跟进"] and kept[0][1].startswith("「我」") and kept[1][1] == "周五前把第三季度营收报表发给王总",
      f"回复下面列出这次记下的：{kept}")
    c("propose_folder_changes" not in json.dumps(view) and "proposals" not in view["today"], "管家不再整理文件夹：没有整理方案，也没有「等你批」")
    st = same("应用的主页（对话、跟进、Wiki）和上下文的三张卡片和服务端一致",
              lambda a: (a["messages"], a["today"]["followUps"], a["wiki"], a["glance"], a["context"]))
    reading = sum(1 for s in st["steward"]["sources"] if s["enabled"])
    c(st["steward"]["context"]["wiki"] == "1 页" and st["steward"]["context"]["sources"] == f"{reading} 个在读",
      f"上下文的卡片写着在读几个、Wiki 有几页：{st['steward']['context']}")
    app.do("open steward", "steward-page home", "shot steward-home")
    c(drawn(app.picture("steward-home")), "应用：主页（对话卡片，卡片头下是跟进）画出来了（steward-home.png）")

    # What came later says the follow-up is done: the steward closes it with its grounds, the
    # list says why, and the operations log takes it back.
    ask(ctx, call("close_follow_up", {"id": follow_up["id"], "why": "你说报表今天上午已经发给王总了"}))
    view = ctx.api("GET", "/api/steward?lang=zh")
    closed = next(f for f in view["today"]["followUps"] if f["id"] == follow_up["id"])
    c(closed["done"] and closed["closed"] == "管家关掉：你说报表今天上午已经发给王总了",
      f"管家按后来的信息关掉了这条跟进，列表写着原因：{closed['closed']}")
    shut = next(r for d in view["log"] for r in d["rows"] if r["kind"] == "跟进" and r["action"] == "undo" and r["line"].startswith("关掉了跟进"))
    c(shut["line"] == "关掉了跟进「周五前把第三季度营收报表发给王总」：你说报表今天上午已经发给王总了",
      f"「操作记录」记下关掉了哪条、为什么：{shut['line']}")
    same("应用的跟进和「操作记录」和服务端一致", lambda a: (a["today"]["followUps"], a["log"]))
    st = app.do("open steward", "steward-page log", "shot steward-log")
    c(drawn(app.picture("steward-log")) and st["stewardPage"] == "context" and st["stewardContext"] == "log",
      "应用：「上下文」的「操作记录」画出来了（steward-log.png）")
    app.do("open steward", f"steward-undo {shut['target']}")
    wait(lambda: not next(f for f in ctx.api("GET", "/api/steward?lang=zh")["today"]["followUps"] if f["id"] == follow_up["id"])["done"],
         "撤销后跟进重新打开", 30)
    view = ctx.api("GET", "/api/steward?lang=zh")
    reopened = next(f for f in view["today"]["followUps"] if f["id"] == follow_up["id"])
    c(reopened["closed"] is None, "在应用里撤销：这条跟进重新打开，不再写着管家关掉的原因")
    same("应用显示这一步已撤销", lambda a: [(r["id"], r["undone"]) for d in a["log"] for r in d["rows"]])

    ctx.api("POST", "/api/steward/brief", timeout=120)
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "08:30"})
    view = ctx.api("GET", "/api/steward?lang=zh")
    brief = view["brief"] or {}
    c(brief.get("text", "").startswith("今日简报：") and brief.get("title") == "今天的简报" and len(view["briefs"]) == 1,
      f"写了今天的简报，在简报列表里：{brief.get('text', '')[:60]}")
    c(all(m["kind"] != "brief" for m in view["messages"]), "简报不进对话，在简报页看")
    c(any(r["action"] == "brief" and r["target"] == brief.get("id") for r in view["log"][0]["rows"]), "「操作记录」里有写简报这一行，能点过去看")
    same("应用的简报和服务端一致", lambda a: (a["brief"], a["briefs"]))
    st = app.until(lambda s: s.get("stewardWikiPage") is not None and s["stewardWikiPage"] == wiki_page("我"),
                   "应用打开的 Wiki 页和服务端一致", "open steward", "steward-page wiki", "steward-wiki-open 我")
    c(st["stewardContext"] == "wiki" and st["stewardWikiName"] == "我", "应用：「上下文」的「Wiki」打开了「我」这一页")
    app.do("open steward", "steward-page wiki", "steward-wiki-open 我", "shot steward-wiki", "steward-page briefs", "shot steward-briefs")
    c(drawn(app.picture("steward-wiki")) and drawn(app.picture("steward-briefs")),
      "应用：「上下文」的「Wiki」（「我」这一页）和简报页画出来了（steward-wiki.png、steward-briefs.png）")

    # The person edits the page (as the app's editor saves it): theirs in the history, the new
    # line numbered, and undone from the operations log.
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "我", "base": on_disk, "text": on_disk.replace("^i1\n", "^i1\n- 喜欢简洁的界面\n", 1)})
    me = wiki_page("我")
    items = [(i["id"], i["text"], i["mine"]) for sec in me["sections"] for i in sec["items"]]
    c(items[-1] == ("i2", "喜欢简洁的界面", True) and me["history"][0]["who"] == "你" and me["history"][0]["canUndo"],
      f"用户改的这一页：新的一行编了号，历史写着是你改的，能撤销（{items}）")
    view = ctx.api("GET", "/api/steward?lang=zh")
    edited = next(r for d in view["log"] for r in d["rows"] if r["kind"] == "Wiki" and r["action"] == "undo" and "你改了这一页" in r["line"])
    app.do("open steward", f"steward-undo {edited['target']}")
    me = wait(lambda: (lambda p: p if len([i for sec in p["sections"] for i in sec["items"]]) == 1 else None)(
        wiki_page("我")), "撤销用户的修改", 30)
    with open(os.path.join(view["wiki"]["path"], "我.md")) as f:
        c(f.read() == on_disk and me["history"][0]["line"] == "撤销了一次修改", "在应用里撤销这次修改：这一页回到原样，撤销本身也记在历史里")

    # When the brief is written: a button on the briefs page (not on the home page) saying how it
    # stands opens a panel with the daily brief's switch and time, saved by 「保存」.
    app.do("open steward", "steward-page briefs", "steward-schedule open")
    st = app.until(lambda s: s.get("stewardScheduleOpen") is True, "简报设置的面板打开了", "open steward")
    app.do("open steward", "shot steward-brief-settings")
    c(drawn(app.picture("steward-brief-settings")) and st["steward"]["setup"]["briefLine"] == "每天 08:30" and st["settings"] is False,
      "应用：简报页的按钮写着「每天 08:30」，点开是每日简报的开关和时间，不在设置里（steward-brief-settings.png）")
    app.do("open steward", "steward-schedule")

    # How often it organizes what came in is chosen on the wiki itself, from 15 minutes to 4 hours
    # (half an hour by default), in the line saying what a look and the nightly inspection do.
    st = same("应用的整理间隔和服务端一致", lambda a: a["setup"]["organizeMinutes"])
    choices = [x["label"] for x in st["steward"]["setup"]["organizeChoices"]]
    status = st["steward"]["wiki"]["status"]
    c(st["steward"]["setup"]["organizeMinutes"] == 30 and choices == ["每 15 分钟", "每 30 分钟", "每小时", "每 2 小时", "每 4 小时"],
      f"Wiki 上能选多久整理一次新内容，默认每 30 分钟：{choices}")
    c("没有新内容就不调用模型" in status["note"] and "每天凌晨 3 点巡检" in status["note"] and status["inspect"] == "现在巡检",
      f"间隔后面写着整理做什么、夜里的巡检做什么：{status['note']}")
    app.do("open steward", "steward-page wiki", "steward-organize-minutes 60")
    st = same("应用改了整理间隔，和服务端一致", lambda a: a["setup"]["organizeMinutes"])
    c(st["steward"]["setup"]["organizeMinutes"] == 60, "把整理新内容设成每小时，服务端存下了")
    app.do("open steward", "steward-page wiki", "shot steward-organize")
    c(drawn(app.picture("steward-organize")), "应用：Wiki 上面一行下面是多久整理一次和说明（steward-organize.png）")
    app.do("open steward", "steward-organize-minutes 30")
    same("整理间隔改回每 30 分钟，和服务端一致", lambda a: a["setup"]["organizeMinutes"])

    # 「现在整理」: what came in goes into a page of its kind's folder, marked for the person until
    # they open it; the look's changes and the pages it let be go in the wiki's log.md, and the
    # index lists the page.
    with open(os.path.join(folder, "改版笔记.txt"), "w") as f:
        f.write("这一条值得记下：网站改版下周上线。")
    status = ctx.api("GET", "/api/steward?lang=zh")["wiki"]["status"]
    c(status["action"] == "现在整理" and status["busy"] is False, f"Wiki 上面一行写着整理的时间，旁边是「现在整理」：{status['line']}")
    ctx.api("POST", "/api/steward/organize")
    topic = "主题/看过的新内容"
    log_md = os.path.join(view["wiki"]["path"], "log.md")
    view = wait(lambda: (lambda v: v if os.path.exists(log_md) and not v["wiki"]["status"]["busy"]
                         and any(p["name"] == topic for g in v["wiki"]["groups"] for p in g["top"]) else None)(ctx.api("GET", "/api/steward?lang=zh")),
                "现在整理写了一页", 60)
    group = next(g for g in view["wiki"]["groups"] if g["kind"] == "topic")
    row = next(p for p in group["top"] if p["name"] == topic)
    c(group["label"] == "主题" and group["count"] == 1 and row["title"] == "看过的新内容" and row["unseen"] is True
      and os.path.exists(os.path.join(view["wiki"]["path"], "主题", "看过的新内容.md")),
      f"「现在整理」后管家把新内容写进「主题」文件夹的一页，列表上标着你还没看：{row}")
    c(re.fullmatch(r"\d\d:\d\d 整理过 · 下次 .+", view["wiki"]["status"]["line"]) is not None,
      f"Wiki 上面一行写着刚整理过和下一次的时间：{view['wiki']['status']['line']}")
    with open(log_md) as f:
        logged = f.read()
    with open(os.path.join(view["wiki"]["path"], "index.md")) as f:
        index = f.read()
    c("「看过的新内容」：新增 1 条" in logged and "没建「猫」：只出现过一次" in logged and "## 主题\n\n- [[看过的新内容]]" in index,
      "这次整理写进了 Wiki 的 log.md（改了哪页、哪页没建和原因），index.md 列着这一页")
    st = same("应用的 Wiki 列表和服务端一致", lambda a: a["wiki"])
    st = app.until(lambda s: s.get("stewardWikiName") == topic and s.get("stewardWikiPage") is not None,
                   "应用打开了新写的一页", "open steward", "steward-page wiki", f"steward-wiki-open {topic}")
    page = st["stewardWikiPage"]
    refs = [r["n"] for sec in page["sections"] for i in sec["items"] for r in i["refs"]]
    c(page["kind"] == "topic" and page["meta"].startswith("管家改过 · ") and refs == [1] and page["sections"][0]["heading"] == "概述",
      f"应用：这一页的出处标成编号，不露出 id；页头写着谁改的：{page['meta']}")
    view = wait(lambda: (lambda v: v if not any(p["unseen"] for g in v["wiki"]["groups"] for p in g["top"]) else None)(ctx.api("GET", "/api/steward?lang=zh")),
                "打开后不再标着没看", 30)
    same("应用的 Wiki 列表跟着去掉了没看的标记", lambda a: a["wiki"])
    app.do("open steward", "steward-page wiki", f"steward-wiki-open {topic}", "shot steward-wiki-topic")
    c(drawn(app.picture("steward-wiki-topic")), "应用：Wiki 左边按种类分组、带图标，右边是新写的一页（steward-wiki-topic.png）")

    # 「现在巡检」 (at 03:00 every night on its own): it goes over the pages there are; what it
    # changed goes in log.md and the steward's log, and the page is new to the person again.
    ctx.api("POST", "/api/steward/inspect")
    view = wait(lambda: (lambda v: v if not v["wiki"]["status"]["busy"] and any(r["kind"] == "巡检" for d in v["log"] for r in d["rows"]) else None)(ctx.api("GET", "/api/steward?lang=zh")),
                "现在巡检做完了", 60)
    row = next(r for d in view["log"] for r in d["rows"] if r["kind"] == "巡检")
    with open(log_md) as f:
        logged = f.read()
    c(row["line"] == "巡检了 Wiki：改了 1 处" and re.search(r"## \d{4}-\d\d-\d\d \d\d:\d\d 巡检\n\n- 「看过的新内容」", logged) is not None
      and wiki_page(topic)["summary"] == "巡检时补上的摘要",
      f"「现在巡检」改了「看过的新内容」的摘要，操作记录写着「{row['line']}」，log.md 记下这次巡检")

    # What the app tells the person comes in at the top right, worded by the server.
    st = app.do("open steward", "steward-page sources", "steward-collect", "shot steward-notice")
    c(re.fullmatch(r"收进 \d+ 条新内容|没有新内容", st.get("toast") or "") is not None and drawn(app.picture("steward-notice")),
      f"「现在看一遍」之后右上角的通知写着服务端给的「{st.get('toast')}」（steward-notice.png）")
    app.do("open steward", "steward-brief-at 07:45")
    st = same("应用改了简报时间，和服务端一致", lambda a: (a["setup"]["briefAt"], a["setup"]["briefLine"]))
    c(st["steward"]["setup"]["briefAt"] == "07:45" and st["steward"]["setup"]["briefLine"] == "每天 07:45",
      "在简报设置里把每天写简报的时间改成 07:45 并保存，服务端存下了，按钮跟着改")
    app.do("open steward", "steward-page briefs", "shot steward-brief-time")
    c(drawn(app.picture("steward-brief-time")), "应用：简报页标题旁写着每天几点写（steward-brief-time.png）")
    app.do("open steward", "steward-brief-at off")
    st = same("应用关掉了每日简报，和服务端一致", lambda a: (a["setup"]["briefAt"], a["setup"]["briefLine"]))
    c(st["steward"]["setup"]["briefAt"] == "" and st["steward"]["setup"]["briefLine"] == "每日简报已关闭", "简报设置能关掉每日简报，按钮写「每日简报已关闭」")

    # A brief deleted from the briefs page is gone, but 记录 still says it was written.
    app.do("open steward", "steward-page briefs", f"steward-drop-brief {brief['id']}")
    st = same("应用删了简报，和服务端一致", lambda a: (a["briefs"], a["brief"]))
    view = ctx.api("GET", "/api/steward?lang=zh")
    wrote = [r for d in view["log"] for r in d["rows"] if r["kind"] == "简报"]
    c(st["steward"]["briefs"] == [] and wrote and wrote[0]["line"].endswith("（已删除）") and wrote[0]["action"] is None,
      f"在简报页删掉了今天的简报，「操作记录」里还记着：{wrote[0]['line'] if wrote else None}")

    # A picture pasted into the conversation as ⌘V does, sent alone with the send key: the model
    # is shown it, and the app draws it from the server's address for it.
    pic = os.path.join(ctx.path("steward-picture"), "截图.png")
    with open(pic, "wb") as f:
        f.write(PNG)
    before = len(ctx.api("GET", "/api/steward?lang=zh")["messages"])
    app.do("open steward", "steward-page home", f"paste {pic}", "press command-return")
    wait(lambda: len(ctx.api("GET", "/api/steward?lang=zh")["messages"]) >= before + 2, "图片那条回答了", 60)
    start = json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))
    sent = next(m for m in reversed(ctx.api("GET", "/api/steward?lang=zh")["messages"]) if m["kind"] == "user")
    c([i["mimeType"] for i in start["images"]] == ["image/png"] and start["prompt"] == "[图片 1 张]",
      f"贴进对话框的图片随这条发给了模型（{[i['mimeType'] for i in start['images']]}，提示「{start['prompt']}」）")
    _, served, headers = ctx.api("GET", sent["images"][0]["url"], raw=True) if sent["images"] else (0, b"", {})
    kind = {k.lower(): v for k, v in headers.items()}.get("content-type")
    c(served == PNG and kind == "image/png", f"服务端按消息里的地址给出这张图片（{len(served)} 字节，{kind}）")
    st = same("应用里带图片的消息和服务端一致", lambda a: a["messages"])
    app.do("open steward", "shot steward-picture")
    c(drawn(app.picture("steward-picture")) and st["steward"]["messages"][-2]["images"] == sent["images"],
      "应用：对话里那条消息画着图片的缩略图（steward-picture.png）")

    # Clearing the conversation: its messages go and are not sent again; what it kept stays.
    kept = sum(len(g["top"] + g["rest"]) for g in view["wiki"]["groups"]) + 1
    app.do("open steward", "steward-page home", "steward-clear")
    st = same("应用清空了对话，和服务端一致", lambda a: a["messages"])
    view = ctx.api("GET", "/api/steward?lang=zh")
    c(st["steward"]["messages"] == [] and sum(len(g["top"] + g["rest"]) for g in view["wiki"]["groups"]) + 1 == kept and kept > 1,
      f"清空了对话，Wiki 还在（{kept} 页）")
    ask(ctx, "清空之后的第一句")
    history = json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))["history"]
    c(all("周四要给客户演示" not in h["text"] and "季度报表" not in h["text"] for h in history),
      f"清空之后再问，之前的对话不再带上（带了 {len(history)} 条）")

    # Its name, set in Settings › 管家: the sidebar and its pages say it; emptied, it is Janus again.
    app.do("open steward", "steward-name 小周")
    st = same("应用里管家改了名字，和服务端一致", lambda a: (a["name"], a["setup"]["name"]))
    c(st["steward"]["name"] == "小周", "设置里把管家改名「小周」，服务端存下了")
    st = app.do("open settings:steward", "shot steward-name")
    c(drawn(app.picture("steward-name")) and st["settingsTab"] == "steward",
      "应用：侧栏「管家」组和设置 › 管家都写着「小周」（steward-name.png）")
    app.do("close-sheet")
    app.do("open steward", "steward-name")
    st = same("应用里管家的名字清空，和服务端一致", lambda a: a["name"])
    c(st["steward"]["name"] == "Janus", "名字清空后又叫 Janus")

    # Proactive judging (3.1b): WeChat put on 「主动判断」 in the app; what comes in after is judged
    # once the person has left the steward alone (3 minutes) and the first notification has
    # waited (a minute); on the shared server these are 6 and 2 seconds (`product.SHORT_WAITS`),
    # and the backend's tests hold the real ones. The stand-in tells what says 「急」 and lets the
    # rest be.
    st = same("应用的档位和说明和服务端一致", lambda a: (a["setup"]["tiers"], a["setup"]["tierNote"], a["setup"]["proactive"]))
    tiers = [t["label"] for t in st["steward"]["setup"]["tiers"]]
    c(tiers == ["不读", "只收集", "主动判断"] and st["steward"]["setup"]["proactive"] is True
      and "stand-in" in st["steward"]["setup"]["tierNote"] and "1500" in st["steward"]["setup"]["tierNote"],
      f"系统通知的每个应用有三档 {tiers}，说明写着发哪些字段、发给哪个模型；主动提醒默认开着")
    app.do("open steward", "steward-quiet 00:00 00:00")
    same("应用把安静时段设成没有，和服务端一致", lambda a: (a["setup"]["quietFrom"], a["setup"]["quietTo"]))
    app.do("open steward", f"steward-notice-app {note['id']} com.tencent.xinwechat judge")
    wait(lambda: [(a["app"], a["tier"]) for a in next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["id"] == note["id"])["apps"]]
         == [("com.tencent.xinwechat", "judge")], "微信改成主动判断", 30)
    app.do("open steward", "steward-page sources", f"steward-source-open {note['id']}", "scroll-end", "shot steward-tiers")
    c(drawn(app.picture("steward-tiers")), "应用：系统通知卡片里每个应用一个档位菜单，下面写着会发什么（steward-tiers.png）")
    notification_db(usernoted, [("com.tencent.xinwechat", "王总", "急：合同今天下班前要签字"), ("com.tencent.xinwechat", "群聊", "周末一起吃饭吗")], ago=0)
    seen = lambda: ctx.api("GET", "/api/steward?lang=zh")["seen"]
    n = lambda label: next(t["n"] for t in seen()["today"] if t["label"] == label)
    c(wait(lambda: n("告诉你") == 1 and n("没打扰") == 1, "空闲后判断完两件事", 90),
      "会话静默够久、第一件事等够之后，管家自己判断了两件事，没有人点什么")
    view = ctx.api("GET", "/api/steward?lang=zh")
    tells = [m for m in view["messages"] if m["kind"] == "tell"]
    tell = tells[-1] if tells else {"parts": {}}
    c(len(tells) == 1 and tell["parts"]["title"] == "有件急事要你看" and "合同今天下班前要签字" in tell["parts"]["fact"] and tell["parts"]["next"] == "看一眼",
      f"写「急」的那条告诉了用户：对话里一条「主动告诉你」，标题和下一步是模型交的，出处是 Rust 从证据里写的（{tell['parts'].get('fact')}）；另一条没打扰")
    c(view["seen"]["line"] == "今天看了 2 件：告诉你 1 件、留下 0 件、没打扰 1 件", f"通知信息源写着今天的数字：{view['seen']['line']}")
    st = same("应用的今天的数字和主动告诉你的消息和服务端一致", lambda a: (a["seen"], [(m["id"], m["kind"], m["parts"]) for m in a["messages"]]))
    app.do("open steward", "steward-page sources", "shot steward-seen", "steward-page home", "shot steward-tell")
    c(drawn(app.picture("steward-seen")) and drawn(app.picture("steward-tell")),
      "应用：通知信息源的卡片写着今天的数字（steward-seen.png）；主页对话里是「主动告诉你」的卡片（steward-tell.png）")
    st = app.do("open steward", "steward-page sources", "shot steward-proactive")
    c(drawn(app.picture("steward-proactive")) and st["settings"] is False,
      "应用：通知信息源的卡片上有主动提醒的开关和安静时段（steward-proactive.png）")
    # Switched off, nothing is judged any more and judged apps stay as they were.
    app.do("open steward", "steward-proactive off")
    st = same("应用关掉了主动提醒，和服务端一致", lambda a: a["setup"]["proactive"])
    c(st["steward"]["setup"]["proactive"] is False, "关掉主动提醒，服务端存下了")
    app.do("open steward", "steward-proactive on", "steward-quiet 22:00 08:00")
    same("主动提醒和安静时段改回默认，和服务端一致", lambda a: (a["setup"]["proactive"], a["setup"]["quietFrom"], a["setup"]["quietTo"]))
