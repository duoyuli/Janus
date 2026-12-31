"""The agent sessions the steward keeps whole: read in from the folders of the source, looked up by the
conversation's agent down to one entry, read on as a session goes on, found and deleted on the
source's card, and gone with a folder left out and with all the steward's data. With the stand-in
sidecar: each line of a message is one tool call."""

import json
import os
import re
import stat
import urllib.parse

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, press, same_view
from stand_in_steward import stand_in_sidecar


def line(kind, content, at, **more):
    return json.dumps({"type": kind, "cwd": "/work/shop", "timestamp": f"2026-12-01T08:{at:02}:00.000Z",
                       "message": {"role": kind, "content": content}, **more}, ensure_ascii=False) + "\n"


@scenario("steward-sessions", own=True, budget=60)
def steward_sessions(ctx, c):
    """管家查以前的会话：加上「Agent 会话」后整个会话存下来，Agent 的回答和失败的结果都在；问管家时它能列出会话、看骨架、展开一条看工具返回的全文；会话继续时接着读，不重复；归纳用的条目仍只有用户说的话；信息源的卡片上能搜索和删除，删掉的不再读回来；去掉一个目录，它的会话一起删；撤回同意后不再读，删除管家的全部数据后文件不在了"""
    with ctx.private("steward-sessions") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    listed = lambda words="": ctx.api("GET", f"/api/steward/sessions?lang=zh&words={words}")["rows"]
    kept = os.path.join(ctx.home, "data", "steward", "sessions.db")
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-sessions-0123456789"})
    c("Agent 的回答和工具记录" in server()["setup"]["actsNote"], "同意之前的说明写着会存下 Agent 的回答和工具记录，并发给模型")

    projects = ctx.path("steward-sessions", "claude", "projects", "-work-shop")
    more = ctx.path("steward-sessions", "claude-2", "projects", "-work-blog")
    login = os.path.join(projects, "s1.jsonl")
    with open(login, "w") as f:
        f.write(line("user", "登录一直返回 401，查一下", 0))
        f.write(line("assistant", [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "cat auth.log"}}], 1))
        f.write(line("user", [{"type": "tool_result", "tool_use_id": "t1", "content": "OnlyInTheToolOutput clock +300s"}], 2))
        f.write(line("assistant", [{"type": "text", "text": "服务器时钟快了五分钟，已改用 NTP 校准"}], 3))
    with open(os.path.join(projects, "s2.jsonl"), "w") as f:
        f.write(line("user", "给首页换一张图", 10))
    with open(os.path.join(more, "s3.jsonl"), "w") as f:
        f.write(line("user", "写一篇发布博客", 20))
    folders = [{"of": "claude", "path": os.path.dirname(p)} for p in (projects, more)]

    # Added before the consent: nothing is read.
    source = ctx.api("POST", "/api/steward/sources", {"kind": "sessions", "records": folders})["id"]
    ctx.api_error("POST", "/api/steward/collect")
    c(not os.path.exists(kept) and listed() == [], "还没同意时什么都不读，也没有建文件")
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    rows = wait(lambda: len(r := listed()) == 3 and r, "同意后三个会话都存下了", 60)
    titles = [r["title"] for r in rows]
    c(titles == ["写一篇发布博客", "给首页换一张图", "登录一直返回 401，查一下"], f"按时间列出三个会话，标题是用户的第一句话（{titles}）")
    if os.name == "posix":
        c(stat.S_IMODE(os.stat(kept).st_mode) == 0o600, "存会话的文件只有用户自己能读")

    # The agent: the list, one in outline, then what a call gave back.
    said = lambda *lines: (ask(ctx, *lines), server()["messages"][-1]["text"])[1]
    reply = said(call("search_conversation", {"sessions": True, "words": "时钟"}))
    n = next(r["n"] for r in rows if r["title"].startswith("登录"))
    c(f"会话 {n}「" in reply and "首页" not in reply, f"按词找到是哪个会话（{reply[:200]}）")
    outline = said(call("search_conversation", {"session": n}))
    c("401" in outline and "NTP" in outline and "cat auth.log" not in outline, "骨架里有用户的话和这一轮的结论，没有调用")
    every = said(call("search_conversation", {"session": n, "every": True}))
    entry = next(int(x.strip()[1:].split(" ")[0]) for x in every.splitlines() if x.strip().startswith("#") and "返回 Bash" in x)
    c("cat auth.log" in every and "OnlyInTheToolOutput" not in every, "全部列出时有调用，工具返回的内容只写有多长")
    c("OnlyInTheToolOutput" in said(call("search_conversation", {"entry": entry, "session": n})), "按编号展开，从原来的文件里读出了工具返回的全文")

    # The session goes on: read on from where it stopped.
    with open(login, "a") as f:
        f.write(line("user", "好，写进运维文档", 5))
    ctx.api("POST", "/api/steward/collect", timeout=60)
    reply = wait(lambda: "写进运维文档" in (t := said(call("search_conversation", {"session": n}))) and t, "接着说的也读进来了", 30)
    c(reply.count("登录一直返回 401，查一下") == 2, "前面的没有重复：标题一次，骨架一次")

    # What is organized is only what the person said.
    items = said(call("search_items", {"words": "NTP 时钟"}))
    c("NTP" not in items.replace("NTP 时钟", ""), f"归纳用的条目里没有 Agent 的回答（{items[:200]}）")

    # On the card: found and deleted; not read again.
    card = lambda a: next(s for s in a["sources"] if s["id"] == source)["sessions"]
    st = same_view(ctx, "卡片上存了几个会话和服务端一致", card, "open steward", "steward-tab sources", f"steward-source-open {source}",
                   want=lambda k: k["count"] == 3)
    c(card(st["steward"])["line"].startswith("存了 3 个会话"), f"卡片写着存了几个（{card(st['steward'])['line']}）")
    if app:
        st = app.until(lambda s: [r["n"] for r in (s["stewardKeptSessions"] or {}).get("rows", [])] == [n], "应用里搜到那一个", "steward-kept NTP")
        app.do("shot steward-kept-sessions")
        c(drawn(app.picture("steward-kept-sessions")), "应用：信息源的卡片上列出存下的会话（steward-kept-sessions.png）")
    if app:
        # Asked first: nothing goes until the person says yes.
        asked = app.do("answer no", f"steward-drop-kept {n}")["asked"]
        c("登录一直返回 401" in asked["title"] and "Agent 自己的会话记录不受影响" in asked["text"] and len(listed()) == 3, f"应用先问，没确认时没有删（{asked}）")
    press(ctx, ["answer yes", f"steward-drop-kept {n}"], "DELETE", f"/api/steward/sessions/{n}")
    wait(lambda: len(listed()) == 2, "删掉了一个", 10)
    if app:
        app.do("steward-kept")
    ctx.api("POST", "/api/steward/collect", timeout=60)
    with open(login, "a") as f:
        f.write(line("user", "删掉以后又说了一句", 6))
    ctx.api("POST", "/api/steward/collect", timeout=60)
    # Another session is read in after it: by then the deleted one would have been too.
    with open(os.path.join(projects, "s4.jsonl"), "w") as f:
        f.write(line("user", "最后加的会话", 30))
    ctx.api("POST", "/api/steward/collect", timeout=60)
    wait(lambda: any(r["title"] == "最后加的会话" for r in listed()), "后来的会话读进来了", 30)
    c(not any("登录" in r["title"] for r in listed()) and os.path.exists(login), "删掉的会话没有再读回来，Agent 自己的文件还在")
    c("可能已经删掉了" in said(call("search_conversation", {"session": n})), "管家也查不到它了")

    # A folder left out takes its sessions; the consent withdrawn stops the reading.
    ctx.api("PUT", f"/api/steward/sources/{source}", {"records": folders[:1]})
    c(not any("博客" in r["title"] for r in listed()), "去掉一个目录，它的会话一起删掉")
    ctx.api("POST", "/api/steward/consent", {"agree": False})
    with open(os.path.join(projects, "s5.jsonl"), "w") as f:
        f.write(line("user", "撤回以后的会话", 40))
    ctx.api_error("POST", "/api/steward/collect")
    c(not any("撤回以后" in r["title"] for r in listed()), "撤回同意后不再读新的会话")
    # One word of each deleted session, a pair of characters as the full-text index holds them.
    words = [w.encode() for w in ("博客", "校准")]
    held = lambda: any(w in open(kept + end, "rb").read() for w in words for end in ("", "-wal") if os.path.exists(kept + end))
    wait(lambda: not held(), "删掉的内容在文件里也没有了，全文索引和日志里都没有", 20)
    ctx.api("DELETE", "/api/steward")
    c(not os.path.exists(kept), "删除管家的全部数据后，存会话的文件不在了")


@scenario("steward-forgets", own=True, budget=60)
def steward_forgets(ctx, c):
    """删掉的对话、任务和项目，管家也查不到：删一个对话、再删整个项目（里面有对话和任务）后，搜条目找不到用户在里面说的话，再收一遍也不回来；别的对话和文件里提到同一个词的还在；已经写进 Wiki 的不变，出处仍显示标题和原话，跟进还在"""
    with ctx.private("steward-forgets") as ctx:
        forgets(ctx, c)


def forgets(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    said = lambda *lines: (ask(ctx, *lines), server()["messages"][-1]["text"])[1]
    found = lambda word="koalaword": said(call("search_items", {"words": word}))
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-forgets-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    notes = ctx.path("steward-forgets", "notes")
    with open(os.path.join(notes, "a.md"), "w") as f:
        f.write("文件里也提到 koalaword")
    ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": notes})
    ctx.api("POST", "/api/steward/sources", {"kind": "sessions", "records": []})

    t = ctx.team("steward-forgets-shop")
    def chat(text, project=None):
        body = {"who": {"employee": f"{t.name}-lead"}, **({"project": project} if project else {})}
        made = ctx.api("POST", "/api/start", body)["id"]
        ctx.wait_open(made)
        ctx.run(made).act("message", member="lead", text=text)
        wait(lambda: ctx.run(made).has("user.message", actor="user"), f"说了「{text}」", 30)
        return made
    alone = chat("koalaword 单独的对话")
    chat("koalaword 留着的对话")
    chat("koalaword 项目里的对话", t.project["id"])
    run = t.run("koalaword 项目里的任务")
    ctx.api("POST", "/api/steward/collect", timeout=60)
    items = found()
    c(all(w in items for w in ("单独的对话", "留着的对话", "项目里的对话", "项目里的任务", "a.md")), f"四处说的话和文件都收进来了（{items[:400]}）")

    # Written before the chat goes: a page that cites it, and a follow-up.
    item = re.search(r"\[(\S+)\][^\n]*单独的对话", items).group(1)
    ask(ctx, call("edit_page", {"page": "考拉", "kind": "topic", "add": [
        {"section": "概述", "text": "有一个考拉的对话", "refs": [{"item": item, "quote": "koalaword 单独的对话"}]}]}),
        call("add_follow_up", {"text": "回复考拉的事"}))
    refs = lambda page: [r for sec in page["sections"] for i in sec["items"] for r in i["refs"]]
    page = lambda: ctx.api("GET", f"/api/steward/wiki/page?lang=zh&name={urllib.parse.quote('考拉')}")
    was = refs(page())
    c(len(was) == 1 and "单独的对话" in was[0]["quote"], f"页上引用了这个对话（{was}）")

    # By its request: the app asks before a chat goes, in a box its driver cannot answer.
    ctx.api("DELETE", ctx.at(alone))
    wait(lambda: ctx.api_error("GET", ctx.at(alone))[0] == 404, "对话删掉了", 30)
    items = found()
    c("单独的对话" not in items and all(w in items for w in ("留着的对话", "项目里的对话", "项目里的任务", "a.md")), f"删掉一个对话，管家马上搜不到它，别的都在（{items[:400]}）")
    c("没有这个条目" in said(call("read_item", {"id": item})), "按编号也读不到了")

    if ctx.app:
        ctx.app.do("answer yes", f"delete-project {t.name}", timeout=90)
    else:
        ctx.api("DELETE", f"/api/setup/projects/{t.name}", timeout=90)
    wait(lambda: ctx.api_error("GET", ctx.at(run.id))[0] == 404, "项目里的都删掉了", 30)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    items = found()
    c("项目里的" not in items and "留着的对话" in items and "a.md" in items, f"删掉项目，里面的对话和任务也搜不到，再收一遍没有回来（{items[:400]}）")

    # What was written stays, and what it rests on is shown as before.
    c(refs(page()) == was, "Wiki 上的出处不变，仍有标题、原话、来源和时间")
    c("回复考拉的事" in json.dumps(server()["followUps"], ensure_ascii=False), "跟进还在")
    if ctx.app:
        st = ctx.app.until(lambda s: s.get("stewardWikiName") == "考拉" and s.get("stewardWikiPage") is not None, "应用打开了这一页",
                           "open steward", "steward-tab wiki", "steward-wiki-open 考拉")
        c(refs(st["stewardWikiPage"]) == was, "应用里这一页的出处和删除前一样")
        ctx.app.do("shot steward-forgets-wiki")
        c(drawn(ctx.app.picture("steward-forgets-wiki")), "应用：引用了已删对话的一页画出来了（steward-forgets-wiki.png）")
