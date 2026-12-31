"""What dispatched work asks: a question or an approval goes to the chat that dispatched it before the person, and
whatever comes to the person shows there and in the inbox once. How work is dispatched is in hub_chats.py."""

import json
import os
import re
import time

from app import drawn
import lib
from lib import git_repo, wait
from scenarios import scenario
from scenarios.steward import ask, call, call_unnamed, same_view
from stand_in_steward import stand_in_sidecar


def desk_team(ctx, name):
    """A team, and 项目主控 `desk`, with a project whose folder is `chats/…`: there
    the stand-in agent answers a chat as a chat."""
    t = ctx.team(name, members=("worker",), clean=True)
    desk = t.project_hub()
    repo = git_repo(ctx.path(name, "chats", "账本 ledger"))
    pid = ctx.api("POST", "/api/setup/projects", {"name": f"{name} 账本", "path": repo, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"]
    return t, desk, pid


def send(t, chat, to, text):
    """The chat's agent calls `send`: what it reads back."""
    return t.fake.board(chat.id, "lead").call("send", {"to": to, "text": text})


def handed_out(ctx, t, chat, **args):
    """The work the chat's agent hands out, called what the first line of `goal` says."""
    work = ctx.run(lib.handed_out(t.fake.board(chat.id, "lead"), **args))
    work.fake = t.fake
    return work


def number_in(chat, words):
    """What the chat calls the last request put to it whose message holds `words`: #4."""
    said = lambda e: e["data"].get("text", e["text"])
    asked = wait(lambda: [said(e) for e in chat.has("user.message") if words in said(e) and "先问你（#" in said(e)], f"「{words}」送进项目主控的对话", 30)[-1]
    return re.search(r"先问你（(#\d+)）", asked).group(1)


def pending(ctx, work):
    return [e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == work.id]


def cards_of(ctx, chat, work):
    """The cards of `work` on the page of the chat that dispatched it."""
    return [x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["cards"] if (x.get("of") or {}).get("id") == work.id]


@scenario("hub-asks", own=True, budget=150)
def hub_asks(ctx, c):
    """项目主控派出的任务里，负责人要问用户的先问主控：主控在自己的对话里读到，用 send 答回去，收件箱始终不出现；它没答就回到用户，收件箱只有一条，写着为什么，点开是主控的对话，用户在那里答，任务收到、两处都收、再答一次说已经答过；审批也先问主控：编号不存在、写的不是选项都被拒，写明选项就批准，记下是它批的；它没定的审批回到用户；用户自己去那件活里说了话，审批的卡片还在主控的对话里；服务重启时还没答的问题回到用户，写着重启过；主控停了以后，问题直接问用户"""
    with ctx.private("hub-asks") as ctx:
        t, desk, pid = desk_team(ctx, "hub-asks")
        chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": desk}, "project": pid, "text": "把对账理一理"})["id"])
        wait(lambda: ctx.replied(chat.id, "把对账理一理"), "项目主控回复", 60)
        run = handed_out(ctx, t, chat, goal="对账\n把对账拆开做", to=t.preset["id"])
        lead = run.lead()

        def lead_asks(question):
            text, err = lead.call("ask", {"question": question, "options": ["按月", "按周"]})
            c(not err, f"负责人提问：{question}（{text[:30]}）")
            key = run.wait_event("question.escalated", data__question=question)["data"]["key"]
            return key, number_in(chat, question)

        # The chat answers: the person never hears of it. `[hold]` keeps its turn going meanwhile.
        key, named = lead_asks("[hold] 按月还是按周对？")
        c(not pending(ctx, run) and not cards_of(ctx, chat, run), "项目主控在处理时，收件箱和对话里都没有等用户的卡片")
        got, err = send(t, chat, named, "按月，用户说过")
        c(not err, f"项目主控用 send 答回去（{got}）")
        answered = run.wait_event("question.answered", data__key=key)
        c("按月" in str(answered["data"]), "任务收到项目主控的回答")
        t.fake.touch("chat-go")

        # The turn that read it ends without an answer: it is the person's, in one place.
        key, _ = lead_asks("旧账要不要一起对？")
        why = run.wait_event("question.returned", data__key=key)
        entry = wait(lambda: pending(ctx, run), "问题回到收件箱", 30)
        card = cards_of(ctx, chat, run)
        c(why["data"]["why"] == "unanswered" and len(entry) == 1 and entry[0]["at"] == {"id": chat.id, "owner": "solo"} and len(card) == 1 and "留给你回答" in card[0]["reason"],
          f"没答的问题回到用户：收件箱一条，打开项目主控的对话，写着为什么（{card[0]['reason']}）")
        if ctx.app:
            s = ctx.app.until(lambda s: [e for e in s["pending"] if e["run"] == run.id], "应用的收件箱里一条", "open inbox", "shot hub-asks-inbox")
            c(len([e for e in s["pending"] if e["run"] == run.id]) == 1, "应用：收件箱里只有一条")
            s = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat.id and [x for x in s["run"]["cards"] if x["of"] == run.id], "项目主控的对话里有这张卡片",
                              f"open solo:{chat.id}", "shot hub-asks-card")
            c(drawn(ctx.app.picture("hub-asks-inbox")) and drawn(ctx.app.picture("hub-asks-card")), "应用：收件箱和卡片画出来了（hub-asks-inbox.png、hub-asks-card.png）")
        body = dict(card[0]["reply"]["body"], answer="一起对")
        ctx.api("POST", f"{ctx.at(run.id)}/actions?lang=zh", body)
        run.wait_event("question.answered", data__key=key)
        late = ctx.api("POST", f"{ctx.at(run.id)}/actions?lang=zh", body)
        c("已经在别处回答了" in json.dumps(late, ensure_ascii=False), f"再答一次，写明已经答过（{late}）")
        c(not pending(ctx, run) and not cards_of(ctx, chat, run), "答掉以后，收件箱和对话里都收了")
        wait(lambda: [e for e in chat.has("user.message") if "一起对" in e["data"].get("text", e["text"])], "项目主控知道用户答了什么", 30)

        # An approval is the chat's to give too, with an option the agent offers. A turn of the person's
        # keeps it from reading and leaving it meanwhile.
        chat.act("message", member="lead", text="[hold] 等一下")
        wait(lambda: chat.has("message.routed", data__delivery="prompt")[-1]["seq"] > [e for e in chat.has("user.message") if "等一下" in e["text"]][-1]["seq"], "项目主控在忙", 30)
        work = handed_out(ctx, t, chat, goal="写说明\n[ask-diff]", to=t.agent())
        work.wait_event("approval.requested")
        named = number_in(chat, "「写说明」")
        for number, words in (("#99", "允许一次"), (named, "看着办")):
            got, err = send(t, chat, number, words)
            c(err and not work.has("approval.granted"), f"答 {number}「{words}」被拒（{got}）")
        c(not pending(ctx, work), "项目主控还没定时，收件箱里没有这次审批")
        own = lambda of: ctx.api("GET", f"{ctx.at(of.id)}/view?lang=zh")
        rows = lambda seen: [seen["lines"][str(r["seq"])] for r in seen["sessions"]["member:lead"]["rows"] if str(r.get("seq")) in seen["lines"]]
        busy = own(chat)
        asked = [line["asked"]["state"]["text"] for line in rows(busy) if line["kind"] == "handedBack" and line["id"] == work.id and line.get("asked")]
        c(asked == ["等项目主控审批"] and not busy["sessions"]["member:lead"]["pending"], f"项目主控还在忙，它的对话里已经有审批的卡片，写给 Agent 的说明不排在输入框上方（{asked}）")
        if ctx.app:
            ctx.app.until(lambda s: s["run"]["id"] == chat.id and s["run"]["loaded"], "项目主控的对话", f"open solo:{chat.id}", "shot hub-asks-busy")
            c(drawn(ctx.app.picture("hub-asks-busy")), "应用：项目主控忙着时来的审批画出来了（hub-asks-busy.png）")
        seen = own(work)
        says = [line["state"]["text"] for line in seen["lines"].values() if line["kind"] == "asked"]
        c(not seen["sessions"]["member:lead"]["requests"] and says == ["等项目主控审批"], f"那件活自己的对话里也不要用户批，只写着等谁（{says}）")
        got, err = send(t, chat, named, "允许一次，只写这一份")
        granted = work.wait_event("approval.granted")
        c(not err and granted["data"]["by"] == "chat" and "项目主控" in granted["text"] and not work.has("question.returned"), f"项目主控批准了，记录里写着是它（{granted['text']}）")
        more = wait(lambda: [b for line in rows(own(work)) if line["kind"] == "bubbles" for b in line["items"] if b["text"] == "只写这一份"], "附的话到了那件活", 30)
        c(more[0]["by"]["line"].startswith("项目主控告诉 "), f"批准时附的话写成项目主控说的，不是又派一次（{more[0]['by']['line']}）")
        # What Janus told it of the person's answer went in with that turn, and is not drawn as said by them.
        seen = ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")
        drawn_lines = [seen["lines"][str(r["seq"])] for r in seen["sessions"]["member:lead"]["rows"] if str(r.get("seq")) in seen["lines"]]
        said = [b["text"] for line in drawn_lines if line["kind"] == "bubbles" for b in line["items"]]
        c(said == ["把对账理一理", "[hold] 等一下"], f"对话里只有用户自己说的话画成气泡（{said}）")
        # A command it turns down never ran: neither its card here nor its own page says it did.
        push = handed_out(ctx, t, chat, goal="推送\n[ask-run]", to=t.agent())
        push.wait_event("approval.requested")

        def at():
            """What the line of its turn says it is on."""
            seen = own(push)
            steps = [seen["lines"][str(r["step"])] for r in seen["sessions"]["member:lead"]["rows"] if r.get("step")]
            return [(line["verb"], line["what"]) for line in steps]
        c(at() == [("要运行", "git push origin main")], f"等审批时，那件活自己的对话里写着要运行什么（{at()}）")
        got, err = send(t, chat, number_in(chat, "「推送」"), "拒绝")
        push.wait_event("approval.denied")
        card = lambda: next(x["detail"] for x in own(chat)["page"]["dispatched"]["items"] if x["id"] == push.id)
        wait(lambda: card() == "没有运行 git push origin main", "派活卡片写着没有运行", 30)
        c(not err and at() == [("没有运行", "git push origin main")], f"项目主控拒绝以后，派活卡片和那件活自己的对话都写着没有运行（{card()}，{at()}）")
        if ctx.app:
            detail = lambda s: next((x["detail"] for x in ((s.get("run") or {}).get("dispatched") or {}).get("items", []) if x["id"] == push.id), None)
            ctx.app.until(lambda s: detail(s) == card(), "应用的派活卡片也这样写", f"open solo:{chat.id}", "shot hub-asks-denied")
            ctx.app.until(lambda s: s["run"]["id"] == push.id and s["run"]["loaded"], "那件活自己的页面", f"open solo:{push.id}", "shot hub-asks-denied-own")
            c(drawn(ctx.app.picture("hub-asks-denied")) and drawn(ctx.app.picture("hub-asks-denied-own")), "应用：拒绝以后的派活卡片和那件活（hub-asks-denied.png、hub-asks-denied-own.png）")
        t.fake.touch("ask-run-go")
        t.fake.touch("chat-go")
        # Heard before Janus stops: in one turn with the person's words, its `[ask-diff]` would have the
        # stand-in ask again.
        wait(lambda: [e for e in chat.has("member.message") if "「写说明」" in e["data"].get("text", "") and "停下来了" in e["data"]["text"]], "项目主控听到「写说明」做完了", 30)

        # The person goes into the work and says something: it still waits, so its card stays where they were writing.
        taken = handed_out(ctx, t, chat, goal="再写说明\n[ask-diff]", to=t.agent())
        taken.wait_event("question.returned")
        card = cards_of(ctx, chat, taken)[0]
        c("项目主控看过了，留给你决定" == card["reason"] and len(pending(ctx, taken)) == 1, f"项目主控没定的审批回到用户，写着为什么（{card['reason']}）")
        here = lambda s: [x for x in s["run"]["cards"] if x["of"] == taken.id]
        if ctx.app:
            ctx.app.until(lambda s: (s.get("run") or {}).get("id") == chat.id and here(s), "项目主控的对话里有它的卡片", f"open solo:{chat.id}")
            ctx.app.do(f"card-note {card['key']} 先别动第二段")
        taken.act("message", member="lead", text="改完告诉我")
        c([x["key"] for x in cards_of(ctx, chat, taken)] == [card["key"]], "用户在那件活里说了话，它的审批还等着，项目主控的对话里卡片还在")
        if ctx.app:
            s = ctx.app.do("shot hub-asks-taken")
            c(here(s) and not [x for x in s["toasts"] if "不用回答了" in x] and drawn(ctx.app.picture("hub-asks-taken")),
              "应用：卡片还在，写了的字没有被移走，也没说不用回答了（hub-asks-taken.png）")
        ctx.api("POST", f"{ctx.at(taken.id)}/actions", card["actions"][0]["body"])
        taken.wait_event("approval.granted")
        wait(lambda: not cards_of(ctx, chat, taken), "批准以后卡片才收", 30)
        wait(lambda: [e for e in taken.has("member.message") if "改完告诉我" in e["data"].get("text", "")], "它读到用户的话并做完", 60)

        # Janus stops while the chat is at a question.
        key, _ = lead_asks("[hold] 币种要不要换算？")
        ctx.server.stop()
        ctx.server.start()
        why = run.wait_event("question.returned", data__key=key)
        c(why["data"]["why"] == "restarted" and not run.has("question.answered", data__key=key), "服务重启以后，还没答的问题回到用户")

        # The chat is stopped for good: nobody but the person is asked.
        chat.act("message", member="lead", text="先到这里")
        wait(lambda: [e for e in chat.has("member.message") if "先到这里" in e["data"].get("text", "")], "重启后项目主控接着说", 60)
        chat.act("cancel")
        t.fake.wait_call("lead resumed ")
        lead = run.lead()
        text, err = lead.call("ask", {"question": "要不要归档？"})
        c(not err, "项目主控停了以后，负责人再提问")
        asked = wait(lambda: [e for e in pending(ctx, run) if "要不要归档" in json.dumps(e, ensure_ascii=False)], "直接问用户", 30)[0]
        c(not asked.get("at"), "项目主控停了：问题直接问用户，点开是任务自己的页")


@scenario("hub-steward", own=True, budget=90)
def hub_steward(ctx, c):
    """管家把事交给项目主控：照项目的开关先写草稿，派出后是和主控的对话；主控派出的活要审批、它没定时，管家的对话里写着编号，用户没点到编号时管家替他批准被拒，点到以后批准发到那件活；要管家直接给那件活带话被拒，让它转给主控；主控核对送回来的结果时 Janus 重启，它自己接着做，管家的对话只写回复、不写失败；用户在主控的对话里说了话以后，管家不再写"""
    with ctx.private("hub-steward") as ctx:
        stand_in_sidecar(ctx.home, ctx.python)
        server = lambda: ctx.api("GET", "/api/steward?lang=zh")
        said = lambda answer: next(m["text"] for m in server()["messages"] if m["id"] == answer["id"])
        ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-e2e-hub-steward-0123"})
        ctx.api("POST", "/api/steward/consent", {"agree": True})
        t, _, pid = desk_team(ctx, "hub-steward")
        ask(ctx, "对账太乱了，理一理", call("dispatch", {"project": pid, "goal": "理一理对账"}))
        draft = wait(lambda: server()["projects"]["drafts"], "先写草稿", 30)[0]
        ask(ctx, f"派{draft['code']}")
        chat = ctx.run(wait(lambda: [r["id"] for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] if p["id"] == pid for r in p["records"]], "开了和项目主控的对话", 30)[0])
        wait(lambda: chat.has("member.message"), "项目主控回复", 60)

        work = handed_out(ctx, t, chat, goal="写说明\n[ask-diff]", to=t.agent())
        work.wait_event("question.returned")
        notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team" and "等你审批" in m["text"]]
        st = same_view(ctx, "应用的管家对话里有那件活的审批", notes, "open steward", "steward-tab", "shot hub-steward-asks", want=bool)
        text, parts = notes(st["steward"])[0]
        # The chat's own reply took a number before it.
        n = int(parts["src"].rsplit("#", 1)[1])
        c(parts["src"].startswith("等你审批 #") and parts["title"] == "写说明" and parts["solo"] == chat.id, f"写着编号和哪件活，打开的是项目主控的对话（{text.splitlines()[0]}）")
        refused = said(ask(ctx, "现在怎样", call_unnamed("send", {"to": f"#{n}", "text": "选 A"})))
        c(f"没有点到 #{n}" in refused and not work.has("approval.granted"), f"用户没点到编号，管家替他批准被拒（{refused[:40]}）")
        refused = said(ask(ctx, "让他快点", call("send", {"to": work.id, "text": "快点"})))
        c(f"把话说给派它的对话（to 写 {chat.id}）" in refused, "管家不越过项目主控给那件活带话")
        # The project hub is held going over what comes back, until Janus restarted.
        content = os.path.join(t.fake.dir, "content.json")
        with open(content, "w") as f:
            json.dump({"chats": [{"when": "（Janus 送来的", "hold": "gone-over", "say": "核对过了"}]}, f)
        turns = lambda: sum(e["type"] == "session.prompt" for e in ctx.api("GET", ctx.at(chat.id))["events"])
        had = turns()
        ask(ctx, f"#{n} 选 A", call("send", {"to": f"#{n}", "text": "选 A"}))
        work.wait_event("approval.granted")
        c(True, "点到编号以后，批准发到那件活")
        wait(lambda: turns() > had, "项目主控在核对送回来的结果", 60)
        of_chat = lambda: [m["text"] for m in server()["messages"] if m["kind"] == "team" and m["parts"]["solo"] == chat.id]
        before = of_chat()
        ctx.server.stop()
        ctx.server.start()
        wait(lambda: len(of_chat()) > len(before), "项目主控自己接着做完，回复写回管家的对话", 60)
        time.sleep(1)
        new = of_chat()[len(before):]
        c(len(new) == 1 and " · 回复 · " in new[0], f"项目主控核对结果时 Janus 重启，它自己接着做，管家的对话只写回复、不写失败（{new}）")
        os.remove(content)

        chat.act("message", member="lead", text="我自己来说")
        wait(lambda: ctx.replied(chat.id, "我自己来说"), "项目主控回复用户", 60)
        more = handed_out(ctx, t, chat, goal="再写一份\n[ask-diff]", to=t.agent())
        more.wait_event("approval.requested")
        wait(lambda: len(pending(ctx, more)) == 1, "收件箱里有它", 30)
        c(len(notes(server())) == 1, "用户接手项目主控的对话以后，管家不再写，只在收件箱里")
