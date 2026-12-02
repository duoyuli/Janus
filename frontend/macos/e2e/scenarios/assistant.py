"""The personal assistant (docs/domains/20261202-assistant.md): set up, sources, what its agent does
through its tools, and approving folder changes, with a stand-in sidecar in place of the pi SDK
(backend/testdata/fake_pi.py), run by the release build's own launch path."""

import hashlib
import json
import os
import plistlib
import sqlite3

from app import drawn
from lib import ROOT, wait
from scenarios import scenario

FAKE_PI = os.path.join(ROOT, "backend", "testdata", "fake_pi.py")
SIDECAR = os.path.join(ROOT, "backend", "assistant")


def stand_in_sidecar(home, python):
    """The sidecar as Janus finds it installed (`cache/assistant/<version>/`, its marker written):
    a script for Janus's Node that hands stdio to fake_pi.py, so no npm install runs. The version is
    computed as `assistant::sidecar::version` does."""
    h = hashlib.sha256()
    for name in ("sidecar.mjs", "package.json", "package-lock.json"):
        with open(os.path.join(SIDECAR, name), "rb") as f:
            h.update(f.read())
        h.update(b"\0")
    d = os.path.join(home, "cache", "assistant", h.hexdigest()[:12])
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "sidecar.mjs"), "w") as f:
        f.write("// Stand-in assistant sidecar for Janus's end-to-end test.\n"
                "import { spawnSync } from 'node:child_process';\n"
                f"const r = spawnSync({json.dumps(python)}, [{json.dumps(FAKE_PI)}], {{ stdio: 'inherit' }});\n"
                "process.exit(r.status === null ? 1 : r.status);\n")
    with open(os.path.join(d, ".janus-sidecar.json"), "w") as f:
        f.write("{}")


def notification_db(path, rows):
    """Notification Center's database as macOS keeps it (the tables and columns Janus reads; each
    notification a binary property list): `rows` are (app, title, body)."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    db = sqlite3.connect(path)
    db.executescript("CREATE TABLE app (app_id INTEGER PRIMARY KEY, identifier VARCHAR);"
                     "CREATE TABLE record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, uuid BLOB, data BLOB, request_date REAL,"
                     " request_last_date REAL, delivered_date REAL, presented Bool, style INTEGER, snooze_fire_date REAL);")
    for i, (app, title, body) in enumerate(rows):
        row = db.execute("SELECT app_id FROM app WHERE identifier = ?", (app,)).fetchone()
        app_id = row[0] if row else db.execute("INSERT INTO app (identifier) VALUES (?)", (app,)).lastrowid
        data = plistlib.dumps({"app": app, "req": {"titl": title, "body": body}}, fmt=plistlib.FMT_BINARY)
        db.execute("INSERT INTO record (app_id, data, delivered_date) VALUES (?, ?, ?)", (app_id, data, 786000000.0 + i))
    db.commit()
    db.close()


def ask(ctx, *lines):
    """A message to the assistant: each line one tool call of the stand-in."""
    return ctx.api("POST", "/api/assistant/messages", {"text": "\n".join(lines)}, timeout=120)


def call(tool, args):
    return f"call {tool} {json.dumps(args, ensure_ascii=False)}"


@scenario("assistant")
def assistant(ctx, c):
    """个人助理：应用里先选模型、再同意读取，密钥不出现在任何返回里；加文件夹和 Agent 会话两个信息源并收集，会话只收用户说的话；助理经工具记下关于用户的一条记忆、一条待办和一个整理方案，应用的「今天」逐项列出会改什么和不会动的；在应用里只批准其中两项，文件夹里只做了这两项，再从操作日志撤销后原样移回；简报写进「今天」；应用显示的每一块都和服务端的视图一致"""
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    same = lambda what, pick: app.until(lambda s: s.get("assistant") is not None and pick(s["assistant"]) == pick(ctx.api("GET", "/api/assistant?lang=zh")), what, "open assistant")

    st = same("应用的助理页从第一步开始", lambda a: a["setup"]["step"])
    c(st["assistant"]["setup"]["step"] == "model" and "assistant" in st["screen"], "应用打开助理页，先选模型")
    app.do("open assistant", "shot assistant-model")
    c(drawn(app.picture("assistant-model")), "应用：选模型这一步画出来了（assistant-model.png）")

    key = "sk-e2e-assistant-0123456789"
    ctx.api("PUT", "/api/assistant/settings", {"api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": key, "briefAt": "08:30"})
    view = ctx.api("GET", "/api/assistant?lang=zh")
    c(view["setup"]["step"] == "consent" and view["setup"]["keySet"] and key not in json.dumps(view), "存了模型和密钥后到「同意读取」；视图只说密钥已保存，不带密钥本身")
    c(ctx.api_error("POST", "/api/assistant/collect")[0] == 400, "没同意之前不收集")
    same("应用到了「同意读取」", lambda a: a["setup"]["step"])
    app.do("open assistant", "shot assistant-consent")
    c(drawn(app.picture("assistant-consent")), "应用：隐私说明和同意画出来了（assistant-consent.png）")
    ctx.api("POST", "/api/assistant/consent", {"agree": True})

    folder = ctx.path("assistant", "下载")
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
    src = ctx.api("POST", "/api/assistant/sources", {"kind": "folder", "path": folder, "organize": True})
    ctx.api("POST", "/api/assistant/sources", {"kind": "sessions"})
    new = ctx.api("POST", "/api/assistant/collect", timeout=60)["new"]
    view = ctx.api("GET", "/api/assistant?lang=zh")
    counts = {s["kind"]: s["count"] for s in view["sources"]}
    c(new >= 4 and counts["folder"] == 3 and counts["sessions"] >= 1 and view["setup"]["step"] is None,
      f"同意后加了文件夹和 Agent 会话，收进 {new} 条（{counts}）")
    ask(ctx, call("search_items", {"words": "演示"}), call("search_items", {"words": "AGENT-REPLY-NOT-COLLECTED"}))
    reply = ctx.api("GET", "/api/assistant?lang=zh")["messages"][-1]["text"]
    c("深色" in reply and "没有找到" in reply, f"会话只收用户说的话，Agent 的回复搜不到：{reply[:80]}")
    # A second Claude Code profile (`CLAUDE_CONFIG_DIR`), added on the sessions card by its own folder.
    profile = os.path.join(ctx.host_home, ".claude-work")
    os.makedirs(os.path.join(profile, "projects", "-work-api"), exist_ok=True)
    with open(os.path.join(profile, "projects", "-work-api", "s2.jsonl"), "w") as f:
        f.write(json.dumps({"type": "user", "cwd": "/work/api", "message": {"role": "user", "content": "工作账号：周三前把接口文档发给小李"}}, ensure_ascii=False) + "\n")
    sessions = next(s for s in ctx.api("GET", "/api/assistant?lang=zh")["sources"] if s["kind"] == "sessions")
    records = [{"of": r["of"], "path": r["path"]} for r in sessions["records"]] + [{"of": "claude", "path": profile}]
    app.do("open assistant", "assistant-tab sources", f"assistant-source {sessions['id']} {json.dumps({'records': records}, ensure_ascii=False)}")
    wait(lambda: len(next(s for s in ctx.api("GET", "/api/assistant?lang=zh")["sources"] if s["kind"] == "sessions")["records"]) == 2, "加上第二个 profile", 30)
    paths = [r["path"] for r in next(s for s in ctx.api("GET", "/api/assistant?lang=zh")["sources"] if s["kind"] == "sessions")["records"]]
    c(paths == [os.path.join(ctx.host_home, ".claude", "projects"), os.path.join(profile, "projects")],
      f"在应用里给 Agent 会话加了另一个 profile 的目录，读的是其中的 projects：{paths}")

    # System notifications: the card lists the apps Notification Center has notifications of; only
    # the ticked one is read.
    notification_db(os.path.join(ctx.host_home, "Library", "Group Containers", "group.com.apple.usernoted", "db2", "db"), [
        ("com.tencent.xinwechat", "王总", "明天上午十点开会，带上季度报表"),
        ("com.tencent.xinwechat", "小李", "接口文档收到了吗"),
        ("com.apple.mobilesms", "银行", "验证码 123456"),
    ])
    note = ctx.api("POST", "/api/assistant/sources", {"kind": "notifications"})
    served = ctx.api("GET", f"/api/assistant/sources/{note['id']}/apps")["apps"]
    st = app.until(lambda s: (s.get("notificationApps") or {}).get(note["id"], {}).get("apps") is not None,
                   "系统通知的卡片读出有通知的应用", "open assistant", "assistant-tab sources")
    c(st["notificationApps"][note["id"]]["apps"] == served == [{"app": "com.tencent.xinwechat", "count": 2}, {"app": "com.apple.mobilesms", "count": 1}],
      f"应用：系统通知的卡片直接列出有通知的应用和条数，和服务端一致：{served}")
    app.do("open assistant", f"assistant-source {note['id']} {json.dumps({'apps': ['com.tencent.xinwechat']})}")
    wait(lambda: next(s for s in ctx.api("GET", "/api/assistant?lang=zh")["sources"] if s["id"] == note["id"])["apps"] == ["com.tencent.xinwechat"], "勾上微信", 30)
    ctx.api("POST", "/api/assistant/collect", timeout=60)
    view = ctx.api("GET", "/api/assistant?lang=zh")
    counts = {s["kind"]: s["count"] for s in view["sources"]}
    ask(ctx, call("search_items", {"words": "季度报表"}), call("search_items", {"words": "验证码"}), call("search_items", {"words": "接口文档"}))
    reply = ctx.api("GET", "/api/assistant?lang=zh")["messages"][-1]["text"]
    c(counts["notifications"] == 2 and counts["sessions"] == 2 and "王总" in reply and "验证码" not in reply.split("\n")[1] and "工作账号" in reply,
      f"只收了勾上的微信的通知，没勾的信息没收；第二个 profile 的会话也收进来了（{counts}）")
    same("应用的信息源和服务端一致", lambda a: [(s["id"], s["count"], s["line"], s["records"], s["apps"]) for s in a["sources"]])
    app.do("open assistant", "assistant-tab sources", "shot assistant-sources")
    c(drawn(app.picture("assistant-sources")), "应用：信息源页画出来了（assistant-sources.png）")

    ask(ctx,
        call("remember", {"topic": "工作", "text": "周四要给客户演示网站首页", "basis": []}),
        call("add_todo", {"text": "周五前把第三季度营收报表发给王总", "due": "2099-01-01"}),
        call("propose_folder_changes", {"source": src["id"], "title": "把下载里的文档归档", "why": "报表和合同混在下载里，放进各自的文件夹好找",
                                        "changes": [{"op": "mkdir", "path": "文档"}, {"op": "move", "from": "季度报表.txt", "to": "文档/季度报表.txt"},
                                                    {"op": "move", "from": "合同草稿.txt", "to": "文档/合同草稿.txt"}]}))
    view = ctx.api("GET", "/api/assistant?lang=zh")
    proposal = view["today"]["proposals"][0]
    c(len(view["memory"]) == 1 and len(view["today"]["todos"]) == 1 and [x["line"] for x in proposal["changes"]] ==
      ["新建文件夹 文档/", "季度报表.txt → 文档/季度报表.txt", "合同草稿.txt → 文档/合同草稿.txt"] and "不删除任何文件" in proposal["keeps"],
      "助理记下一条记忆、一条待办，提的整理方案逐项写明会改什么，并列出不会动的")
    c(os.path.exists(os.path.join(folder, "季度报表.txt")) and not os.path.exists(os.path.join(folder, "文档")), "批准之前文件夹里什么都没改")
    st = same("应用的「今天」和服务端一致", lambda a: (a["today"]["proposals"], a["today"]["todos"], a["memory"]))
    c(st["assistant"]["today"]["proposals"][0]["changes"] == proposal["changes"], "应用：审批卡逐项列出的改动和服务端一致")
    app.do("open assistant", "assistant-tab today", "shot assistant-today")
    c(drawn(app.picture("assistant-today")), "应用：「今天」的审批卡画出来了（assistant-today.png）")

    app.do("open assistant", f"assistant-approve {proposal['id']} 0,1")
    wait(lambda: os.path.exists(os.path.join(folder, "文档", "季度报表.txt")), "批准的两项做完", 30)
    c(os.path.exists(os.path.join(folder, "合同草稿.txt")) and not os.path.exists(os.path.join(folder, "文档", "合同草稿.txt")),
      "应用里只批准了前两项：新建了「文档」、移了报表，没批准的合同草稿没动")
    view = ctx.api("GET", "/api/assistant?lang=zh")
    applied = next(e for e in view["log"] if e["kind"] == "applied")
    c(not view["today"]["proposals"] and applied["canUndo"], f"方案处理完离开「今天」，操作日志记下：{applied['line']}")
    same("应用的操作日志和服务端一致", lambda a: [(e["id"], e["line"], e["canUndo"]) for e in a["log"]])
    app.do("open assistant", "assistant-tab log", "shot assistant-log")
    c(drawn(app.picture("assistant-log")), "应用：操作日志画出来了（assistant-log.png）")

    app.do("open assistant", f"assistant-undo {applied['id']}")
    wait(lambda: os.path.exists(os.path.join(folder, "季度报表.txt")) and not os.path.exists(os.path.join(folder, "文档")), "撤销后移回", 30)
    c(True, "在应用里撤销：报表移回原处，新建的空文件夹删掉")
    same("应用显示这一步已撤销", lambda a: [(e["id"], e["undone"]) for e in a["log"]])

    ctx.api("POST", "/api/assistant/brief", timeout=120)
    view = ctx.api("GET", "/api/assistant?lang=zh")
    c((view["today"]["brief"] or {}).get("text", "").startswith("今日简报："), f"写了今天的简报：{(view['today']['brief'] or {}).get('text', '')[:60]}")
    same("应用的简报和服务端一致", lambda a: a["today"]["brief"])
    app.do("open assistant", "assistant-tab memory", "shot assistant-memory", "assistant-tab today", "shot assistant-brief")
    c(drawn(app.picture("assistant-memory")) and drawn(app.picture("assistant-brief")), "应用：「关于我」和简报画出来了（assistant-memory.png、assistant-brief.png）")
