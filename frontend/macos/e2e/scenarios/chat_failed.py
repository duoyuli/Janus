"""A chat whose agent errors on the prompt, as OpenCode does when its model is down
(docs/domains/20261120-chats.md)."""

from app import drawn
from lib import wait
from scenarios import scenario


@scenario("chat-failed")
def chat_failed(ctx, c):
    """对话里 Agent 一收到消息就报错（OpenCode 的模型不可用时就是这样）：对话页写着服务端给的原因，页面不被这张卡片撑出窗口，标题和输入框都还在窗口里"""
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
