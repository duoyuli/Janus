"""Taking back the person's newest message."""

import json
import os

from app import drawn
from lib import read_file, wait
from scenarios import scenario
from scenarios.journeys import PNG


@scenario("retract")
def retract(ctx, c):
    """撤回最近一条消息：输入框为空时按 Esc 撤回，正文和图片回到输入框；数字员工正在处理它时先停下这一轮，改好再发时告诉它以新的为准；只能撤回最近一条"""
    t = ctx.team("retract", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat = h.id

    def prompts():
        return [e["data"]["prompt"] for e in h.has("session.prompt", data__channel="followup")]

    def offer():
        return ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]["retract"]

    h.act("message", member="lead", text="[slow] 写错了", images=[{"data": PNG, "name": "草图.png", "mimeType": "image/png"}])
    wait(lambda: prompts(), "数字员工开始处理第一条消息", 60)
    first = offer()
    c(first and first["text"] == "[slow] 写错了" and len(first["images"]) == 1,
      f"服务端：可以撤回刚发的消息，给出正文和一张图片（{first}）")

    # Another conversation, an older message or a made-up id cannot be taken back.
    for body, what in (({"member": "m1", "id": first["id"]}, "别的会话"), ({"member": "lead", "id": "m-nothing"}, "不存在的消息")):
        code, _ = ctx.api_error("POST", f"{ctx.at(chat)}/actions", dict(body, type="retract"))
        c(code == 400, f"撤回{what}的消息被拒绝（{code}）")

    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: r["conversations"]["member:lead"]["retract"] == first["id"],
                    "输入框知道可以撤回哪一条", on=("draft member:lead ",))
        # Esc in the empty composer takes the message back into it, words and image both.
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("drafts", {}).get("member:lead") == "[slow] 写错了"
                           and s["run"]["draftImages"].get("member:lead") == 1,
                           "按 Esc 后消息回到输入框", f"open {ctx.owner(chat)}:{chat}", "draft member:lead ", "press escape")
        c(True, f"应用：按 Esc 撤回，正文和图片回到输入框（{st['run']['drafts']['member:lead']} / {st['run']['draftImages']['member:lead']} 张图片）")
    else:
        h.act("retract", member="lead", id=first["id"])

    taken = wait(lambda: h.has("message.retracted"), "撤回记录在案", 60)[0]
    c(taken["data"] == {"id": first["id"], "read": True, "stopped": True}, f"数字员工已经读到，这一轮停下（{taken['data']}）")
    c(h.has("session.interrupted"), "正在处理的这一轮被停下")
    c(offer() is None, "撤回之后没有可以再撤回的")
    c(ctx.api("GET", ctx.at(chat))["run"]["goal"] == "", "第一条消息撤回后对话没有标题")
    view = ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")
    shown = [view["lines"].get(str(r["seq"]), {}) for r in view["sessions"]["member:lead"]["rows"] if r["kind"] == "item"]
    served = [i for line in shown if line.get("kind") == "bubbles" for i in line["items"]]
    c([i["via"] for i in served] == ["已撤回"], f"服务端：撤回的消息标着「已撤回」（{[i['via'] for i in served]}）")
    titled = lambda s: next(r["title"] for r in s["sidebar"]["loose"] if r["id"] == chat)
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: r["conversations"]["member:lead"]["retract"] is None
                    and [b["via"] for b in r["conversations"]["member:lead"]["bubbles"]] == [i["via"] for i in served],
                    "撤回的消息在会话里标着「已撤回」，和服务端一致")
        untitled = next(r["title"] for r in ctx.api("GET", "/api/sidebar?lang=zh")["loose"] if r["id"] == chat)
        st = ctx.app.until(lambda s: titled(s) == untitled, "侧栏的对话标题跟着撤回", f"open {ctx.owner(chat)}:{chat}", show=titled)
        c(untitled.endswith("的新对话"), f"应用：第一条消息撤回后，侧栏的对话标题回到「{untitled}」，和服务端一致")
        ctx.app.do(f"open {ctx.owner(chat)}:{chat}", f"shot {chat}-retracted")
        c(drawn(ctx.app.picture(f"{chat}-retracted")), f"应用：撤回后的会话和输入框画出来了（{chat}-retracted.png）")
        # The words come back to be edited: the person sends the corrected one from the composer.
        ctx.app.do(f"open {ctx.owner(chat)}:{chat}", "draft member:lead 改好的", "press command-return")
    else:
        h.act("message", member="lead", text="改好的")
    wait(lambda: len(prompts()) == 2, "改好的消息发给数字员工", 60)
    second = prompts()[1]
    c(second.startswith("（我撤回了上一条消息") and "写错了" in second and "\n\n改好的" in second,
      f"改好再发时，数字员工先读到以这条为准（{second[:80]}）")
    sent = [e for e in h.has("user.message") if e["data"].get("text", "").startswith("改好的")]
    c(sent and sent[0]["data"].get("replaces") == first["id"], "会话里的消息只是用户写的话，记着它接替哪一条")
    # From the app the image taken back goes out again with the corrected words.
    c(not ctx.app or len(sent[0]["data"].get("images", [])) == 1, "应用：撤回时放回输入框的图片随改好的消息一起发出")
    c(ctx.api("GET", ctx.at(chat))["run"]["goal"] == "改好的", "改好的消息成为对话的标题")
    if ctx.app:
        ctx.app.until(lambda s: titled(s) == "改好的", "侧栏的对话标题换成改好的消息")
        c(True, "应用：侧栏的对话标题换成改好的消息")
    h.act("interrupt", member="lead")
    ctx.api("DELETE", ctx.at(chat))


@scenario("retract-forgets")
def retract_forgets(ctx, c):
    """撤回后 Agent 真的忘掉：会自己撤回的 Agent 在同一个会话里去掉那一条，之前的还在，下一条消息原样发出；它改过的文件不还原，消息下面写明"""
    t = ctx.team("retract-forgets", members=("m1",), fake_files=("rewind",))
    h = ctx.open_chat(t.member("m1"))
    chat, stays = h.id, "已撤回，Agent 改过的文件没有还原"

    def say(text):
        n = len(ctx.replied(chat, text))
        if ctx.app:
            ctx.app.do(f"open {ctx.owner(chat)}:{chat}", f"draft member:lead {text}", "press command-return")
        else:
            h.act("message", member="lead", text=text)
        wait(lambda: len(ctx.replied(chat, text)) > n, f"回复「{text}」", 60)

    def remembers():
        """The prompts its model got last."""
        return json.loads([line for line in t.fake.calls().splitlines() if "remembers " in line][-1].split("remembers ", 1)[1].split(" ", 1)[1])

    say("记住：甲")
    say("[change 乙.txt] 记住：乙")
    c(remembers()[-2:] == ["记住：甲", "[change 乙.txt] 记住：乙"], f"撤回之前两条都在 Agent 的会话里（{remembers()}）")
    folder = ctx.api("GET", ctx.at(chat))["run"]["workdir"]
    changed = os.path.join(folder, "乙.txt")
    c.must(os.path.isfile(changed), f"Agent 写了 {changed}")
    before = read_file(changed)

    offer = lambda: ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["sessions"]["member:lead"]["retract"]  # noqa: E731
    asked = wait(offer, "可以撤回刚才那条", 20)
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: r["conversations"]["member:lead"]["retract"] == asked["id"], "输入框知道可以撤回哪一条", on=("draft member:lead ",))
        ctx.app.do(f"open {ctx.owner(chat)}:{chat}", "draft member:lead ", "press escape")
    else:
        h.act("retract", member="lead", id=asked["id"])
    told = wait(lambda: h.has("session.rewind"), "Agent 忘掉了没有记录在案", 60)[0]["data"]
    c(told["done"] is True and told["id"] == asked["id"], f"Agent 在自己的会话里忘掉了它（{told}）")
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: [b["via"] for b in r["conversations"]["member:lead"]["bubbles"]][-1] == stays, f"那条消息下面写着「{stays}」")
        ctx.app.do(f"open {ctx.owner(chat)}:{chat}", "draft member:lead ", f"shot {chat}-forgot")
        c(drawn(ctx.app.picture(f"{chat}-forgot")), f"应用：撤回后的会话画出来了（{chat}-forgot.png）")
    c(read_file(changed) == before, "Agent 写的文件原样留着")

    say("还记得什么")
    c(remembers()[-2:] == ["记住：甲", "还记得什么"], f"Agent 记得甲，不记得乙；新消息原样发出，没有另加说明（{remembers()}）")
    sessions = {e["data"]["session"] for e in h.has("session.prompt")}
    c(len(sessions) == 1, f"一直是同一个会话（{sessions}）")
