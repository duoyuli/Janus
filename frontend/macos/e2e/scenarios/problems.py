"""What went wrong, said so the person knows what to do next: a refused request, a failed attempt,
the problem shown until it is closed and reported from the app with its logs
(docs/interfaces/20261031-http_api.md#errors, docs/architecture/20261206-macos_ui_conventions.md#errors)."""

import os
from urllib.parse import parse_qs, urlsplit

from app import drawn
from lib import subtask
from scenarios import scenario


@scenario("problems")
def problems(ctx, c):
    """报错有指引：被拒的请求返回发生了什么、该怎么办和按钮，按请求的语言写；子任务因为 Agent 没登录失败时，任务页说去「设置 › Agent」重新登录并给出按钮；它的日志随问题一起反馈；应用里出错的卡片留着直到关掉，点 × 的边上也关得掉，「反馈这个问题」直接打开填好问题、版本和日志的 GitHub 新建 issue 页；在表单里保存失败，原因写在表单里，也关得掉"""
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

    # A subtask whose agent is signed out: its retry gets nowhere either, so Janus pauses the run;
    # the attempt's problem and the pause both say where to sign in again.
    t = ctx.team("problems", members=("m1",), script={"T1": ["auth"]})
    run = t.run("会因为没登录停下的目标")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.wait_event("run.paused", actor="janus", timeout=60)
    view = ctx.api("GET", f"{ctx.at(run.id)}/view")
    note = view.get("pauseNote") or {}
    c("设置 › Agent" in note.get("fix", "") and [a["label"] for a in note.get("actions", [])][:1] == ["继续"]
      and any((a.get("to") or {}).get("place") == "agents" for a in note.get("actions", [])),
      f"重试也没登录上，Janus 暂停任务：暂停说明认出没登录、说去「设置 › Agent」，先给「继续」再给去那里的按钮（{note}）")
    t1 = next(x for x in view["subtasks"] if x["id"] == "T1")
    p = t1["attempts"][-1].get("problem") or {}
    c(p.get("title", "").startswith("problems m1 没有登录") and "设置 › Agent" in p.get("fix", "")
      and p.get("actions", [{}])[0].get("to", {}).get("place") == "agents" and "Authentication required" in p.get("detail", ""),
      f"Agent 没登录：说去「设置 › Agent」重新登录，按钮打开那里，原话在详细信息里（{p}）")
    ctx.ui(c, run.id, lambda r, s: any(x["id"] == "T1" and (x.get("problem") or {}).get("title") == p["title"] for x in r["subtasks"]),
           "子任务的失败显示服务端的说法和该做什么", pages=("subtask:T1",))
    c(p.get("logs") == {"kind": "run", "id": run.id}, f"子任务的问题带着这个任务的日志去反馈（{p.get('logs')}）")
    logs = ctx.api("POST", "/api/feedback/logs", {"of": p["logs"]})["text"]
    run_logs = os.path.join(ctx.home, "logs", "goals", run.id)
    written = [f for f in os.listdir(run_logs) if os.path.getsize(os.path.join(run_logs, f))] if os.path.isdir(run_logs) else []
    c(logs.startswith("<details>") and "`logs/janus.log`" in logs and (not written or f"`logs/goals/{run.id}/" in logs),
      f"反馈的日志：这个任务写下的（{written}）和 Janus 自己的，各取最后几行（{logs[:160]}）")

    if not ctx.app:
        return
    app = ctx.app
    # A refusal in the app: a card that stays until closed, with what to do.
    # The card is picked by what was being done: under a full run's load another card (a read that
    # timed out) can come in after it, and the newest would be that one.
    context = "改时区失败"
    card = lambda s: next((p for p in reversed(s["problems"]) if p["context"] == context), None)
    st = app.until(card, "应用里出错的卡片", "open settings:general", "time-zone Mars/Olympus")
    shown = card(st)
    c(shown["context"] == "改时区失败" and shown["title"], f"应用：出错的卡片写着在做什么、出了什么问题（{shown}）")
    app.do("shot problem-card")
    c(drawn(app.picture("problem-card")), "应用：出错的卡片画出来了（problem-card.png）")
    st = app.do("open settings:general")
    c(card(st) == shown, "应用：卡片不会自己消失，等人关掉")
    st = app.do(f"problem-report {context}")
    link = urlsplit(st["feedback"]["link"] or "")
    q = {k: v[0] for k, v in parse_qs(link.query).items()}
    issue = q.get("body", "") + "\n" + (st["feedback"]["clipboard"] or "")
    c(link.netloc == "github.com" and link.path.endswith("/issues/new") and q.get("title", "").startswith("改时区失败：")
      and shown["title"] in issue and "\n---\nJanus " in issue and "`logs/janus.log`" in issue and st["toast"],
      f"应用：「反馈这个问题」直接打开 GitHub 新建 issue 页，填好问题、版本和 Janus 的日志（{q.get('title')}，{st['toast']}）")
    # Its × is a button as wide as it looks, not the glyph alone: a press beside the glyph closes the
    # card on top, whichever that is under a full run's load.
    st = app.until(lambda s: card(s) is None, "点 × 的边上关掉卡片", "click-at -49,110")
    c(card(st) is None, f"应用：点在 × 的边上也关得掉（还在的卡片：{[p['context'] or p['title'] for p in st['problems']]}）")

    # What fails in a sheet is said in that sheet: a card behind it could be neither read nor closed.
    # The project's folder is moved away, so saving its shared context is refused.
    folder = ctx.path("problems-sheet")
    own = ctx.api("POST", "/api/setup/projects", {"name": "表单里出错", "path": folder, "who": {"preset": t.preset["id"]}})
    app.until(lambda s: any(p["id"] == own["id"] for p in s["projects"]), "应用读到新项目")
    os.rename(folder, folder + "-away")
    here = lambda s: s["sheet"] == f"shared-context:{own['id']}"
    app.do("close-sheet", f"shared-context {own['id']} 用 Python 3。")
    st = app.until(lambda s: s["sheetProblems"], "表单里的失败", "click 保存")
    c(here(st) and "目录不存在" in st["sheetProblems"][-1]["title"], f"应用：在表单里保存失败，表单留着，原因写在表单里（{st['sheetProblems']}）")
    app.do("shot problem-in-sheet")
    c(drawn(app.picture("problem-in-sheet")), "应用：表单里的原因画出来了（problem-in-sheet.png）")
    st = app.until(lambda s: not s["sheetProblems"], "关掉表单里的原因", "click 关闭")
    c(here(st), "应用：原因在表单里关掉，表单还开着")
    # Saved with blank lines at its end, which the server drops: the sheet closes all the same.
    os.rename(folder + "-away", folder)
    app.do("close-sheet", f"shared-context {own['id']} 用 Python 3。\\n\\n")
    st = app.until(lambda s: s["sheet"] is None, "存好后表单关上", "click 保存")
    kept = next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == own["id"])["sharedContext"]
    c(kept == "用 Python 3。", f"应用：末尾多写了空行，存好后表单照样关上（{kept!r}）")
