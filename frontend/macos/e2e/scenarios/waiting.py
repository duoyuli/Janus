"""What the person does to a message of theirs that waits to go in."""

import threading

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.journeys import PNG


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
    third = queue("第三条")
    c([a["act"] for a in first["acts"]] == ["sendNow", "edit", "delete"] and "这一轮结束后发送" in first["label"],
      f"服务端：排队的消息写着什么时候送到，能立即发送、编辑、删除（{first}）")
    c(len(second["images"]) == 1, "服务端：排队的消息带着它的图片")
    en = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead&lang=en")["sessions"]["member:lead"]["pending"][0]
    c([a["label"] for a in en["acts"]] == ["Send now", "Edit", "Delete"], f"服务端：英文的按钮（{en['acts']}）")

    h.act("unsend", member="lead", id=first["id"])
    c(texts() == ["第二条", "第三条"] and not h.has("session.interrupted"), f"删掉第一条，这一轮和其余的照旧（{texts()}）")
    h.act("unsend", member="lead", id=second["id"])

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

    # Sent now, it stops the turn of an agent that takes no steering.
    h.act("message", member="lead", text="[slow] 慢慢做")
    wait(lambda: prompts()[-1] == "[slow] 慢慢做", "新的一轮开始", 30)
    now = queue("先做这个")
    h.act("sendNow", member="lead", id=now["id"])
    wait(lambda: prompts()[-1] == "先做这个", "立即发送的那条成为下一条提示", 30)
    code, body = ctx.api_error("POST", f"{ctx.at(chat)}/actions", {"type": "unsend", "member": "lead", "id": now["id"]})
    c(code == 409 and "已经送出去了" in str(body), f"送出去的改不了（{code} {body}）")
    ctx.api("DELETE", ctx.at(chat))
