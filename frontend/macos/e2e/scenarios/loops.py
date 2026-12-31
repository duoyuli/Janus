"""A project's Loops, which are the project hub waking on a schedule: what they hand out and hear of, what they ask the person, pausing, the project hub that cannot work, deleting, and going with their project."""

import json

from app import drawn
from lib import Failure, Mcp, handed_out, wait
from scenarios import listed, scenario


@scenario("loops", own=True)
def loops(ctx, c):
    """项目的值班就是按时间表醒来的项目主控：谁来值班、交给谁不用选，接口也不认；时间表由服务端检查并算出接下来的时刻；新建后醒来一次并按时间表睡到下一个整点，开工的消息只有值班的提示；会话的工具和主控的一样，外加 ask 和 settle_questions，凭据不能冒充别的会话；派给数字员工、派到别的项目被拒；派出的任务带来源，每次醒来的提示附着项目里派出的活；派出的任务结束时以 dispatch 唤醒值班，结果写进醒来的提示；提问进收件箱和值班页，在应用里回答后唤醒它；暂停、手动唤醒；主控用不了时值班都停，写明原因，恢复后接着来；主控换了模型，下一次开工接着原来的会话用新的，会话里写一行说明；资源库里加了 Skill 也一样；删除；删除项目时它的值班和派出的任务一起删除；应用的侧栏（派出的任务、等你的数字、值班一行）和值班页（每次开工做了什么、会话里每次开工和收工的时刻）都与服务端一致"""
    # A server of its own: a session opens again when the library changes, which the scenarios on the
    # shared one do to theirs.
    with ctx.private("loops") as ctx:
        watch(ctx, c)


def watch(ctx, c):
    t = ctx.team("loops", members=("m1",))
    ws = t.project["id"]
    preview = ctx.api("GET", "/api/loops/schedule?cron=0+9+*+*+1-5")
    zone = ctx.api("GET", "/api/time-zone")["using"]
    c(len(preview["next"]) == 3 and preview["tz"] == zone, f"时间表由服务端按 Janus 的时区（{zone}）算出接下来三次（{preview['next']}）")
    c(len(preview["upcoming"]) == 3, f"每一次单独写成一段，客户端只在段之间换行（{preview['upcoming']}）")
    code, why = ctx.api_error("GET", "/api/loops/schedule?cron=0+9+*+*")
    c(code == 400 and "5 段" in str(why), f"不是 5 段的 cron 被拒绝，说明原因（{code}）")
    # The project hub does it: there is nobody to pick, and who would be is refused rather than ignored.
    desk = t.project_hub()
    for old in ({"by": {"employee": t.member("m1")}}, {"to": {"preset": t.preset["id"]}}):
        code, why = ctx.api_error("POST", f"/api/projects/{ws}/loops", dict({"prompt": "看看", "schedule": None}, **old))
        c(code in (400, 422), f"谁来值班、交给谁不再是值班的设置，写了被拒绝（{code}：{str(why)[:60]}）")
    made = ctx.api("POST", f"/api/projects/{ws}/loops",
                   {"prompt": "看看有什么新 issue", "schedule": {"cron": "0 * * * *"}, "wakeNow": True})
    loop_id, run = made["id"], made["solo"]
    c(made["name"] == "" and made["title"] == "看看有什么新 issue", "新建时不填名字：醒来之前用指令的第一行")
    c(not {"by", "to", "byName", "toName"} & set(made) and not made.get("stopped"), f"值班里没有谁来做、交给谁（{sorted(made)}）")

    h = ctx.run(run)
    events, kinds = h.events, h.has

    def view():
        return next(l for l in ctx.api("GET", f"/api/loops?project={ws}")["loops"] if l["id"] == loop_id)

    def last_seq():
        ev = events()
        return ev[-1]["seq"] if ev else 0

    def wake_for(reason, after, what):
        """The wake for `reason` after event `after`, once the sleep after it is recorded. Wakes are
        picked by reason, not counted: the Loop sleeps to the next full hour, and a test that
        crosses the hour gets a timer wake in between."""
        def found():
            return next((e for e in kinds("loop.woke") if e["seq"] > after and e["data"].get("reason") == reason), None)
        try:
            w = wait(found, what, 60)
        except Failure as e:
            seen = [(x["data"].get("reason"), x["seq"]) for x in kinds("loop.woke")]
            raise Failure(f"{e}：{after} 之后没有 {reason} 的开工，开工记录 {seen}") from None
        wait(lambda: any(x["seq"] > w["seq"] for x in kinds("loop.slept")), f"{what}之后睡下", 60)
        return w

    def prompts():
        return [json.loads(l[len("loop prompt "):]) for l in t.fake.calls().splitlines() if l.startswith("loop prompt ")]

    wait(lambda: kinds("loop.slept"), "第一次醒来结束", 60)
    woke = kinds("loop.woke")[0]["data"]
    c(woke["reason"] == "manual" and woke["n"] == 1, "新建并马上开工：第 1 次开工，原因是手动")
    sent = next(e for e in events() if e["type"] == "user.message")
    c(sent["actor"] == "janus" and sent["data"]["text"] == "看看有什么新 issue", "开工的消息来自 Janus，只有值班的提示，不带环境信息")
    v = view()
    slept = kinds("loop.slept")[0]["data"]
    c(v["status"]["phase"] == "sleeping" and v["status"]["nextWakeAt"] == slept["until"] and v["status"]["wakes"] == 1
      and slept["until"] % 3_600_000 == 0 and v["status"]["nextWakeReason"] == "timer",
      "值班睡到时间表的下一个整点，下次醒来的时刻就是 loop.slept 记下的")
    en = next(l for l in ctx.api("GET", f"/api/loops?project={ws}&lang=en")["loops"] if l["id"] == loop_id)["whenText"]
    c(", wakes today at " in en or ", wakes tomorrow at " in en, f"英文里句子中间的日期是小写（{en}）")
    layer = next(e for e in events() if e["type"] == "session.prompt" and (e.get("data") or {}).get("channel") == "collaboration")["data"]["prompt"]
    c(v["name"] == "" and v["title"] == "看看有什么新 issue" and "janus.dispatch" not in layer,
      "会话标题不当名字；没起名时用提示的第一行称呼，值班的系统层不列工具")
    c((v["status"]["lastSummary"] or "").startswith("看过了："), f"这次醒来的摘要是最后一条消息的第一行（{v['status']['lastSummary']}）")

    janus = t.fake.board(run, "lead")
    names = sorted(janus.tools())
    c(names == ["ask", "dispatch", "publish_artifact", "read_artifact", "recall", "remember", "send", "settle_questions", "status", "stop"],
      f"值班的会话有项目主控的四个工具、ask 和 settle_questions，加上项目记忆和 Artifacts 的（{names}）")
    status, body = janus.post({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
    say = (body or {}).get("result", {}).get("instructions") or ""
    c(status == 200 and all(f"- {t}：" in say for t in ["dispatch", "send", "status", "stop", "ask", "settle_questions"]) and "orchestrate" not in say,
      f"看板服务器的 instructions 一行一个列出值班的工具：{say[:80]}")
    v = ctx.api("PUT", f"/api/loops/{loop_id}", {"name": "issue 分拣", "prompt": v["prompt"], "schedule": v["schedule"]})
    c(v["name"] == v["title"] == "issue 分拣", f"用户给值班起名（{v['name']}）")
    # With the URL its session was given: the board's tools are refused, and so is another session's name.
    text, err = janus.call("orchestrate", {"subtasks": []})
    c(err and "没有这个工具" in text, f"值班的会话调用看板工具被拒绝（{text[:40]}）")
    status, _ = Mcp(janus.url.rsplit("/", 1)[0] + "/subtask/m1").post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
    c(status == 403, f"用值班会话的凭据冒充别的会话被拒绝（HTTP {status}）")
    for args, why in (({"goal": "修导出", "to": t.member("m1")}, "数字员工"), ({"goal": "修导出"}, "没写 to"),
                      ({"goal": "修导出", "to": t.preset["id"], "project": "别的项目"}, "只在项目「")):
        text, err = janus.call("dispatch", args)
        c(err and why in text, f"派不出去，说明原因（{text[:60]}）")
    dispatched = handed_out(janus, goal="修复导出时文件名乱码\n\n来源 https://example.com/7", to=t.preset["id"])
    sent_runs = ctx.api("GET", f"/api/records?loop={loop_id}")["records"]
    c([r["id"] for r in sent_runs] == [dispatched] and sent_runs[0]["origin"] == "loop" and kinds("work.dispatched")[-1]["data"]["id"] == dispatched,
      "派出的任务记下来自哪个值班，值班的会话里也记着派了它")
    seen, err = janus.call("status", {"id": dispatched})
    c(not err and dispatched in seen and "对话：" in seen, f"用 status 看派出的那件（{seen[:60]}）")
    # While the run works, what the Loop knows goes to its lead; only to its own runs.
    wait(lambda: ctx.api("GET", ctx.at(dispatched))["run"]["status"] == "running", "派出的任务开始干活", 60)
    text, err = janus.call("send", {"to": dispatched, "text": "文件名里可能有全角空格"})
    told = [e for e in ctx.api("GET", ctx.at(dispatched))["events"] if e["type"] == "user.message" and e["actor"] == "janus"]
    c(not err and told and told[-1]["data"]["byName"] == v["title"] and told[-1]["data"]["text"] == "文件名里可能有全角空格",
      f"值班的补充转给进行中的派出任务的负责人，写明来自值班（{text[:40]}）")
    text, err = janus.call("send", {"to": run, "text": "你好"})
    c(err and "没有派出过" in text, f"不是它派出的，不能带话（{text[:40]}）")
    if ctx.app:
        # The lead is in the middle of its turn, which what a dispatcher adds waits for.
        def told(s):
            r = s.get("run") or {}
            return r.get("id") == dispatched and r["conversations"]["member:lead"]["pending"]
        s = ctx.app.until(told, "应用：派出的任务里有值班补充的话", f"open run:{dispatched}", "shot loops-told")
        c([(m["text"], m["label"]) for m in told(s)] == [("文件名里可能有全角空格", f"来自值班「{v['title']}」 · 排队 · 这一轮结束后发送")] and drawn(ctx.app.picture("loops-told")),
          f"应用：值班补充的话排在输入框上方，等负责人这一轮结束，写明来自值班，只有它说的原话（{told(s)}；loops-told.png）")
        ctx.app.until(lambda s: listed(s, ws)[dispatched]["origin"] == "loop", "侧栏里派出的任务标出来自值班", f"open project:{ws}")
        ctx.app.until(lambda s: any(l["id"] == loop_id and l["wakes"] == view()["status"]["wakes"] and "每小时" in l["when"] for l in s["loops"])
                      and next(g for g in s["sidebar"]["projects"] if g["id"] == ws)["loops"]["count"] == 1,
                      "应用读到值班和它的时间表，侧栏的项目下有值班一行")
        ctx.app.do(f"open project:{ws}", "shot loops-project")
        c(drawn(ctx.app.picture("loops-project")), "应用：项目页的值班一节和来自值班的记录画出来了（loops-project.png）")
        ctx.app.do(f"loop-new {ws}", "shot loop-editor", "close-sheet")
        c(drawn(ctx.app.picture("loop-editor")), "应用：新建值班的表单画出来了（loop-editor.png）")
        # The project's Loops page, on this one: what each wake did as the server has it.
        served = ctx.api("GET", f"/api/loops/{loop_id}/log?limit=20&lang=zh")
        page = ctx.app.until(lambda s: s["loopLog"] == {"loop": loop_id, "wakes": served}, "值班页逐次列出它做了什么", f"loop {loop_id}", "shot loops-page")
        c(page["screen"] == f"loops:{ws}" and served and drawn(ctx.app.picture("loops-page")),
          f"应用：项目的值班页逐次列出它做了什么，和服务端一致（{len(served)} 次；loops-page.png）")
        # Each wake is marked in its session where the server recorded it: which one, when and why it
        # started; when it ended, how long it took and when the next one is.
        def marked(s):
            server = [e for e in events() if e["type"] in ("loop.woke", "loop.slept")]
            got = ((s.get("run") or {}).get("loop") or {}).get("marks") or []
            return [(m["seq"], m["type"]) for m in got] == [(e["seq"], e["type"]) for e in server] and (server, got)
        page = ctx.app.until(marked, "值班的会话标出每次开工和收工", f"open {ctx.owner(run)}:{run}")
        c(page["run"]["loop"]["title"] == v["title"], f"应用：值班的会话写着值班的名字（{v['title']}）")
        server, got = marked(page)
        woke, slept = server[0], server[1]
        lines = ctx.api("GET", f"{ctx.at(run)}/view")["lines"]
        c(got[0]["text"].startswith((f"第 {woke['data']['n']} 次开工 · ", f"Wake {woke['data']['n']} · "))
          and got[0]["text"].endswith(("· 你让它开工", "· you woke it")),
          f"应用：开工的分隔线写第几次、几点、为什么开工（{got[0]['text']}）")
        c(("收工（" in got[1]["text"] or "Ended " in got[1]["text"]) and ("下次开工：" in got[1]["text"] or "next wake: " in got[1]["text"])
          and [m["text"] for m in got] == [lines[str(m["seq"])]["text"] for m in got],
          f"应用：收工一行写几点收工、用了多久和下次开工，两行都是服务端写好的（{got[1]['text']}）")
        drawn_rows = {r["id"] for r in page["run"]["conversation"]["rows"]}
        c(any(m["seq"] in drawn_rows for m in got), "应用：开工和收工的行画在会话里")
        field = ctx.api("GET", f"{ctx.at(run)}/view?lang=zh")["sessions"]["member:lead"]["mode"]["placeholder"]
        c("项目主控" in field and v["title"] not in field, f"输入框写着发给项目主控，不是值班的名字（{field}）")
        ctx.app.do("shot loop-session")
        c(drawn(ctx.app.picture("loop-session")), "应用：值班的会话画出来了（loop-session.png）")

    # A question goes to the inbox; the answer wakes the Loop.
    text, err = janus.call("ask", {"question": "先修哪个？", "options": ["导出", "设置"]})
    c(not err, "值班用 ask 问用户，不等回答")
    asked = wait(lambda: kinds("question.escalated"), "问题记在值班的会话里", 30)[0]
    if ctx.app:
        s = ctx.app.until(lambda s: any(e["run"] == run and e["kind"] == "question" for e in s["pending"]), "问题进了收件箱", "open inbox")
        c(True, "应用：值班的问题在收件箱里")
        # The sidebar counts it on the project's Loops line and in the project's number.
        mine = [e for e in s["pending"] if e["run"] == run]
        group = lambda h: next(g for g in h["sidebar"]["projects"] if g["id"] == ws)
        served = lambda: next(p for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] if p["id"] == ws)
        side = ctx.app.until(lambda h: group(h)["loops"]["waiting"] == len(mine) and group(h)["waiting"] == served()["waiting"],
                             "侧栏的值班一行和项目的数字算上这个问题", f"open project:{ws}", "shot loops-waiting")
        c(group(side)["waiting"] >= len(mine) and drawn(ctx.app.picture("loops-waiting")),
          f"应用：侧栏的值班一行写着有几件等你（{group(side)['loops']}），项目的数字也算上它（{group(side)['waiting']}，loops-waiting.png）")
        ctx.app.until(lambda s: any(i["key"] == asked["data"]["key"] for i in (s.get("run") or {}).get("inbox", [])),
                      "值班的会话里也能回答这个问题", f"open {ctx.owner(run)}:{run}")
        c(True, "应用：值班的会话里列出待回答的问题")
        # Answer with the inbox's first quick answer, as the person would.
        s = ctx.app.do("open inbox")
        key = next(e["key"] for e in s["pending"] if e["run"] == run and e["kind"] == "question")
        ctx.app.do(f"inbox-act {key}:0")
    else:
        ctx.api("POST", f"{ctx.at(run)}/actions", {"type": "answer", "key": asked["data"]["key"], "answer": "导出"})
    # Two steps, so a timeout says which one failed: the answer reaching the server, or it waking the Loop.
    answered = wait(lambda: kinds("question.answered"), "回答到达服务", 30)[0]
    wake_for("answer", answered["seq"], "回答唤醒值班")
    c(True, "回答之后值班以 answer 醒来")
    c(any("问：先修哪个？\n  答：导出" in p for p in prompts()), "值班醒来的提示里带着问题和回答")

    # Paused: no clock, still wakes by hand.
    paused = ctx.api("POST", f"/api/loops/{loop_id}/pause", {})
    c(paused["state"] == "paused" and paused["status"]["phase"] == "paused" and paused["status"]["nextWakeAt"] is None, "暂停后没有下次醒来的时刻")
    if ctx.app:
        ctx.ui(c, run, lambda r, s: any(l["id"] == loop_id and l["phase"] == "paused" for l in s.get("loops", [])),
               "值班的会话显示已暂停", pages=("talk",))
    mark = last_seq()
    ctx.api("POST", f"/api/loops/{loop_id}/wake", {})
    wake_for("manual", mark, "暂停时手动唤醒")
    c(True, "暂停的值班仍可以手动唤醒")
    resumed = ctx.api("POST", f"/api/loops/{loop_id}/resume", {})
    c(resumed["state"] == "active" and resumed["status"]["nextWakeAt"] is not None, "继续后按时间表排下次醒来")

    # The project hub cannot work: every Loop of the project stops, says why, and goes on once it can again.
    whole = lambda: {k: v for k, v in next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == desk).items() if k != "seedUpdates"}
    ctx.api("POST", "/api/setup/employees", dict(whole(), agent=""))
    stuck = wait(lambda: view().get("stopped"), "项目主控没有 Agent 时值班停下", 30)
    under = lambda: ctx.api("GET", f"{ctx.at(run)}/view")["sessions"]["member:lead"]["mode"]["state"]
    c(under() == f"{stuck['title']}：{stuck['fix']}", f"值班的会话页，输入框下面写的也是这条原因（{under()}）")
    code, why = ctx.api_error("POST", f"/api/loops/{loop_id}/wake", {})
    c(stuck["title"] and view()["wakesAt"] is None and not view()["canWake"] and code == 400 and str(stuck["fix"]) in str(why), f"项目主控用不了：值班停了，写明原因，也叫不醒（{stuck['title']}；{code}）")
    if ctx.app:
        ctx.app.until(lambda s: (s["loopsStopped"] or {}).get("title") == stuck["title"]
                      and next(g for g in s["sidebar"]["projects"] if g["id"] == ws)["loops"]["line"] == "停了", "应用：不刷新就知道值班停了，侧栏也写着")
        ctx.app.do(f"loop {loop_id}", "shot loop-stopped")
        c(drawn(ctx.app.picture("loop-stopped")), "应用：项目主控用不了时的值班页画出来了（loop-stopped.png）")
    ctx.api("POST", "/api/setup/employees", dict(whole(), agent=t.member_agent["id"]))
    wait(lambda: not view().get("stopped") and view()["wakesAt"], "项目主控又能用时，值班照时间表接着来", 30)
    c(stuck["title"] not in under() and "下次开工" in under(), f"项目主控又有 Agent 以后，值班照时间表接着来，会话页也这样写（{under()}）")
    if ctx.app:
        ctx.app.until(lambda s: not s["loopsStopped"] and next(g for g in s["sidebar"]["projects"] if g["id"] == ws)["loops"]["line"] != "停了", "应用：不刷新就知道值班恢复了")

    # The project hub is set to another model: the next wake has it, in the session it was in.
    t.fake.touch("models")
    name = whole()["name"]
    ctx.api("POST", "/api/setup/employees", dict(whole(), model="deep"))
    mark = last_seq()
    opened = [e["data"]["session"] for e in kinds("member.status") if e["data"].get("session")]
    ctx.api("POST", f"/api/loops/{loop_id}/wake", {})
    wake_for("manual", mark, "换了模型之后开工")
    now = [e["data"] for e in kinds("member.status") if e["seq"] > mark and e["data"].get("session")]
    c(len(now) == 1 and now[0]["session"] == opened[-1] and now[0]["config"]["model"] == "deep"
      and 'set model "deep"' in t.fake.calls(), "项目主控换了模型，下一次开工接着原来的会话用新的模型")
    said = kinds("loop.retuned")
    line = ctx.api("GET", f"{ctx.at(run)}/view?lang=zh")["lines"][str(said[-1]["seq"])]["text"]
    c(len(said) == 1 and not kinds("loop.handed_over") and line == f"↪ Janus：{name}的设置改过（模型），接着原来的会话用新的",
      f"会话里写一行说明为什么换了（{line}）")
    ctx.ui(c, run, lambda r, s: any(row["id"] == said[-1]["seq"] for row in r["conversation"]["rows"]), "值班的会话里画出这一行说明")

    # A skill added to the library: the next wake has it, in the same session.
    ctx.api("POST", "/api/library/skills", {"name": "issue-triage", "description": "分拣 issue 的写法", "content": "先看标签。"})
    mark = last_seq()
    ctx.api("POST", f"/api/loops/{loop_id}/wake", {})
    wake_for("manual", mark, "资源库加了 Skill 之后开工")
    now = [e["data"] for e in kinds("member.status") if e["seq"] > mark and e["data"].get("session")]
    c(len(now) == 1 and now[0]["session"] == opened[-1] and "issue-triage" in [r["name"] for r in now[0]["config"]["resources"]],
      "资源库里加了 Skill，下一次开工接着原来的会话用上它")
    said = kinds("loop.retuned")
    line = ctx.api("GET", f"{ctx.at(run)}/view?lang=zh")["lines"][str(said[-1]["seq"])]["text"]
    c(len(said) == 2 and not kinds("loop.handed_over") and line == f"↪ Janus：资源库里给{name}用的变了（Skill），接着原来的会话用新的",
      f"会话里写明是资源库变了（{line}）")

    # The run it dispatched ends: the Loop wakes to judge it, told how it ended.
    mark = last_seq()
    ctx.api("POST", f"{ctx.at(dispatched)}/actions", {"type": "cancel"})
    wake_for("dispatch", mark, "派出的任务结束唤醒值班")
    ended = kinds("loop.dispatch_ended")
    c(ended and ended[-1]["data"]["id"] == dispatched and ended[-1]["data"]["why"] == "stopped",
      "派出的任务被取消后，值班以 dispatch 醒来，记下是哪个任务、怎么结束的")
    line = ctx.api("GET", f"{ctx.at(run)}/view?lang=zh")["lines"][str(ended[-1]["seq"])]
    c(line["kind"] == "handedBack" and line["id"] == dispatched and line["line"].endswith("停下了"), f"值班的对话里写着是哪件活、怎样了（{line['line']}）")
    ctx.ui(c, run, lambda r, s: line["line"] in [b["line"] for b in r["dispatched"]["handedBack"]], "值班的对话里画出交回来的这一行")
    back = next(p for p in prompts() if "上次醒来后交回来的结果" in p)
    c(f"（{dispatched}，" in back and "被用户停掉了" in back and "这个项目里派出的活" in back, "醒来的提示写着交回来的那件、是被用户停掉的，也附着项目里派出的活")
    # Its session opened anew since, with an address of its own.
    text, err = t.fake.board(run, "lead").call("send", {"to": dispatched, "text": "接着做"})
    c(err and "已经停止" in text, f"用户停掉的，值班不能让它接着做（{text[:40]}）")

    # Deleting it removes its session; the run it dispatched stays.
    ctx.api("DELETE", f"/api/loops/{loop_id}")
    c(not ctx.api("GET", f"/api/loops?project={ws}")["loops"], "删除值班")
    code, _ = ctx.api_error("GET", ctx.at(run))
    c(code == 404, "值班的会话一起删除")
    c(ctx.api("GET", ctx.at(dispatched))["run"]["origin"] == "loop", "它派出的任务保留")

    # Deleting the project takes its Loops along, and the runs they dispatched.
    other = ctx.api("POST", f"/api/projects/{ws}/loops", {"prompt": "每天早上看一眼", "schedule": {"cron": "0 9 * * *"}})
    if ctx.app:
        ctx.app.until(lambda s: any(l["id"] == other["id"] for l in s["loops"]) and ws in [p["id"] for p in s["projects"]],
                      "应用列出项目和它的第二个值班", "open inbox")
    ctx.api("DELETE", f"/api/setup/projects/{ws}")
    if ctx.app:
        # Only read: the global stream's `projects` and `loop` are what the app follows.
        ctx.app.until(lambda s: ws not in [p["id"] for p in s["projects"]] and not any(l["project"] == ws for l in s["loops"])
                      and dispatched not in json.dumps(s["sidebar"]), "删除项目后，应用不刷新就不再列出它、它的值班和派出的任务")
        c(True, "应用：删除项目后，不用刷新，项目、它的值班和派出的任务从应用里消失")
    c(not ctx.api("GET", f"/api/loops?project={ws}")["loops"] and ctx.api_error("GET", f"/api/solos/{other['solo']}")[0] == 404
      and ctx.api_error("GET", ctx.at(dispatched))[0] == 404, "删除项目，它的值班、值班的会话和派出的任务一起删除")
