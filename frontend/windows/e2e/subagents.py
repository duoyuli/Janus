"""The agents an agent hands work to by itself, as its conversation shows them. What the service makes of them is in
backend/src/tests/flow/subagents.rs."""

from app import drawn
from lib import wait
from scenarios import scenario


@scenario("subagents")
def subagents(ctx, c):
    """Agent 自己派出的子 Agent：在对话里各占一行，写着此刻在做什么；点开在右侧看它的全程，只读；做完后那一行写着结果；里层的从外层打开，Esc 先回外层再关掉；停下这一轮，它们也停；深色和英文"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    h = ctx.open_chat(ctx.employee)

    def kids(lang="zh"):
        view = ctx.api("GET", f"{ctx.at(h.id)}/view?session=member:lead&events=1&detail=1&lang={lang}")
        return [line for _, line in sorted(((int(seq), line) for seq, line in view["lines"].items() if line["kind"] == "subagent"), key=lambda x: x[0])]

    def say(how, n):
        h.act("message", member="lead", text=f"[kids:{how}] 分头查一下")
        wait(lambda: len([k for k in kids() if "pytest" in k.get("doing", "")]) == n, f"{n} 个子 Agent 在做最后一步", 60)

    say("two", 2)
    first = kids()[0]
    app = ctx.open()
    app.ready()
    here = f"open solo:{h.id}"
    st = app.until(lambda s: s["run"] and [k["state"] for k in s["run"]["subagents"]] == ["running"] * 2 and all("pytest" in k["words"] for k in s["run"]["subagents"]), "两行子 Agent，写着此刻在做什么", "appearance light", here)
    app.do("shot subagents")
    st = app.until(lambda s: s["run"]["subagent"] and s["run"]["subagent"]["loaded"] and s["run"]["subagent"]["rows"], "点开看它的全程", f"click 打开「{first['name']}」")
    app.do("shot subagent", "appearance dark", "shot subagent-dark", "appearance light")
    c(st["run"]["panel"] == f"subagent:{first['id']}" and all(drawn(app.picture(p)) for p in ("subagents", "subagent", "subagent-dark")), "浅色和深色（subagents.png、subagent.png、subagent-dark.png）")
    ctx.fake.touch("kids-go")
    answer = f"{first['name']}：查完了，一共 3 处。"
    app.until(lambda s: s["run"]["subagent"]["said"] == answer, "打开着的全程跟到它的结果")
    wait(lambda: [k["state"] for k in kids()] == ["done", "done"], "两个都做完", 60)
    c(kids()[0]["said"] == answer, f"做完的一行写着结果（{kids()[0]['said']}）")

    say("nest", 1)
    outer = kids()[-1]
    st = app.until(lambda s: [k["name"] for k in (s["run"]["subagent"] or {}).get("subagents", [])] == ["再往里查一层"], "外层的全程里有里层一行", f"page subagent:{outer['id']}")
    app.until(lambda s: s["run"]["subagent"]["tabs"] == [outer["name"], "再往里查一层"] and s["run"]["subagent"]["said"] == "内层说的话，只在内层里。", "里层在外层上面打开", "click 打开「再往里查一层」")
    app.do("shot subagent-inner")
    app.until(lambda s: s["run"]["panel"] == f"subagent:{outer['id']}", "Esc 回到外层", "key escape")
    app.until(lambda s: s["run"]["panel"] is None, "再按一次关掉", "key escape")
    h.act("interrupt", member="lead")
    app.until(lambda s: [(k["state"], k["badge"]) for k in s["run"]["subagents"]][-1:] == [("stopped", "已停止")], "停下这一轮，子 Agent 也停")
    c(kids("en")[-1]["badge"]["text"] == "Stopped", "英文写着 Stopped")
