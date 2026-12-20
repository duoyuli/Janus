"""What a session shows, and how parallel collaborators share one working directory."""

import os

from app import drawn
from lib import subtask
from scenarios import scenario


# Waits up to 20 seconds after T4's last event for the header to say the turn has gone quiet.
@scenario("sessions", budget=45)
def sessions(ctx, c):
    """会话视图与协作：思考、计划、命令、工具 diff、模式和用量；@ 文件引用；同时改同一文件的冲突；拆分提议、痕迹对账、工作目录之外的写入"""
    # T3 also writes a scratch file outside the working directory, as an agent may in the temp directory.
    scratch = os.path.join(ctx.path("sessions", "scratch"), "recheck.py")
    t = ctx.team("sessions", members=("m1", "m2", "m3", "m4", "m5"), files={"README.md": "e2e\n", "pay.js": "a\n"}, script={
        "T1": ["rich"], "T2": ["edit:shared.txt"], "T3": [f"edit:shared.txt,{scratch}"], "T4": ["slow"], "T5": ["write:b.txt"]})
    m = t.member
    run = t.run("看得见的会话")
    lead = run.lead()
    run.orchestrate(subtask("T1", m("m1"), owns=["pay.js"]), subtask("T2", m("m2")), subtask("T3", m("m3")),
                    subtask("T4", m("m4"), owns=["docs"]), subtask("T5", m("m5"), owns=["a.txt"]))

    # A rich session: everything the agent shows becomes events.
    run.wait_event("subtask.succeeded", subtask="T1")
    kinds = {e["type"] for e in run.events() if e.get("subtask") == "T1"}
    for kind, what in (("member.thought", "思考"), ("member.plan", "计划"), ("session.commands", "斜杠命令"), ("session.usage", "用量"), ("session.controls", "控制项")):
        c(kind in kinds, f"会话中能看到 Agent 的{what}（{kind}）")
    tool = [e for e in run.events() if e["type"] == "tool.call" and e.get("subtask") == "T1" and e["data"].get("diffs")]
    c(tool, "进行中的工具调用完成后带着 diff")
    # The fake reports the mode it runs in twice, as Claude Code does at the start of a turn, then
    # switches: only the switch is recorded, and it is the one mode line T1's conversation shows.
    switched = [e for e in run.has("session.control", subtask="T1", data__id="mode") if "by" not in e["data"]]
    c(len(switched) == 1, f"Agent 自己切换模式记录下来，报来的当前模式不记录：{[e['data']['value'] for e in switched]}")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?session=subtask:T1&detail=1")
    items = [r["seq"] for r in view["sessions"]["subtask:T1"]["rows"] if r["kind"] == "item"]
    notes = [view["lines"][str(s)]["text"] for s in items if "模式切换为" in view["lines"].get(str(s), {}).get("text", "")]
    c(switched and notes == [f"↺ 模式切换为 {switched[0]['data']['value'].title()}"], f"T1 的会话只有真切换的那一行模式：{notes}")

    # Two subtasks that may run together edit the same file.
    run.wait_event("subtask.conflict", timeout=60)
    c(True, "两个同时执行的任务改了同一个文件，报告给负责人")

    # A collaborator at work: the board, a question with a split proposal.
    t4 = t.fake.board(run.id, "T4")
    text, err = t4.call("board", {})
    c(not err and "T5" in text, "janus.board 列出其他任务")
    text, err = t4.call("ask", {"text": "按这样拆可以吗", "split": {"reason": "太大", "completed": "读完了代码", "subtasks": [
        {"title": "写文档", "owns": ["docs"], "accept": ["文档写完"]}, {"title": "写示例", "owns": ["NOTES.md"], "accept": ["示例能跑"]}]}})
    c(not err and run.has("subtask.split_requested", subtask="T4"), "协作者提问时附上拆分提议，负责人立即收到")
    board = run.read_board(lambda b: "[请求拆分] T4" in b and "[冲突]" in b and "[完成] T5" in b)
    c("痕迹核对" in board.split("[完成] T5", 1)[1][:2000], "T5 改了负责范围以外的文件，完成消息带着痕迹核对")
    gaps = run.has("subtask.succeeded", subtask="T5")[-1]["data"].get("traceGaps")
    c(gaps, f"subtask.succeeded 记下 traceGaps：{gaps}")
    # Where T1 worked: the setting's line is labelled in the reader's language and has the path alone.
    for lang, label in (("zh", "工作目录"), ("en", "Working Directory")):
        env = ctx.api("GET", f"{ctx.at(run.id)}/view?session=subtask:T1&lang={lang}")["page"]["subtasks"]["T1"]["env"]
        c(env[-1] == {"label": label, "value": run.workdir()}, f"子任务页的设置按 {lang} 写工作目录一行，值只是路径：{env[-1]}")
    # The scratch file is not part of the work: T3's diff still comes out, with shared.txt alone, and
    # the file outside is reported on a line of its own, which T3's page shows.
    run.wait_event("subtask.succeeded", subtask="T3")
    outside = f"改了工作目录之外的文件：{scratch}（不会随交付合并）"
    t3 = run.has("subtask.succeeded", subtask="T3")[-1]["data"]
    c(t3.get("traceNotes") == [outside] and not t3.get("traceGaps"),
      f"T3 在工作目录之外写的文件记成一条提醒（traceNotes），不算对不上：{t3.get('traceNotes')}，{t3.get('traceGaps')}")
    diff = next((e for e in run.events() if e["type"] == "output.created" and e.get("subtask") == "T3"
                 and e["data"]["name"].endswith(".diff")), None)
    body = open(diff["data"]["path"]).read() if diff else ""
    c("shared.txt" in body and "recheck.py" not in body, f"T3 的 diff 照常生成，只含工作目录里的文件：{diff and diff['data']['name']}")
    ctx.ui(c, run.id, lambda r, s: next(x for x in r["subtasks"] if x["id"] == "T3")["traceNotes"] == [outside],
           "T3 的子任务页列出它在工作目录之外写的文件", pages=("subtask:T3",))
    if ctx.app:
        # The line is in the acceptance card below the session.
        shot = f"{run.id}-subtask-T3-checks"
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page subtask:T3", "scroll-end", f"shot {shot}")
        c(drawn(ctx.app.picture(shot)), f"应用：T3 页的验收标准一栏画出来了（{shot}.png）")
    # T4's turn is still running: the server says since when nothing new has come and from when to
    # say so; the conversation's header says it once that time is reached.
    quiet = ctx.api("GET", f"{ctx.at(run.id)}/view?session=subtask:T4&lang=zh")["sessions"]["subtask:T4"].get("quiet") or {}
    c(quiet.get("from", 0) - quiet.get("since", 0) == 20000 and quiet.get("text") == "没有新输出",
      f"T4 这一轮还在跑：服务端写好从什么时候算没有新输出、多久之后说（{quiet}）")
    ctx.ui(c, run.id, lambda r, s: (r["conversations"].get("subtask:T4", {}).get("quiet") or "").startswith("没有新输出 · "),
           "T4 的会话标题旁照服务端写着多久没有新输出", on=("page subtask:T4",))
    lead.call("cancel", {"subtasks": ["T4"], "reason": "按拆分重新安排"})
    run.wait_event("subtask.skipped_by_decision", subtask="T4")

    run.finish("会话都看过了")

    # `@path` references a working-directory file; the run's file search finds it.
    files = [r["label"] for r in ctx.api("GET", f"{ctx.at(run.id)}/suggest?key=member:lead&draft=%40READ")["rows"]]
    c(files and files[0] == "@README.md", f"输入框的 @ 菜单能搜到工作目录里的文件：{files}")
    run.act("message", member="lead", text="看看 @README.md 和 @missing.md")
    t.fake.wait_call("links README.md")
    c("missing.md" not in t.fake.calls().split("links README.md", 1)[1].split("\n", 1)[0], "@ 引用只带工作目录里存在的文件")
    ctx.ui(c, run.id, lambda r, s: next(x for x in r["subtasks"] if x["id"] == "T1")["status"] == "succeeded", "T1 的会话已完成",
           pages=("subtask:T2", "subtask:T1", "density summary", "density detail", "draft subtask:T1 /", "member:lead"))
    if ctx.app:
        conversation_in_turns(ctx, c, run)


def conversation_in_turns(ctx, c, run):
    """The app lays T1's session out in turns, from the same events the server holds
    (docs/architecture/20261213-macos_session_card.md#session_turns)."""
    evs = [e for e in run.events() if e.get("subtask") == "T1"]
    commands = [x["name"] for x in next(e for e in reversed(evs) if e["type"] == "session.commands")["data"]["commands"]]
    hint = next(x["hint"] for x in next(e for e in reversed(evs) if e["type"] == "session.commands")["data"]["commands"] if x["name"] == "review")
    edited = {d["path"] for e in evs if e["type"] == "tool.call" for d in e["data"].get("diffs") or []}

    def conv(st):
        # Right after the run opens, before its view is read, it has no conversations yet.
        return ((st.get("run") or {}).get("conversations") or {}).get("subtask:T1") or {"rows": [], "suggestions": []}

    # The server lays the rows out at the level chosen and offers the commands for the draft: both
    # come back a moment after the commands.
    def summary(s):
        head = next((r for r in conv(s)["rows"] if r["kind"] == "head"), None)
        return conv(s)["suggestions"] and head and head["open"] is False

    # T1's session as the person reads it: opened in the middle of the workbench (the view is
    # read for the session on screen only).
    st = ctx.app.until(summary, "摘要档的会话和 / 的建议", f"open {ctx.owner(run.id)}:{run.id}", "page workbench", "session-tab T1", "density summary", "draft subtask:T1 /")
    rows = conv(st)["rows"]
    kinds = [r["kind"] for r in rows]
    c(kinds[0] == "section" and not rows[0]["injected"], f"摘要档：尝试的开头不列 Janus 注入的系统层：{rows[0]}")
    head = next((r for r in rows if r["kind"] == "head"), None)
    c(head and head["member"] and f"改 {len(edited)} 个文件" in head["stats"] and not head["running"], f"Agent 的一行写出这一轮做了什么：{head}")
    # Every turn folds to its line, with or without a reply: no call, no thought, no remark along the way.
    replied = "reply" in kinds
    c(all(r["open"] is not True for r in rows if r["kind"] == "head") and "activity" not in kinds and "text" not in kinds
      and not conv(st)["calls"],
      f"摘要档：每一轮都收起，没有工具调用、思考和过程中的话（{kinds}，调用和思考 {len(conv(st)['calls'])} 行）")
    c(replied or "没有回复" in head["summary"], f"没有回复的一轮在它那一行写明：{head['summary']}")
    c("item" in kinds and any(r.get("type") == "result.submitted" for r in rows), "提交的结果始终在对话里")
    files = next(r for r in rows if r["kind"] == "edits")["files"]
    c({f["path"] for f in files} == edited and files[0]["added"] == 1, f"「改了 N 个文件」和服务端的 diff 一致：{files}")
    labels = [x["label"] for x in conv(st)["suggestions"]]
    c(labels == ["/" + n for n in commands] + ["/janus:mcp", "/janus:skills"], f"输入 / 列出 Agent 的斜杠命令，Janus 自己的另成一组：{labels}")
    froms = {x["from"] for x in conv(st)["suggestions"]}
    c(froms <= {"Agent", "Skill", "Janus"} and {"Agent", "Janus"} <= froms, f"每条命令后面写出来源：{froms}")
    # The view brings the calls of a folded turn's groups only once they are opened: the turn's
    # groups show their lines, a group opened shows every call the server has in it.
    served = ctx.api("GET", f"{ctx.at(run.id)}/view?session=subtask:T1&events=1")
    st = ctx.app.until(lambda s: any(r["kind"] == "activity" for r in conv(s)["rows"]), "点开收起的一轮", f"fold row:{head['id']} open")
    group = next(r for r in conv(st)["rows"] if r["kind"] == "activity")
    want = len(next(r for r in served["sessions"]["subtask:T1"]["rows"] if r.get("id") == group["id"])["events"])
    st = ctx.app.until(lambda s: next(r for r in conv(s)["rows"] if r.get("id") == group["id"])["calls"] == want,
                       "点开一组调用，调用随视图补齐", f"fold row:{group['id']} open")
    brought = {e["seq"] for e in served["events"]}
    seqs = next(r for r in served["sessions"]["subtask:T1"]["rows"] if r.get("id") == group["id"])["events"]
    c(group["calls"] in (0, want) and (want == 1 or not any(q in brought for q in seqs)),
      f"应用：收起的一组调用先不带事件，点开后补齐 {want} 次调用（点开前 {group['calls']} 次）")
    ctx.app.do(f"fold row:{group['id']} closed", f"fold row:{head['id']} closed")

    st = ctx.app.until(lambda s: conv(s)["ghost"] and any(r["kind"] == "head" and r["open"] for r in conv(s)["rows"]),
                       "详细档的会话和选中命令的参数", "density detail", "draft subtask:T1 /review ")
    kinds = [r["kind"] for r in conv(st)["rows"]]
    c("activity" in kinds and next(r for r in conv(st)["rows"] if r["kind"] == "head")["open"] is True, f"详细档：每一轮都展开：{kinds}")
    c("collaboration" in conv(st)["rows"][0]["injected"], f"详细档：每次尝试开头列出 Janus 注入的系统层：{conv(st)['rows'][0]}")
    c(conv(st)["ghost"] == hint, f"选中命令后灰字显示它的参数：{conv(st)['ghost']}")
    c(conv(st)["preview"] == {"text": "", "tools": 0}, "会话结束后没有残留的实时预览")
    modes = [n["text"] for n in conv(st)["notes"] if "模式切换为" in n["text"]]
    c(len(modes) == 1, f"应用：会话里只有 Agent 真切换模式的那一行，没有报来的当前模式：{modes}")
    # Each call as its line reads (docs/architecture/20261213-macos_session_card.md#session_turns): a
    # failed command with its exit code and the description the agent gave it, an MCP call through
    # Janus's router by the tool it reached, the file an edit named, a thought by how long it took.
    calls = conv(st)["calls"]
    cmd = next((x for x in calls if x.get("what") == "npm test"), None)
    c(cmd and cmd["badge"] == "失败 · 退出码 2" and cmd["about"] == "跑一遍测试" and cmd["icon"] == "terminal",
      f"失败的命令带退出码和 Agent 写的用途：{cmd}")
    mcp = next((x for x in calls if x.get("what") == "github · get_issue"), None)
    c(mcp and mcp["verb"] == "用" and mcp["icon"] == "puzzlepiece.extension", f"经 MCP 路由的调用写成「用 服务器 · 工具」：{mcp}")
    edit = next((x for x in calls if x.get("what") == "pay.js"), None)
    c(edit and edit["files"] == ["pay.js"], f"调用涉及的文件按工作目录写相对路径：{edit}")
    thought = next((x["thought"] for x in calls if "thought" in x), "")
    c(thought.startswith("想了"), f"思考收成一行，写想了多久：{thought}")
    # A draft starting with `/` that names no command cannot go; the server says why.
    st = ctx.app.until(lambda s: conv(s).get("blocked"), "不是命令的 / 开头草稿", "draft subtask:T1 /nosuch 看看")
    c(conv(st)["blocked"] == "没有这个命令，想发普通消息就在 / 前加空格", f"输入框下说明没有这个命令：{conv(st)['blocked']}")
    path = ctx.api("GET", f"{ctx.at(run.id)}/suggest?key=subtask:T1&draft=%2FUsers%2Fme%2Fa.txt%20%E7%9C%8B")
    c(path["blocked"] is None, f"以 /Users/ 开头的路径不当成命令：{path}")
    # The context meter gives the share and the window it is of (issue #11): as the server words it,
    # from the agent's last snapshot (52,000 of 200,000).
    usage = ctx.api("GET", f"{ctx.at(run.id)}/view?session=subtask:T1")["sessions"]["subtask:T1"]["usage"]
    c(usage["meter"] == "26% · 52K / 200K" and conv(st)["meter"] == usage["meter"],
      f"输入框下的上下文用量写出比例、已用和上限，和服务端一致：{conv(st)['meter']}")
    c(usage["tone"] == "gray" and conv(st)["meterTone"] == usage["tone"],
      f"上下文离满还远，圆环的颜色是服务端给的 {usage['tone']}（应用 {conv(st)['meterTone']}）")
    ctx.app.do("draft subtask:T1 ")
