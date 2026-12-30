"""A chat whose agent errors on the prompt, as OpenCode does when its model is down, and a team's lead whose agent
does after its delivery."""

from app import drawn
from lib import wait
from scenarios import openings, scenario, why_failed


@scenario("chat-failed", own=True)
def chat_failed(ctx, c):
    """对话里 Agent 一收到消息就报错（OpenCode 的模型不可用时就是这样）：对话页写着服务端给的原因，页面不被这张卡片撑出窗口，标题和输入框都还在窗口里；离开再回来、重启服务之后，原因和怎么处理都还在；下一轮成功后，上方的卡片收起，那一轮的位置仍写着原因。团队交付以后，用户接着说的一轮这样出错时也一样：任务还是已交付，写着原因，重启服务后还在，再说一句负责人回到原来的会话接着做；这一轮做到一半时重启服务，也写明没做完，再说一句就接着做"""
    # A server of its own: this scenario restarts it.
    with ctx.private("chat-failed") as ctx:
        after_delivery(ctx, c)
        failed(ctx, c)


def after_delivery(ctx, c):
    t = ctx.team("teamfail", members=("m1",))
    run = t.run("写一份说明")
    run.lead()
    run.finish("做好了")
    path = f"{ctx.at(run.id)}/view?session=member:lead&detail=1&lang=zh"

    def told():
        """What the server says of it: the notice, the lines where turns failed, and the run's status."""
        view = ctx.api("GET", path)
        lines = [x.get("text", "") for x in view["lines"].values() if x.get("text", "").startswith("✕ ")]
        return view["run"].get("problem") or {}, lines, view["run"]["status"]

    run.act("message", member="lead", text="[fail] 合并吧")
    failed = run.wait_event("lead.failed", data__next="person")
    problem, lines, status = told()
    c("Model is unavailable" in problem.get("title", "") and problem["context"] == "上一轮没有成功" and len(lines) == 1 and problem["title"] in lines[0]
      and status == "delivered" and len(run.has("run.delivered")) == 1,
      f"服务端：交付后的一轮出错，写明原因和「上一轮没有成功」，任务还是已交付（{problem}，{lines}，{status}）")
    if ctx.app:
        ctx.app.until(lambda s: s["run"]["id"] == run.id and s["run"]["loaded"] and s["run"]["status"] == "delivered"
                      and why_failed(s) == (s["run"]["problem"], lines) and s["run"]["problem"]["title"] == problem["title"],
                      "应用：任务页写着这一轮为什么没有成功", f"open {ctx.owner(run.id)}:{run.id}", "page talk", "shot team-failed")
        c(drawn(ctx.app.picture("team-failed")), "应用：任务页上方的卡片和那一轮的位置都写着原因，和服务端一致（team-failed.png）")
    ctx.server.stop()
    ctx.server.start()
    if ctx.app:
        ctx.app.ready()
    c(told() == (problem, lines, status), "重启服务后原因还在，任务还是已交付")
    session = lambda: [e["data"]["session"] for e in run.has("member.status", actor="lead") if e["data"].get("session")]  # noqa: E731
    before = session()
    run.act("message", member="lead", text="现在好了吗 [write note.md]")
    wait(lambda: len(run.has("run.delivered")) == 2, "再说一句，负责人接着做完并再交付")
    c(session()[-1] == before[-1] and len(session()) > len(before) and told() == ({}, lines, "delivered") and len(run.has("lead.failed")) == 1
      and failed["data"]["error"], f"再说一句，负责人回到原来的会话接着做，提示收起，那一轮的位置仍写着原因（{told()}）")
    cut_off(ctx, c, run, t, told)


def cut_off(ctx, c, run, t, told):
    """Janus restarts, as every update does, in the middle of a turn after the delivery."""
    run.act("message", member="lead", text="[stay] 再补一段")
    wait(lambda: "stays" in t.fake.calls(), "负责人在这一轮里", 60)
    ctx.server.stop()
    ctx.server.start()
    problem, lines, status = told()
    c("重启" in problem.get("title", "") and "再发一条消息" in problem["fix"] and problem["context"] == "上一轮没有成功" and len(lines) == 2
      and problem["title"] in lines[1] and status == "delivered" and len(run.has("lead.failed")) == 2,
      f"这一轮做到一半时重启服务：写明没做完和怎么接着做，任务还是已交付（{problem}，{lines}，{status}）")
    if ctx.app:
        ctx.app.ready()
        ctx.app.until(lambda s: s["run"]["id"] == run.id and s["run"]["loaded"] and why_failed(s) == (s["run"]["problem"], lines) and s["run"]["problem"]["title"] == problem["title"],
                      "应用：任务页写着这一轮被重启打断", f"open {ctx.owner(run.id)}:{run.id}", "page talk", "shot team-cut-off")
        c(drawn(ctx.app.picture("team-cut-off")), "应用：任务页上方的卡片和那一轮的位置都写着被重启打断（team-cut-off.png）")
    delivered = len(run.has("run.delivered"))
    run.act("message", member="lead", text="接着做 [write more.md]")
    wait(lambda: len(run.has("run.delivered")) > delivered, "再说一句，负责人接着做完并再交付")
    c(told() == ({}, lines, "delivered") and len(run.has("lead.failed")) == 2, f"做完以后提示收起，那一轮的位置仍写着（{told()}）")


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
