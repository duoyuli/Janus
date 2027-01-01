"""What the person does to a message of theirs that waits to go in."""

import threading

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.journeys import PNG

# Longer than the two lines shown of it.
LONG = "第三条：" + "把客户列表也查一下，按地区分好，注明最近一次联系的时间；" * 6


@scenario("waiting")
def waiting(ctx, c):
    """排队的消息：写着什么时候送到，能编辑（放回输入框）、删除、立即发送；送出去了就改不了，如实说；回复旁边有时间和复制"""
    t = ctx.team("waiting", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat = h.id

    def session():
        return ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]

    def prompts():
        return [e["data"]["prompt"] for e in h.has("session.prompt", data__channel="followup")]

    def queue(text, **more):
        h.act("message", member="lead", text=text, **more)
        return wait(lambda: next((p for p in session()["pending"] if p["text"] == text and p["acts"]), None), f"「{text}」排上队", 30)

    def texts():
        return [p["text"] for p in session()["pending"]]

    h.act("message", member="lead", text="[hold] 先想想")
    wait(prompts, "数字员工开始处理第一条消息", 60)
    first, second = queue("第一条"), queue("第二条", images=[{"data": PNG, "name": "草图.png", "mimeType": "image/png"}])
    third = queue(LONG)
    c([a["act"] for a in first["acts"]] == ["sendNow", "edit", "delete"] and "这一轮结束后发送" in first["label"],
      f"服务端：排队的消息写着什么时候送到，能立即发送、编辑、删除（{first}）")
    c(len(second["images"]) == 1, "服务端：排队的消息带着它的图片")
    mode = session()["mode"]
    c(mode["placeholder"] == "补充或更正，这一轮结束后发送" and mode["buttons"][-1]["label"] == "排队", f"服务端：Agent 不支持插话，输入框如实说这一轮结束后发送（{mode['placeholder']}）")
    en = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead&lang=en")["sessions"]["member:lead"]["pending"][0]
    c([a["label"] for a in en["acts"]] == ["Send now", "Edit", "Delete"], f"服务端：英文的按钮（{en['acts']}）")

    if ctx.app:
        here = f"open {ctx.owner(chat)}:{chat}"
        app = lambda st: st["run"]["conversations"]["member:lead"]
        st = ctx.ui(c, chat, lambda r, s: [(p["text"], p["label"], p["images"], p["acts"]) for p in r["conversations"]["member:lead"]["pending"]]
                    == [(p["text"], p["label"], len(p["images"]), [a["label"] for a in p["acts"]]) for p in session()["pending"]],
                    "排队的每一条写着什么时候送到，旁边有立即发送、编辑、删除，和服务端一致")
        for look in ("light", "dark"):
            ctx.app.do(here, f"appearance {look}", "point-at 1,1", f"shot {chat}-waiting-{look}")
            c(drawn(ctx.app.picture(f"{chat}-waiting-{look}")), f"应用：排队的消息画出来了（{chat}-waiting-{look}.png）")
        ctx.app.do("size 760x700", f"shot {chat}-waiting-narrow")
        c(drawn(ctx.app.picture(f"{chat}-waiting-narrow")), f"应用：窄窗口里画出来了（{chat}-waiting-narrow.png）")
        # A button pressed twice asks once.
        ctx.app.do("size 1280x820", "click 删除 第一条", "click 删除 第一条")
    else:
        h.act("unsend", member="lead", id=first["id"])
    wait(lambda: texts() == ["第二条", LONG], "第一条离开队伍", 30)
    c(len(h.has("message.retracted")) == 1 and not h.has("session.interrupted"), f"删掉第一条，这一轮和其余的照旧（{texts()}）")
    if ctx.app:
        ctx.app.do(here, "draft member:lead 已经写了一点")
        ctx.app.do("click 编辑 第二条")
        st = ctx.app.until(lambda s: s["run"]["drafts"].get("member:lead") == "第二条\n已经写了一点" and s["run"]["draftImages"].get("member:lead") == 1
                           and [p["text"] for p in app(s)["pending"]] == [LONG], "点「编辑」后消息回到输入框", here)
        c(not st["problems"], "应用：点「编辑」后正文和图片回到输入框，接在前面，已经写的还在；连点两下「删除」不报错")
        ctx.app.do("draft member:lead ")
    else:
        h.act("unsend", member="lead", id=second["id"])
    c(texts() == [LONG], "编辑的那条离开了队伍，不会自己送出去")

    # The same message, asked about from several places at once as its turn ends: it is had once, or it went in.
    answers = []
    ask = lambda: answers.append(ctx.api_error("POST", f"{ctx.at(chat)}/actions", {"type": "unsend", "member": "lead", "id": third["id"]}))
    threads = [threading.Thread(target=ask) for _ in range(4)]
    t.fake.touch("chat-go")
    for x in threads:
        x.start()
    for x in threads:
        x.join()
    taken = [code for code, _ in answers if code == 200]
    went = lambda: [e for e in h.has("message.delivered") if third["id"] in e["data"]["ids"]]
    c(len(taken) <= 1 and all(code in (200, 409) for code, _ in answers), f"同时撤 4 次，最多一次成（{[code for code, _ in answers]}）")
    c(taken or wait(went, "第三条送出", 30), "没撤成的那条送出去了")
    late = [body for code, body in answers if code == 409]
    c(all(body == "这条消息已经送出去了，改不了：要改说法，再发一条。" for body in late), f"晚了一步的如实说（{late[:1]}）")
    wait(lambda: not session()["working"] and session()["saidAt"], "这一轮结束", 30)
    c(all(":" in v for v in session()["saidAt"].values()), f"服务端：每条回复有时间（{session()['saidAt']}）")

    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: {str(x["row"]): x["said"] for x in r["conversations"]["member:lead"]["replies"]} == session()["saidAt"], "每条回复的时间和服务端一致")
        row = app(st)["replies"][-1]["row"]
        before = [(r["id"], r["top"]) for r in ctx.app.do(here, "point-at 1,1")["run"]["conversation"]["rows"]]
        c("复制" not in st["clickable"], "应用：指针不在回复上时，时间和复制不显示")
        st = ctx.app.until(lambda s: "复制" in s["clickable"], "指针移到回复上，出现时间和复制", f"point-at row:{row}")
        c([(r["id"], r["top"]) for r in st["run"]["conversation"]["rows"]] == before, "应用：时间和复制出现时，会话里没有一行移动")
        for look in ("light", "dark"):
            ctx.app.do(f"appearance {look}", f"point-at row:{row}", f"shot {chat}-reply-{look}")
            c(drawn(ctx.app.picture(f"{chat}-reply-{look}")), f"应用：回复旁的时间和复制画出来了（{chat}-reply-{look}.png）")
        st = ctx.app.do(f"point-at row:{row}", "click 复制")
        reply = [e["data"]["text"] for e in h.has("member.message")]
        c(st["feedback"]["clipboard"] and reply[-1].strip().endswith(st["feedback"]["clipboard"].splitlines()[-1]), f"应用：复制的是回复的原文（{st['feedback']['clipboard']!r}）")
        st = ctx.app.until(lambda s: "复制" not in s["clickable"], "指针移开后收起", "point-at 1,1")

    # Sent now, it stops the turn of an agent that takes no steering.
    if ctx.app:  # With the picture that came back above, which leaves the composer empty.
        ctx.app.do(here, "draft member:lead [slow] 慢慢做", "press command-return")
    else:
        h.act("message", member="lead", text="[slow] 慢慢做")
    wait(lambda: prompts()[-1].startswith("[slow] 慢慢做"), "新的一轮开始", 30)

    # The newest one dropped, Esc takes back the one before it.
    kept, dropped = queue("这条留着"), queue("这条不要")
    if ctx.app:
        ctx.app.until(lambda s: [p["text"] for p in app(s)["pending"]] == ["这条留着", "这条不要"], "应用看到两条排着", here)
        ctx.app.do("click 删除 这条不要")
    else:
        h.act("unsend", member="lead", id=dropped["id"])
    wait(lambda: (session()["retract"] or {}).get("id") == kept["id"], "删掉最新一条后，可以撤回更早的那条", 30)
    if ctx.app:
        ctx.app.until(lambda s: app(s)["retract"] == kept["id"], "输入框知道可以撤回哪一条", here, "draft member:lead ")
        st = ctx.app.until(lambda s: s["run"]["drafts"].get("member:lead") == "这条留着" and not app(s)["pending"], "按 Esc 后更早的那条回到输入框", "press escape")
        ctx.app.do("draft member:lead ")
    else:
        h.act("retract", member="lead", id=kept["id"])
    wait(lambda: not texts(), "更早的那条离开队伍", 30)
    c(not any("这条" in p for p in prompts()) and len(h.has("session.interrupted")) == 0, "删掉最新一条后按 Esc，撤回的是更早那条，正在做的这一轮照旧")
    now = queue("先做这个")
    if ctx.app:
        ctx.app.until(lambda s: [p["text"] for p in app(s)["pending"]] == ["先做这个"], "应用看到它排着", here)
        ctx.app.do("click 立即发送 先做这个")
    else:
        h.act("sendNow", member="lead", id=now["id"])
    wait(lambda: prompts()[-1] == "先做这个", "立即发送的那条成为下一条提示", 30)
    code, body = ctx.api_error("POST", f"{ctx.at(chat)}/actions", {"type": "unsend", "member": "lead", "id": now["id"]})
    c(code == 409 and "已经送出去了" in str(body), f"送出去的改不了（{code} {body}）")
    ctx.api("DELETE", ctx.at(chat))
