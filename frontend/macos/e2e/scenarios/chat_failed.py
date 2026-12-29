"""A chat whose agent errors on the prompt, as OpenCode does when its model is down."""

from app import drawn
from lib import wait
from scenarios import openings, scenario, why_failed


@scenario("chat-failed", own=True)
def chat_failed(ctx, c):
    """对话里 Agent 一收到消息就报错（OpenCode 的模型不可用时就是这样）：对话页写着服务端给的原因，页面不被这张卡片撑出窗口，标题和输入框都还在窗口里；离开再回来、重启服务之后，原因和怎么处理都还在；下一轮成功后，上方的卡片收起，那一轮的位置仍写着原因"""
    # A server of its own: this scenario restarts it.
    with ctx.private("chat-failed") as ctx:
        failed(ctx, c)


def failed(ctx, c):
    t = ctx.team("chatfail", members=("m1",), member_kind="opencode")
    chat = ctx.open_chat(t.member("m1"))
    if ctx.app:
        st = ctx.ui(c, chat.id, lambda r, s: r["status"] == "running" and s["composerInWindow"] is True, "OpenCode 的对话打开着，输入框在窗口里")
    chat.act("message", member="lead", text="[fail] review 一下 readme")
    wait(lambda: chat.has("run.failed"), "Agent 报错后对话失败", 60)
    problem = ctx.api("GET", f"{ctx.at(chat.id)}/view")["run"]["problem"]
    c("Model is unavailable" in problem["title"], f"服务端把 Agent 的报错写成对话的问题（{problem['title']}）")
    if not ctx.app:
        return
    st = ctx.app.until(lambda s: s["run"]["status"] == "failed" and s["run"]["loaded"], "应用读到对话失败", f"open solo:{chat.id}")
    st = ctx.app.do(f"open solo:{chat.id}", "shot chat-failed")
    c(st["composerInWindow"] is True and drawn(ctx.app.picture("chat-failed")),
      f"应用：失败卡片放在会话上方，页面没被撑出窗口，输入框还在窗口里（composerInWindow={st['composerInWindow']}，chat-failed.png）")

    def still(s):
        problem, lines = why_failed(s)
        return (s["run"]["id"] == chat.id and s["run"]["loaded"] and s["run"]["status"] == "running" and "Model is unavailable" in problem.get("title", "")
                and problem["fix"] and len(lines) == 1 and problem["title"] in lines[0] and problem["fix"] in lines[0])

    # Looking at the chat again opens its session again: that is no turn that got through.
    def again(what):
        before = openings(chat)
        ctx.app.do("open inbox")
        ctx.app.until(lambda s: openings(chat) > before and still(s), what, f"open solo:{chat.id}", show=why)
        c(True, f"应用：{what}")

    def why(s):
        return {"status": (s.get("run") or {}).get("status"), "why": s.get("run") and why_failed(s)}

    again("离开再回来，会话重新打开了，上方的卡片和那一轮的位置都还写着原因和怎么处理")
    ctx.server.stop()
    ctx.server.start()
    ctx.app.ready()
    again("重启服务后再打开，也都还在")
    ctx.app.do("shot chat-failed-again")
    c(drawn(ctx.app.picture("chat-failed-again")), "应用：重新打开的对话写着上一轮为什么没有成功（chat-failed-again.png）")
    chat.act("message", member="lead", text="现在好了吗")
    st = ctx.app.until(lambda s: chat.has("member.message") and s["run"]["status"] == "running" and not why_failed(s)[0], "下一轮成功后卡片收起", show=why)
    lines = why_failed(st)[1]
    c(len(lines) == 1 and "Model is unavailable" in lines[0], f"应用：下一轮成功后，上方的卡片收起，那一轮的位置仍写着原因（{lines}）")
