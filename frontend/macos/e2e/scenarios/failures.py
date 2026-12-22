"""Things going wrong: failed attempts, unmet criteria, and the lead's choices."""

from lib import subtask, wait
from scenarios import listed, scenario


@scenario("failures")
def failures(ctx, c):
    """失败与处理：尝试失败后回到原会话重试、交了结果之后这一轮出错时结果照样交上、重试后下游恢复、没通过验收由负责人接受、取消连带下游、负责人要求在原会话返工、返工时提醒基于旧结果的下游、不合法的证据方法"""
    t = ctx.team("failures", members=("m1", "m2", "m3", "m4", "m5", "m6", "m8", "m9"), script={
        "T1": ["fail", "work-fail", "ok"], "T2": ["ok"], "T3": ["unmet", "unmet"], "T4": ["fail", "work-fail"],
        "T5": ["ok"], "T6": ["handoff", "ok"], "D6": ["slow", "ok"], "T7": ["badmethod", "badmethod"],
        "T8": ["submit-fail", "ok"]})
    m = t.member
    run = t.run("会出问题的目标")
    lead = run.lead()
    run.orchestrate(
        subtask("T1", m("m1")), subtask("T2", m("m2"), deps=["T1"]),
        subtask("T3", m("m3")),
        subtask("T4", m("m4")), subtask("T5", m("m5"), deps=["T4"]),
        subtask("T6", m("m6"), owns=["api.rs"]), subtask("D6", m("m8"), deps=["T6"]),
        subtask("T7", m("m3"), deps=["T3"]), subtask("T8", m("m9")))
    # T2 is blocked right after T1's last failure, in the next board entry: wait for it too.
    board = run.read_board(lambda b: all(x in b for x in ("[失败] T1", "[无法开始] T2", "[失败] T4", "[没通过验收] T3")), timeout=120)
    c("[尝试失败] T1" in board, "第一次失败后自动重试（[尝试失败]）")
    t1 = [e["data"] for e in run.has("attempt.started", subtask="T1")]
    c(len(t1) >= 2 and t1[1]["session"] == t1[0]["session"] and t1[1]["resumed"] and "上一次尝试因为" in t1[1]["prompt"],
      "自动重试回到断掉的会话，告诉它上次为什么中断，不重发任务")
    c("[无法开始] T2" in board, "依赖失败的下游标为无法开始")
    failed = run.has("subtask.failed", subtask="T3")
    c(failed and failed[-1]["data"]["reason"] == "verification", "没达到验收标准：提交时提醒可以修好再交一次，没有再交就交给负责人")
    t3_submits = [e["data"] for e in run.has("tool.completed", subtask="T3") if e["data"].get("tool") == "janus.submit"]
    c(len(t3_submits) == 1 and "再交一次" in t3_submits[0]["output"], "janus.submit 收下没达到的结果，同时提醒可以再交一次")
    unmet = run.has("attempt.failed", subtask="T3")[-1]["data"]
    c(unmet["failures"] and "T3 的结果写清楚" in unmet["failures"][0], f"没达到的标准记在这次尝试的失败里（{unmet['failures']}）")
    run.wait_event("subtask.succeeded", subtask="T8", timeout=60)
    t8_notes = [e["data"] for e in run.has("session.notice", subtask="T8")]
    c(not run.has("attempt.failed", subtask="T8") and len(run.has("attempt.started", subtask="T8")) == 1
      and t8_notes and t8_notes[0]["severity"] == "warning" and "429" in t8_notes[0]["description"],
      f"T8 交了结果之后这一轮报 429：结果照样交上、照常完成，不算失败也不重试，会话里记一条提醒（{t8_notes}）")

    # The lead's choices.
    text, err = lead.call("retry", {"subtask": "T1", "session": "new"})
    c(not err, "负责人重试 T1")
    run.wait_event("subtask.succeeded", subtask="T2", timeout=60)
    c(True, "T1 重试成功后，被它阻塞的 T2 自动继续并完成")
    text, err = lead.call("amend", {"subtask": "T3", "text": "人工核对过，不影响目标", "accept": True})
    c(not err and run.has("subtask.succeeded", subtask="T3", actor="lead"), "负责人用 amend 接受没通过验收的 T3，未达到的部分记为风险")
    text, err = lead.call("cancel", {"subtasks": ["T4"], "reason": "这部分不做了，写进交付风险"})
    skipped = {e["subtask"] for e in run.has("subtask.skipped_by_decision")}
    c(not err and {"T4", "T5"} <= skipped, f"取消 T4，依赖它的 T5 一并取消（{sorted(skipped)}）")
    # The lead sends T6 back into its own session while D6 works on its first result.
    run.wait_event("attempt.started", subtask="D6")
    text, err = lead.call("retry", {"subtask": "T6"})
    c(err and "session" in text, f"返工时负责人必须选择会话（{text[:40]}）")
    text, err = lead.call("retry", {"subtask": "T6", "session": "continue", "note": "空输入按 ParseError 处理"})
    c(not err, f"负责人让 T6 在原会话返工（{text[:60]}）")
    c("D6 正在基于 T6 的旧结果执行" in text, "返工时告诉负责人：D6 正在基于 T6 的旧结果执行")
    run.wait_event("subtask.succeeded", subtask="D6", timeout=60)
    c(any("上游子任务 T6 正在返工" in e["data"].get("text", "") for e in run.has("user.message", subtask="D6")),
      "正在执行的下游 D6 在会话中收到「上游在返工」的通知")
    wait(lambda: len(run.has("subtask.succeeded", subtask="T6")) >= 2, "T6 返工完成", 60)
    t6 = [e["data"] for e in run.has("attempt.started", subtask="T6")]
    c(len(t6) == 2 and t6[1]["session"] == t6[0]["session"] and t6[1].get("continuation", {}).get("loaded"),
      "T6 的返工回到它原来的会话，没有新建子任务")
    c("空输入按 ParseError 处理" in t6[-1]["prompt"], "负责人的说明交给了执行者")
    run.wait_event("subtask.failed", subtask="T7", timeout=60)
    t7_refused = [e["data"] for e in run.has("tool.completed", subtask="T7")
                  if e["data"].get("tool") == "janus.submit" and e["data"].get("status") == "failed"]
    c(t7_refused and "vibes" in t7_refused[0]["output"], "不合法的证据方法（vibes）在 janus.submit 时当场退回，写明哪里不对")
    delivered = run.finish("能做的都做了，T4 这部分没有做，见风险")
    risks = delivered["data"]["risks"]
    c([r["subtask"] for r in risks] == ["T4", "T5", "T7"],
      f"交付的风险列出没有交付结果的 T4、T5、T7（{[r['text'] for r in risks]}）")
    ctx.ui(c, run.id, lambda r, s: {x["id"]: x["status"] for x in r["subtasks"]} == {
        "T1": "succeeded", "T2": "succeeded", "T3": "succeeded", "T4": "skipped_by_decision", "T5": "skipped_by_decision",
        "T6": "succeeded", "D6": "succeeded", "T7": "failed", "T8": "succeeded", "C1": "succeeded"},
        "每个任务的状态与服务一致", pages=("talk", "fold all open", "subtask:T3", "subtask:T6"))
    ctx.ui(c, run.id, lambda r, s: any("已收下的结果照常交上" in n["text"] and n["tone"] == "amber"
                                       for n in r["conversations"].get("subtask:T8", {}).get("notes", [])),
           "T8 的会话里有一行橙色提醒：这一轮出错，已收下的结果照常交上", pages=("subtask:T8",), on=("page subtask:T8",))
    # Which attempt a retried subtask is on is the server's line; a subtask tried once has none.
    served = {x["id"]: x.get("attemptLabel") for x in ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["subtasks"]}
    c(served["T1"] == f"第 {len(run.has('attempt.started', subtask='T1'))} 次尝试" and served["T5"] is None,
      f"服务端写好重试过的子任务在第几次尝试（T1：{served['T1']}），没试过的不写")
    ctx.ui(c, run.id, lambda r, s: {x["id"]: x["attemptLabel"] for x in r["subtasks"]} == served,
           f"应用：每个子任务第几次尝试照服务端写（T1：{served['T1']}）", pages=("subtask:T1",))


@scenario("stuck_retry")
def stuck_retry(ctx, c):
    """重开一次仍没有进展就暂停：协作者自动重试时什么也没做成又断了，Janus 暂停任务、子任务不判失败，收件箱和任务页写出原因，在应用里点「继续」后回到原会话做完"""
    t = ctx.team("stuck-retry", members=("m1",), script={"T1": ["fail", "fail", "ok"]})
    run = t.run("重试也做不成的目标")
    run.lead()
    run.orchestrate(subtask("T1", t.member("m1")))
    paused = run.wait_event("run.paused", timeout=60)
    failed = [e["data"] for e in run.has("attempt.failed", subtask="T1")]
    c(paused["actor"] == "janus" and paused.get("to") == "user" and paused["data"]["reason"] == "no_progress"
      and paused["data"]["subtask"] == "T1",
      f"重试也没有进展：Janus 暂停任务并告诉用户（{paused['actor']}，{paused['data']}）")
    c([f["next"] for f in failed] == ["retry", "paused"] and not run.has("subtask.failed", subtask="T1") and run.status() == "running",
      f"第二次断掉不算失败：attempt.failed 记为 paused，没有 subtask.failed，任务仍在执行中（{[f['next'] for f in failed]}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    note = view.get("pauseNote") or {}
    c("重试时还是断了" in note.get("title", "") and "scripted failure" in note.get("detail", "")
      and [a["label"] for a in note.get("actions", [])][:1] == ["继续"],
      f"任务视图的暂停原因写出谁断了、原始错误，第一个按钮是「继续」（{note.get('title')}）")
    served = [e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == run.id and e["kind"] == "run_paused"]
    c(len(served) == 1 and served[0]["title"] == note.get("title"), f"收件箱有一条「Janus 暂停了任务」，标题和暂停原因一致（{[e['title'] for e in served]}）")
    row = next(r for r in ctx.api("GET", f"/api/records?project={t.project['id']}&lang=zh")["records"] if r["id"] == run.id)
    c(row["label"]["text"] == "已暂停" and row["atWork"] is False,
      f"任务列表把暂停的任务写成「已暂停」，不算在干活（{row['label']}，{row['atWork']}）")
    if ctx.app:
        st = ctx.app.until(lambda s: listed(s, t.project["id"])[run.id]["label"] == "已暂停" and run.id not in s["working"],
                           "应用的侧栏写「已暂停」，收件箱「干活中」一组里没有它", timeout=30)
        c(True, "应用：侧栏写「已暂停」，收件箱「干活中」一组里没有它")
        st = ctx.app.until(lambda s: any(e["run"] == run.id and e["kind"] == "run_paused" for e in s["pending"]),
                           "应用的收件箱列出 Janus 的暂停", "open inbox", timeout=30)
        shown = next(e for e in st["pending"] if e["run"] == run.id and e["kind"] == "run_paused")
        c(shown["title"] == served[0]["title"] and shown["sub"] == served[0]["sub"],
          f"应用：收件箱条目的标题和说明与服务端一致（{shown['title']}）")
        ctx.ui(c, run.id, lambda r, s: r["pauseNote"] and r["pauseNote"]["title"] == note["title"] and r["pauseNote"]["fix"] == note["fix"]
               and r["pauseNote"]["actions"] == [a["label"] for a in note["actions"]],
               "任务页上方写着 Janus 暂停的原因和「继续」，与服务端一致", pages=("talk",))
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page talk", "click 继续")
    else:
        run.act("resume")
    resumed = run.wait_event("run.resumed", timeout=30)
    c(resumed["actor"] == "user", "用户点「继续」后任务继续")
    run.wait_event("subtask.succeeded", subtask="T1", timeout=60)
    started = [e["data"] for e in run.has("attempt.started", subtask="T1")]
    c(len(started) == 3 and started[2]["session"] == started[1]["session"] and started[2]["resumed"],
      "继续后 T1 回到原来的会话做完，不新建会话")
    wait(lambda: not [e for e in ctx.api("GET", "/api/inbox")["pending"] if e["run"] == run.id and e["kind"] == "run_paused"],
         "继续后收件箱不再有这条暂停", 30)
    c(True, "继续后收件箱里的暂停条目消失")
    run.finish("重试后做完了")
