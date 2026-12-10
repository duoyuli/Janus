"""What went wrong, said so the person knows what to do next: a refused request, a failed attempt,
the problem shown until it is closed and reported from the app
(docs/interfaces/20261031-http_api.md#errors, docs/architecture/20261031-ui_conventions.md#errors)."""

from app import drawn
from lib import subtask
from scenarios import scenario


@scenario("problems")
def problems(ctx, c):
    """报错有指引：被拒的请求返回发生了什么、该怎么办和按钮，按请求的语言写；子任务因为 Agent 没登录失败时，任务页说去「设置 › Agent」重新登录并给出按钮；应用里出错的卡片留着直到关掉，「反馈这个问题」把原话填进反馈框等人确认"""
    # A refused request: what happened and what to do, in the language asked.
    code, text = ctx.api_error("GET", "/api/runs/no-such-run")
    c(code == 404 and text.startswith("任务不存在：") and "刷新" in text, f"不存在的任务：说不存在，也说可能刚被删掉、刷新再看（{text}）")
    code, text = ctx.api_error("GET", "/api/runs/no-such-run?lang=en")
    c(code == 404 and text.startswith("The run does not exist"), f"按请求的语言写（{text}）")
    try:
        ctx.api("POST", "/api/inbox/marks", b"{")
        c(False, "坏的请求体应当被拒绝")
    except Exception as e:  # noqa: BLE001 - the ApiError the request raises
        p = getattr(e, "problem", None) or {}
        c(p.get("owner") == "janus" and "反馈" in p.get("fix", ""), f"请求体坏了不是人的错：说是 Janus 的问题，请反馈（{p}）")

    # A subtask whose agent is signed out: the attempt's problem says where to sign in again.
    t = ctx.team("problems", members=("m1",), script={"T1": ["auth"]})
    run = t.run("会因为没登录失败的目标")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.wait_event("subtask.failed", subtask="T1", timeout=60)
    view = ctx.api("GET", f"/api/runs/{run.id}/view")
    t1 = next(x for x in view["subtasks"] if x["id"] == "T1")
    p = t1["attempts"][-1].get("problem") or {}
    c(p.get("title", "").startswith("problems m1 没有登录") and "设置 › Agent" in p.get("fix", "")
      and p.get("actions", [{}])[0].get("to", {}).get("place") == "agents" and "Authentication required" in p.get("detail", ""),
      f"Agent 没登录：说去「设置 › Agent」重新登录，按钮打开那里，原话在详细信息里（{p}）")
    ctx.ui(c, run.id, lambda r, s: any(x["id"] == "T1" and (x.get("problem") or {}).get("title") == p["title"] for x in r["subtasks"]),
           "子任务的失败显示服务端的说法和该做什么", pages=("subtask:T1",))

    if not ctx.app:
        return
    app = ctx.app
    # A refusal in the app: a card that stays until closed, with what to do.
    st = app.until(lambda s: any(p["context"] == "改时区失败" for p in s["problems"]),
                   "应用里出错的卡片", "open settings:general", "time-zone Mars/Olympus")
    shown = st["problems"][-1]
    c(shown["context"] == "改时区失败" and shown["title"], f"应用：出错的卡片写着在做什么、出了什么问题（{shown}）")
    app.do("shot problem-card")
    c(drawn(app.picture("problem-card")), "应用：出错的卡片画出来了（problem-card.png）")
    st = app.do("open settings:general")
    c(st["problems"] and st["problems"][-1] == shown, "应用：卡片不会自己消失，等人关掉")
    st = app.do("problem-report")
    c(st["feedback"]["open"] and st["feedback"]["text"].startswith("改时区失败：") and shown["title"] in st["feedback"]["text"],
      f"应用：「反馈这个问题」打开设置 › 关于的反馈一节，把原话填进去等人确认（{st['feedback']['text'][:80]}）")
    st = app.do("problem-close")
    c(not st["problems"], "应用：关掉以后卡片没了")
