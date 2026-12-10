"""Reviewing a delivery (docs/architecture/20261206-macos_run_page.md#review): the lead's conclusion and
the rest of its report, one round at a time, and no stopping once a result is out. The questions it
leaves with a delivery are in the decisions scenario."""

from urllib.parse import quote

from app import drawn
from lib import subtask, wait
from scenarios import scenario

REPORT = "## 结论\n笔记写好了。\n\n## 改了什么\nnotes.md 写了一份笔记"


@scenario("review")
def review(ctx, c):
    """交付的审阅：负责人的结论和报告、第二次交付只审这一轮、交付后不能停止；应用和服务端逐项一致"""
    t = ctx.team("review", members=("m1",), script={"T1": ["write:notes.md"]})
    run = t.run("写一份笔记")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    first = run.finish(REPORT)["data"]
    c(first["headline"] == "笔记写好了。" and first["decisions"] == [],
      f"交付按标题切出结论，没有留给你的提问（{first['headline']!r}，{first['decisions']}）")
    c("## 结论" not in first["summary"] and "notes.md 写了一份笔记" in first["summary"], "报告的其余部分整篇保留")
    c(first["merge"]["state"] == "merged" and first["changed"] == ["notes.md"],
      f"合并结果和这一轮改的文件（{first['merge']['state']}，{first['changed']}）")
    c([a["subtask"] for a in first["acceptance"]] == ["T1"] and first["risks"] == [],
      "交付的风险只放 Janus 查出来的，任务自己的风险留在它的记录里")
    st = ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("stage") == "awaiting"
                and r["review"]["headline"] == first["headline"] and r["review"]["decisions"] == first["decisions"]
                and r["review"]["changed"] == first["changed"] and r["review"]["merge"] == "merged" and r["review"]["subtasks"] == ["T1"]
                and all(x["source"] == "janus" for x in r["review"]["signals"]),
                "交付卡片的结论、改的文件和子任务与服务端一致，要看的事只有 Janus 查出来的", pages=("page workbench",))
    if st:
        view = ctx.api("GET", f"{ctx.at(run.id)}/view")

        def post(p):
            return {"seq": p["seq"], "kind": p["kind"], "by": p["by"], "subtask": p.get("subtask"), "title": p.get("title", ""),
                    "text": p.get("text", ""), "you": p["you"], "settled": p.get("settled", "")}
        served = [post(r["post"]) for r in view["sessions"]["member:lead"]["rows"] if r["kind"] == "post"]
        kinds = [p["kind"] for p in served]
        c(st["run"]["posts"] == served and kinds[:2] == ["dispatch", "start"] and "result" in kinds
          and kinds[-1] == "delivery" and served[-1]["you"],
          f"应用：团队动态（派工、开工、交结果、等你验收的交付）和服务端排的一致，按事件顺序插在负责人的对话里（{kinds}）")
        # The run page reads its record and the view, which brings the events its conversation is
        # drawn from; the whole log only for the audit page.
        record = ctx.api("GET", f"{ctx.at(run.id)}?events=0")
        log = ctx.api("GET", ctx.at(run.id))["events"]
        drawn_view = ctx.api("GET", f"{ctx.at(run.id)}/view?session=member:lead&events=1")
        c(record["events"] == [] and record["seq"] == log[-1]["seq"] and st["run"]["log"] is None
          and 0 < len(drawn_view["events"]) < len(log),
          f"打开 Run 不读整份日志：记录只带最新序号 {record['seq']}，视图带上会话用到的 {len(drawn_view['events'])} 条事件（共 {len(log)} 条），应用没读日志")
        audit = ctx.app.until(lambda s: s["run"]["log"] is not None, "审计页读到整份日志", f"open {ctx.owner(run.id)}:{run.id}", "page audit")["run"]
        c(audit["log"] >= len(log), f"应用：审计页读到整份日志（{audit['log']} 条，服务端 {len(log)} 条）")
        ctx.app.do("page workbench")
        # The summary shows a result in brief, its checks and handoffs a click away, as the server says.
        served_folds = {r["id"]: (r.get("summary"), r.get("open")) for r in view["sessions"]["member:lead"]["rows"] if r["kind"] == "post"}
        drawn_folds = {r["id"]: ((r["folded"] or {}).get("summary"), (r["folded"] or {}).get("open"))
                       for r in st["run"]["conversations"]["member:lead"]["rows"] if r["kind"] == "post"}
        result = next(r["id"] for r in view["sessions"]["member:lead"]["rows"] if r["kind"] == "post" and r["post"]["kind"] == "result")
        c(drawn_folds == served_folds and served_folds[result][1] is False,
          f"应用：摘要档里交结果的卡片先收起逐条验证，和服务端一致（{served_folds[result]}）")
        topics = {k: [post(p) for p in v] for k, v in view["feed"]["topics"].items()}
        c(st["run"]["topics"] == topics and [p["kind"] for p in topics["T1"]] == ["start", "result"],
          f"应用：T1 的话题和服务端一致：开工、交结果（{[p['kind'] for p in st['run']['topics'].get('T1', [])]}）")
        c(st["run"]["mentions"] == len(view["feed"]["mentions"]) == 1, "应用：「@你」只有等你验收的这一件")
        side = ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page workbench", "inspector topic:T1", "mention", f"shot {run.id}-group")["run"]
        c(side["inspector"] == "subtasks" and side["jump"] == view["feed"]["mentions"][0] and drawn(ctx.app.picture(f"{run.id}-group")),
          f"应用：点「@你」跳到等你处理的消息，右栏回到子任务列表，和负责人的对话画出来了（{side['inspector']}，{run.id}-group.png）")
        # The session tabs: T1's tab shows its session with its topic beside it, the lead's tab the
        # conversation with the lead and the subtask list again.
        focus = ctx.app.do("session-tab T1", f"shot {run.id}-focus")["run"]
        c(focus["sessionTab"] == "T1" and focus["inspector"] == 'topic("T1")' and drawn(ctx.app.picture(f"{run.id}-focus")),
          f"应用：点 T1 的标签，中间是它的会话，话题在旁边（{focus['sessionTab']}，{focus['inspector']}，{run.id}-focus.png）")
        back = ctx.app.do("session-tab")["run"]
        c(back["sessionTab"] is None and back["inspector"] == "subtasks", f"应用：点负责人的标签，回到和负责人的对话，右栏回到子任务列表（{back['inspector']}）")
        # 「@你」 from a collaborator's tab: back to the conversation with the lead, at what waits.
        ctx.app.do("session-tab T1")
        mention = ctx.app.do("mention", f"shot {run.id}-mention")["run"]
        c(mention["sessionTab"] is None and mention["inspector"] == "subtasks" and mention["jump"] in view["feed"]["mentions"]
          and drawn(ctx.app.picture(f"{run.id}-mention")),
          f"应用：在 T1 的会话里点「@你」，回到和负责人的对话、跳到等你处理的那条（{mention['sessionTab']}，{mention['jump']}，{run.id}-mention.png）")
        members = [{"id": m["id"], "phase": m["phase"], "line": m["line"], "stats": m.get("stats")} for m in view["members"]]
        c(st["run"]["capsule"] == view["capsule"]["text"] and st["run"]["members"] == members and len(members) == 2,
          f"应用：任务标题的状态和成员栏每个成员的一行与服务端一致（{st['run']['capsule']}，{st['run']['members']}）")
        c(st["run"]["audit"] == view["audit"] and len(view["audit"]) == 5 and all(r["ok"] for r in view["audit"]),
          f"应用：审计页的五条系统规则与服务端一致，都满足（{[r['note'] for r in st['run']['audit']]}）")
        rows = [{"subtask": t["subtask"], "metrics": t["metrics"], "markers": t["markers"], "open": t["needsAttention"],
                 "strength": t["strength"]["text"]} for t in view["delivery"]["subtasks"]]
        rv = st["run"]["review"]
        c(rv["facts"] == view["delivery"]["facts"] and rv["rows"] == rows and rows[0]["metrics"],
          f"应用：交付的一行数字和每个子任务的一行（通过数、方法计数、标记、是否展开、证据强度）与服务端一致（{rv['facts']}，{rv['rows']}）")
        # Each check line is written once in the view, its method once too, and named by place where
        # it shows: the app holds the same lines in the result card, the audit page and the subtask's
        # trace (by event), on the subtask page (its rows and verifications) and in each delivery row.
        view = ctx.api("GET", f"{ctx.at(run.id)}/view")
        table, methods = view["checkLines"], view["checkMethods"]

        def line(i):
            x = table[i]
            m = methods[x["method"]]
            return {"mark": x["mark"], "method": m["text"], "help": m["help"], "criterion": x["criterion"],
                    "evidence": x["evidence"], "voice": x["voice"]}
        want = {"byEvent": {seq: [line(i) for i in ids] for seq, ids in view["checks"].items()},
                "evidence": {t: {"rows": [line(r["line"]) for r in e["rows"]],
                                 "verifications": [[line(i) for i in v["lines"]] for v in e["verifications"]]}
                             for t, e in view["evidence"].items()},
                "delivery": {r["subtask"]: [line(i) for i in r["lines"]] for r in view["delivery"]["subtasks"]}}
        shown = sum(len(x) for x in want["byEvent"].values()) + sum(len(e["rows"]) for e in want["evidence"].values()) \
            + sum(len(x) for x in want["delivery"].values())
        lines = ctx.app.until(lambda s: s["run"]["loaded"] and s["run"]["checkLines"] == want, "应用的验收行和服务端一致",
                              f"open {ctx.owner(run.id)}:{run.id}", "page workbench")["run"]["checkLines"]
        c(lines == want and len(want["byEvent"]) >= 2 and want["evidence"]["T1"]["rows"] and want["delivery"]["T1"]
          and len(table) < shown and len(methods) <= len(table),
          f"应用：交结果的卡片、审计页、子任务页和交付每一行的验收与服务端逐条一致；视图里每行只写一次（{len(table)} 行，显示在 {shown} 处，方法 {len(methods)} 种）")
        # Wide enough for the subtask page's acceptance card to sit beside its conversation.
        for page in ("subtask:T1", "audit"):
            name = f"{run.id}-checks-{page.replace(':', '-')}"
            ctx.app.do("size 1500x1000", f"open {ctx.owner(run.id)}:{run.id}", f"page {page}", f"shot {name}", "size 1000x800")
            c(drawn(ctx.app.picture(name)), f"应用：{page} 页画出来了（{name}.png）")

    code, text = run.act_error("cancel")
    c(code == 400 and "已经交付过" in text, f"交付后停止被拒绝：结果已经在分支上（{code}）")

    # The person asks for more: the lead writes a file, and the run is delivered again, this round alone.
    run.act("message", text="再补一份说明 [write extra.md]", member="lead")
    wait(lambda: len(run.has("run.delivered")) >= 2, "第二次交付")
    second = run.has("run.delivered")[1]["data"]
    c(second["changed"] == ["extra.md"] and second["leadEdits"] == ["extra.md"] and second["acceptance"] == [],
      f"第二次交付只含这一轮：负责人自己改的文件，没有上一轮的子任务（{second['changed']}，{second['acceptance']}）")
    ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("n") == 2 and r["review"]["stage"] == "awaiting"
           and r["review"]["requests"] == ["再补一份说明 [write extra.md]"] and r["review"]["changed"] == second["changed"]
           and r["review"]["subtasks"] == [] and [x["source"] for x in r["review"]["signals"]] == ["janus"],
           "第二次交付：引用你的追加要求，只列这一轮改的文件，负责人自己改的文件列在要看的事里", pages=("workbench",))
    if ctx.app:
        key = f"{run.id}/delivered-2"
        st = ctx.app.until(lambda s: any(e["key"] == key for e in s.get("pending", [])), "收件箱出现第二次交付", "reload", "open inbox")
        mine = [e["key"] for e in st["pending"] if e["run"] == run.id]
        c(mine == [key], f"应用：收件箱里这个 Run 只有第二次交付一条（{mine}）")

    # A new goal from the goal's panel: it reaches the lead as its own /goal command, and the page
    # shows it as the goal now.
    if ctx.app:
        goal = "只把笔记写成提纲"
        ctx.app.do(f"open {ctx.owner(run.id)}:{run.id}", "page workbench", f"goal {goal}")
        wait(lambda: any(e["data"].get("text") == f"/goal {goal}" for e in run.has("user.message")), "新目标发给负责人")
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("goalNow") == goal, "应用：目标换成新目标", "goal", f"shot {run.id}-goal")
        served = ctx.api("GET", f"{ctx.at(run.id)}/view")["run"]
        c(served["goalNow"] == goal and served["goal"] == "写一份笔记" and st["run"]["goalOpen"]
          and drawn(ctx.app.picture(f"{run.id}-goal")),
          f"应用：新目标以 /goal 发给负责人，目标面板显示它，最初的目标还在（{served['goalNow']}，{run.id}-goal.png）")


@scenario("big_diff")
def big_diff(ctx, c):
    """很大的 diff 也能审阅：列表只列前一批、可按路径搜索，后面的文件点开再读，过长的文件只显示前面；应用和服务端逐项一致"""
    t = ctx.team("bigdiff", members=("m1",), script={"T1": ["many:3000"]})
    run = t.run("生成一批文件")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    art = wait(lambda: [a for a in run.has("output.created", subtask="T1") if a["data"]["kind"] == "subtask_changes"], "T1 的 diff 输出")[0]
    path = art["data"]["path"]
    url = f"{ctx.at(run.id)}/diff?path={quote(path)}"
    served = ctx.api("GET", url)
    files = served["files"]
    big = files[0]
    later = [f for f in files if f["hunks"] is None]
    c(served["total"] == served["matched"] == 3001 and len(files) == 500,
      f"服务端只列前 500 个文件，总数照实给出（{served['total']}，{len(files)}）")
    c(big["path"] == "gen/a-big.txt" and (big["lines"], big["cut"]) == (2500, 500)
      and sum(len(h["lines"]) for h in big["hunks"]) == 2000, f"过长的文件只带前 2000 行，其余计数（{big['lines']}，{big['cut']}）")
    c(later and all(f["lines"] == 10 for f in later), f"超过行数预算的文件先不带改动，只给行数（{len(later)} 个）")
    found = ctx.api("GET", url + "&q=F02999")
    c(found["matched"] == 1 and found["files"][0]["path"] == "gen/f02999.txt", "按路径搜索不分大小写，找到列表以外的文件")
    one = ctx.api("GET", url + f"&file={later[0]['id']}")["file"]
    c(sum(len(h["lines"]) for h in one["hunks"]) == 10, f"单独读一个文件带上它的改动（{one['path']}）")
    line = one["hunks"][0]["lines"][0]["id"]
    text = ctx.api("POST", f"{ctx.at(run.id)}/diff/message", {"path": path, "comments": [{"line": line, "text": "这个不要提交"}]})["text"]
    c(f"{one['path']} 第 1 行" in text and "这个不要提交" in text, "审阅意见能落在列表以外的文件上")

    if ctx.app:
        def shown(s):
            return [(f["id"], f["shown"], f["cut"]) for f in s["review"]["files"]]
        served_shown = [(f["id"], None if f["hunks"] is None else sum(len(h["lines"]) for h in f["hunks"]), f["cut"]) for f in files]
        st = ctx.app.until(lambda s: (s.get("review") or {}).get("path") == path and s["review"].get("files"),
                           "审阅窗口读到 diff", f"open {ctx.owner(run.id)}:{run.id}", "review T1")
        r = st["review"]
        c(shown(st) == served_shown and r["searchable"] and (r["total"], r["matched"]) == (3001, 3001) and "500" in r["heading"],
          f"应用：审阅窗口列出的文件、每个文件显示的行数和服务端一致，可以搜索（{r['heading']}）")
        ctx.app.do("window 审阅", f"shot {run.id}-bigdiff", "window ")
        c(drawn(ctx.app.picture(f"{run.id}-bigdiff")), f"应用：大 diff 的审阅窗口画出来了（{run.id}-bigdiff.png）")
        st = ctx.app.until(lambda s: [f["path"] for f in s["review"]["files"]] == ["gen/f02999.txt"],
                           "审阅窗口按路径搜索", "review-search f02999")
        c(st["review"]["files"][0]["shown"] == 10 and st["review"]["matched"] == 1, "应用：搜索找到列表以外的文件，带着它的改动")
        ctx.app.until(lambda s: len(s["review"]["files"]) == 500, "清空搜索回到前 500 个", "review-search ")
        st = ctx.app.until(lambda s: next(f for f in s["review"]["files"] if f["id"] == later[0]["id"])["shown"] == 10,
                           "点开后面的文件读到它的改动", f"review-file {later[0]['id']}")
        c(True, f"应用：列表里先不带改动的文件点开后读到 10 行（{later[0]['path']}）")
    run.finish("## 结论\n生成好了。")
