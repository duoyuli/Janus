"""Taking back the person's newest message (docs/domains/20261031-run_lifecycle.md#retract)."""

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.journeys import PNG


@scenario("retract")
def retract(ctx, c):
    """撤回最近一条消息：输入框为空时按 Esc 撤回，正文和图片回到输入框；数字员工正在处理它时先停下这一轮，改好再发时告诉它以新的为准；只能撤回最近一条"""
    t = ctx.team("retract", members=("m1",))
    chat = ctx.api("POST", "/api/chats", {"role": t.member("m1")})["id"]

    def events():
        return ctx.api("GET", f"/api/runs/{chat}")["events"]

    def prompts():
        return [e["data"]["prompt"] for e in events() if e["type"] == "session.prompt" and e["data"].get("channel") == "followup"]

    def offer():
        return ctx.api("GET", f"/api/runs/{chat}/view?session=agent:lead")["sessions"]["agent:lead"]["retract"]

    wait(lambda: [e for e in events() if e["type"] == "agent.status" and e["data"].get("turn") == "idle"], "会话打开后等用户先说", 60)
    ctx.api("POST", f"/api/runs/{chat}/actions",
            {"type": "message", "agent": "lead", "text": "[slow] 写错了", "images": [{"data": PNG, "name": "草图.png", "mimeType": "image/png"}]})
    wait(lambda: prompts(), "数字员工开始处理第一条消息", 60)
    first = offer()
    c(first and first["text"] == "[slow] 写错了" and len(first["images"]) == 1,
      f"服务端：可以撤回刚发的消息，给出正文和一张图片（{first}）")

    # Another conversation, an older message or a made-up id cannot be taken back.
    for body, what in (({"agent": "m1", "id": first["id"]}, "别的会话"), ({"agent": "lead", "id": "m-nothing"}, "不存在的消息")):
        code, _ = ctx.api_error("POST", f"/api/runs/{chat}/actions", dict(body, type="retract"))
        c(code == 400, f"撤回{what}的消息被拒绝（{code}）")

    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: r["conversations"]["agent:lead"]["retract"] == first["id"],
                    "输入框知道可以撤回哪一条", on=("draft agent:lead ",))
        # Esc in the empty composer takes the message back into it, words and image both.
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("drafts", {}).get("agent:lead") == "[slow] 写错了"
                           and s["run"]["draftImages"].get("agent:lead") == 1,
                           "按 Esc 后消息回到输入框", f"open run:{chat}", "draft agent:lead ", "press escape")
        c(True, f"应用：按 Esc 撤回，正文和图片回到输入框（{st['run']['drafts']['agent:lead']} / {st['run']['draftImages']['agent:lead']} 张图片）")
    else:
        ctx.api("POST", f"/api/runs/{chat}/actions", {"type": "retract", "agent": "lead", "id": first["id"]})

    taken = wait(lambda: [e for e in events() if e["type"] == "message.retracted"], "撤回记录在案", 60)[0]
    c(taken["data"] == {"id": first["id"], "read": True, "stopped": True}, f"数字员工已经读到，这一轮停下（{taken['data']}）")
    c(any(e["type"] == "session.interrupted" for e in events()), "正在处理的这一轮被停下")
    c(offer() is None, "撤回之后没有可以再撤回的")
    c(ctx.api("GET", f"/api/runs/{chat}")["run"]["goal"] == "", "第一条消息撤回后对话没有标题")
    view = ctx.api("GET", f"/api/runs/{chat}/view?session=agent:lead")
    shown = [view["lines"].get(str(r["seq"]), {}) for r in view["sessions"]["agent:lead"]["rows"] if r["kind"] == "item"]
    served = [i for line in shown if line.get("kind") == "bubbles" for i in line["items"]]
    c([i["via"] for i in served] == ["已撤回"], f"服务端：撤回的消息标着「已撤回」（{[i['via'] for i in served]}）")
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: r["conversations"]["agent:lead"]["retract"] is None
                    and [b["via"] for b in r["conversations"]["agent:lead"]["bubbles"]] == [i["via"] for i in served],
                    "撤回的消息在会话里标着「已撤回」，和服务端一致")
        st = ctx.app.until(lambda s: s["chatTitles"].get(chat) == "", "侧栏的对话标题跟着撤回", f"open run:{chat}")
        c(True, "应用：第一条消息撤回后，侧栏的对话标题回到「新对话」，和服务端一致")
        ctx.app.do(f"open run:{chat}", f"shot {chat}-retracted")
        c(drawn(ctx.app.picture(f"{chat}-retracted")), f"应用：撤回后的会话和输入框画出来了（{chat}-retracted.png）")
        # The words come back to be edited: the person sends the corrected one from the composer.
        ctx.app.do(f"open run:{chat}", "draft agent:lead 改好的", "press command-return")
    else:
        ctx.api("POST", f"/api/runs/{chat}/actions", {"type": "message", "agent": "lead", "text": "改好的"})
    wait(lambda: len(prompts()) == 2, "改好的消息发给数字员工", 60)
    second = prompts()[1]
    c(second.startswith("（我撤回了上一条消息") and "写错了" in second and "\n\n改好的" in second,
      f"改好再发时，数字员工先读到以这条为准（{second[:80]}）")
    sent = [e for e in events() if e["type"] == "user.message" and e["data"].get("text", "").startswith("改好的")]
    c(sent and sent[0]["data"].get("replaces") == first["id"], "会话里的消息只是用户写的话，记着它接替哪一条")
    # From the app the image taken back goes out again with the corrected words.
    c(not ctx.app or len(sent[0]["data"].get("images", [])) == 1, "应用：撤回时放回输入框的图片随改好的消息一起发出")
    c(ctx.api("GET", f"/api/runs/{chat}")["run"]["goal"] == "改好的", "改好的消息成为对话的标题")
    if ctx.app:
        ctx.app.until(lambda s: s["chatTitles"].get(chat) == "改好的", "侧栏的对话标题换成改好的消息")
        c(True, "应用：侧栏的对话标题换成改好的消息")
    ctx.api("POST", f"/api/runs/{chat}/actions", {"type": "interrupt", "agent": "lead"})
    ctx.api("DELETE", f"/api/runs/{chat}")
