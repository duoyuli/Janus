"""The agents an agent hands work to by itself, as the person sees them in its conversation. What the service makes of
them is in backend/src/tests/flow/subagents.rs."""

import json

from app import drawn
from lib import wait
from scenarios import scenario


@scenario("subagents", budget=90)
def subagents(ctx, c):
    """Agent 自己派出的子 Agent：在对话里各占一行，写着名字、此刻在做什么和用时；「打开」在右侧看它的全程，只读，没有输入框，主对话里没有它说的话；做完后写着用时和结果，换页再回来还在；里层的从外层打开，Esc 一层层回来；要审批时那一行和审批卡都写着是谁在要，答了接着做；停下这一轮，它们也停；它们不在成员名单里"""
    t = ctx.team("subagents", members=("m1",))
    h = ctx.open_chat(t.member("m1"))

    def served(path="", lang="zh"):
        return ctx.api("GET", f"{ctx.at(h.id)}{path}/view?session=member:lead&events=1&detail=1&lang={lang}")

    def kids():
        lines = sorted(((int(seq), line) for seq, line in served()["lines"].items() if line["kind"] == "subagent"), key=lambda x: x[0])
        return [line for _, line in lines]

    def say(how, n):
        """Say it, and wait until the last `n` lines are at their last step."""
        h.act("message", member="lead", text=f"[kids:{how}] 分头查一下")
        wait(lambda: len([k for k in kids() if "pytest" in k.get("doing", "")]) == n, f"{n} 个子 Agent 在做最后一步", 60)

    def drawn_kids(r):
        return r["conversations"]["member:lead"]["subagents"]

    say("two", 2)
    first, second = kids()
    c(first["name"] == "查还有哪些列表用了同样的排序" and second["name"] == "看看测试怎么跑", f"两个子 Agent 各一行（{first['name']} / {second['name']}）")
    if ctx.app:
        st = ctx.ui(c, h.id, lambda r, s: [(k["name"], k["state"]) for k in drawn_kids(r)] == [(k["name"], "running") for k in (first, second)]
                    and all("pytest" in k["doing"] for k in drawn_kids(r)), "对话里两行子 Agent，写着此刻在做什么", on=("size 1280x860",), pages=("talk",))
        st = ctx.app.until(lambda s: ((s["run"] or {}).get("subagent") or {}).get("loaded") and s["run"]["subagent"]["said"] == [] and s["run"]["subagent"]["asked"],
                           "「打开」显示它的过程", f"click 打开「{first['name']}」", f"shot {h.id}-subagent")
        page = st["run"]["subagent"]
        c(page["id"] == first["id"] and page["asked"] == [first["name"] + "，查完用一句话告诉我。"], f"应用：右侧是它的全程，开头是派给它的话（{page['asked']}）")
        c(drawn(ctx.app.picture(f"{h.id}-subagent")), f"应用：子 Agent 的全程画出来了（{h.id}-subagent.png）")
    t.fake.touch("kids-go")
    wait(lambda: [k["state"] for k in kids()] == ["done", "done"], "两个都做完", 60)
    wait(lambda: h.has("turn.completed") or not ctx.api("GET", f"{ctx.at(h.id)}/view?session=member:lead")["sessions"]["member:lead"]["busy"], "这一轮结束", 60)
    answer = f"{first['name']}：查完了，一共 3 处。"
    view = served()
    c(not any(e["data"].get("text") == answer for e in view["events"]), "主对话里没有子 Agent 说的话")
    c(kids()[0]["said"] == answer and kids()[0]["took"], f"做完的一行写着用时和结果（{kids()[0]['took']}，{kids()[0]['said']}）")
    c([m["name"] for m in ctx.api("GET", ctx.at(h.id))["run"]["snapshot"]["members"]] == [ctx.api("GET", ctx.at(h.id))["run"]["snapshot"]["members"][0]["name"]],
      "子 Agent 不在成员名单里")
    if ctx.app:
        st = ctx.app.until(lambda s: answer in ((s["run"] or {}).get("subagent") or {}).get("said", []), "打开着的全程跟到它的结果")
        c(True, "应用：打开着的全程跟到它的结果")
        # Left and come back to: read again from the agent's own session.
        ctx.app.until(lambda s: s["run"] and s["run"]["id"] == h.id and s["run"]["subagent"] is None and drawn_kids(s["run"]), "换页回来，两行还在",
                      "page talk", "open inbox", f"open solo:{h.id}", "density detail")
        st = ctx.app.until(lambda s: s["run"] and s["run"]["id"] == h.id and answer in ((s["run"]["subagent"]) or {}).get("said", []), "换页回来后再打开",
                           f"page subagent:{first['id']}")
        c(st["run"]["subagent"]["tabs"] == [first["name"]], f"应用：换页回来还能打开，标签写着它的名字（{st['run']['subagent']['tabs']}）")
        ctx.app.do("page talk", f"shot {h.id}-subagents-done")
        c(drawn(ctx.app.picture(f"{h.id}-subagents-done")), f"应用：做完后的两行画出来了（{h.id}-subagents-done.png）")

    # One that hands work on: the inner one is on the outer one's page only.
    say("nest", 1)
    outer = kids()[-1]
    c(len(kids()) == 3, "里层的子 Agent 不在主对话里")
    if ctx.app:
        st = ctx.app.until(lambda s: [k["name"] for k in ((s["run"] or {}).get("subagent") or {}).get("subagents", [])] == ["再往里查一层"],
                           "外层的全程里有里层一行", f"page subagent:{outer['id']}")
        inner = st["run"]["subagent"]["subagents"][0]
        st = ctx.app.until(lambda s: "内层说的话，只在内层里。" in ((s["run"] or {}).get("subagent") or {}).get("said", []), "打开里层", f"click 打开「{inner['name']}」",
                           f"shot {h.id}-subagent-inner")
        c(st["run"]["subagent"]["tabs"] == [outer["name"], inner["name"]], f"应用：里层在外层上面打开，两个标签（{st['run']['subagent']['tabs']}）")
        c("「分两步查清楚」派给它的" in json.dumps(served(f"/subagents/{inner['id']}")["lines"], ensure_ascii=False), "里层的开头写着是外层派给它的")
        st = ctx.app.until(lambda s: ((s["run"] or {}).get("subagent") or {}).get("id") == outer["id"], "Esc 回到外层", "key escape")
        st = ctx.app.until(lambda s: s["run"]["subagent"] is None, "再按 Esc 关掉面板", "key escape")
        c(True, "应用：Esc 先回到外层，再关掉面板")
    # Stopped with the turn.
    h.act("interrupt", member="lead")
    wait(lambda: kids()[-1]["state"] == "stopped", "停下这一轮，子 Agent 也停", 60)
    c(kids()[-1]["badge"]["text"] == "已停止", "停下的一行写着「已停止」")
    c(served(lang="en")["lines"] and [line["badge"]["text"] for line in served(lang="en")["lines"].values() if line.get("state") == "stopped"] == ["Stopped"], "英文界面写着 Stopped")

    # One of them asks: whose it is stands in its line and on the card, and it goes on once answered.
    h.act("message", member="lead", text="[kids:ask] 推上去")
    wait(lambda: kids()[-1]["state"] == "asking", "子 Agent 在等审批", 60)
    asks = next(k for k in served()["cards"] if k["kind"] == "approval")
    c("子 Agent" in asks["title"] and ["子 Agent", kids()[-1]["name"]] in [list(f) for f in asks["facts"]], f"审批卡写着是哪个子 Agent 在要（{asks['title']}，{asks['facts']}）")
    if ctx.app:
        ctx.ui(c, h.id, lambda r, s: drawn_kids(r) and drawn_kids(r)[-1]["state"] == "asking" and drawn_kids(r)[-1]["badge"], "要审批的那一行写着在等审批", pages=("talk",))
    allow = next(a["body"] for a in asks["actions"] if a.get("prominent"))
    h.act(allow["type"], **{k: v for k, v in allow.items() if k != "type"})
    wait(lambda: "pytest" in kids()[-1].get("doing", ""), "批准后接着做", 60)
    t.fake.touch("kids-go")
    wait(lambda: kids()[-1]["state"] == "done", "做完", 60)
    c(True, "批准后它接着做完")
    ctx.api("DELETE", ctx.at(h.id))
