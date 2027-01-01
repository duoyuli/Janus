"""A turn as its agent does it: what it asks holds up nothing else, its context is read while it works, and its
thoughts and its words stay in the order they came."""

from app import drawn
from lib import wait
from scenarios import scenario

LEAD = "member:lead"


@scenario("as-it-comes", budget=60)
def as_it_comes(ctx, c):
    """两个审批同时来：两张卡片都在，等的时候 Agent 接着说话、跑命令，上下文用量跟着变，先答第二个也行；一轮里思考、正文和命令交替，重开后顺序不变，用量还在"""
    t = ctx.team("as-it-comes", members=("m1",))
    chat = ctx.open_chat(t.member("m1"), what="会话打开")
    chat.act("message", member="lead", text="[ask-two] 发布")
    wait(lambda: len(chat.has("approval.requested")) == 2, "两个审批都来了", 30)
    first, second = (e["data"]["key"] for e in chat.has("approval.requested"))

    def served():
        return ctx.api("GET", f"{ctx.at(chat.id)}/view?session={LEAD}&detail=1")

    def texts(rows):
        """What the turn's rows say, the calls and thoughts between them in place, each drawn group of them as 「做」."""
        return [r.get("text") or "做" for r in rows if r["kind"] in ("text", "reply", "activity")]

    def conv(s):
        return s["run"]["conversations"][LEAD]

    wait(lambda: any("文档看完了" in e["text"] for e in chat.has("member.message")), "等审批时它说的话", 30)
    view = served()
    c({x["key"] for x in view["cards"]} == {first, second}, "服务端：两个审批都在等，它说的话已经在会话里")
    c(view["sessions"][LEAD]["usage"]["meter"] == "30% · 61K / 200K" and not chat.has("session.usage"),
      f"服务端：一轮还没完，就看得到上下文用量（{view['sessions'][LEAD]['usage']['meter']}）")
    if ctx.app:
        st = ctx.ui(c, chat.id, lambda r, s: {x["key"] for x in r["cards"]} == {first, second} and conv(s)["meter"] == "30% · 61K / 200K",
                    "两张审批卡片都在，上下文用量是这一轮里的最新值")
        c([x["key"] for x in conv(st)["requests"]] == [first, second], f"应用：两个请求按来的先后排在输入框上方（{conv(st)['requests']}）")
        ctx.app.do("page talk", "shot as-it-comes-both")
        c(drawn(ctx.app.picture("as-it-comes-both")), "应用：审批等着，正文照常（as-it-comes-both.png）")

    chat.act("approve", key=second, allow=False)
    wait(lambda: any("npm 不做了" in e["text"] for e in chat.has("member.message")), "第二个答了就接着做", 30)
    c([x["key"] for x in served()["cards"]] == [first], "服务端：先答第二个，第一个还在等")
    if ctx.app:
        st = ctx.app.until(lambda s: [x["key"] for x in s["run"]["cards"]] == [first], "应用：只剩第一张卡片")
        ctx.app.do("shot as-it-comes-one", "dock-answer primary")
    else:
        chat.act("approve", key=first, allow=True)
    wait(lambda: ctx.replied(chat.id, "[ask-two] 发布"), "两个都答了，这一轮做完", 30)
    c([e["data"]["key"] for e in chat.has("approval.granted")] == [first] and [e["data"]["key"] for e in chat.has("approval.denied")] == [second],
      "各答各的：第一个批准，第二个拒绝")
    c([e["data"]["used"] for e in chat.has("session.usage") if "used" in e["data"]] == [61000], "一轮的上下文用量只记一条")

    # Thoughts, messages and a command in turn.
    chat.act("message", member="lead", text="[play:pieces] 开始")
    told = ("member.thought", "member.message", "tool.call")
    began = max(e["seq"] for e in chat.events())

    def order():
        return [e["type"].split(".")[1] for e in chat.events() if e["seq"] > began and e["type"] in told]

    want = ["thought", "message", "thought", "thought", "message", "message", "call", "thought", "message"]
    wait(lambda: order() == want, "思考、正文和命令按来的先后记下", 30)
    c(True, "一轮里思考、正文和命令交替，记录的顺序和 Agent 做的一样")
    want = ["做", "先说一句。", "做", "第二条。\n\n第三条。", "做", "收尾。"]
    if ctx.app:
        st = ctx.app.until(lambda s: texts(conv(s)["rows"])[-6:] == want, "应用：做着的时候，正文在它前后的思考和命令之间", "density detail",
                           show=lambda s: texts(conv(s)["rows"]))
        ctx.app.do("shot as-it-comes-order")
    t.fake.touch("play-go")
    wait(lambda: ctx.replied(chat.id, "[play:pieces] 开始"), "这一轮做完", 30)
    if ctx.app:
        st = ctx.app.until(lambda s: texts(conv(s)["rows"])[-7:-1] == want or texts(conv(s)["rows"])[-6:-1] == want[:-1], "应用：离开再打开，顺序不变", "open inbox",
                           f"open {ctx.owner(chat.id)}:{chat.id}", show=lambda s: texts(conv(s)["rows"]))
        c(conv(st)["meter"] == "30% · 61K / 200K", f"应用：重开后上下文用量还在（{conv(st)['meter']}）")
        ctx.app.do("shot as-it-comes-reopened", "density summary")
        c(drawn(ctx.app.picture("as-it-comes-reopened")), "应用：重开后的会话画出来了（as-it-comes-reopened.png）")
