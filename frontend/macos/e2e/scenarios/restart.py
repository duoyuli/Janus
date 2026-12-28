"""The server going away mid-run: what is kept, what is interrupted, and how work continues."""

import json
import threading

from app import drawn
from lib import subtask, wait
from scenarios import same_actions, scenario


@scenario("restart", own=True, budget=60)
def restart(ctx, c):
    """服务重启：进行中的 Run 记为中断后自动从中断处继续，暂停的 Run 不自动继续、列表照旧写「已暂停」、不进收件箱，看板和痕迹恢复，被重启打断的那次不算子任务的尝试次数，负责人恢复原来的会话并收到重启时的看板，接管中换了目标的负责人重启后接着做；已交付的 Run 回放时会话只读，重启后还能继续对话，交付时留下的决定不在内存里也能回答、回答重新打开负责人会话，同时发来的两条消息只恢复一次会话；恢复的会话拿到和原来一样的系统层，不再注入历史和第二份指令；应用重新连上"""
    # A server of its own: this scenario stops and starts it.
    with ctx.private("restart") as ctx:
        t = ctx.team("restart", members=("m1", "m2", "m3"), script={"T1": ["write:a.txt"], "T2": ["slow", "work-fail", "ok"], "T3": ["ok"]})
        run = t.run("跨越重启的目标")
        run.orchestrate(subtask("T1", t.member("m1"), owns=["a.txt"]), subtask("T2", t.member("m2")), subtask("T3", t.member("m3"), deps=["T2"]))
        run.wait_event("subtask.succeeded", subtask="T1")
        run.wait_event("attempt.started", subtask="T2")
        d = ctx.team("restart-done", members=("m1",))
        done = d.run("重启前就交付的目标")
        done.orchestrate(subtask("D1", d.member("m1")))
        done.wait_event("subtask.succeeded", subtask="D1")
        done.finish("交付了")
        # Delivered with a decision left to the person: it waits across the restart.
        q = ctx.team("restart-asked", members=("m1",))
        asked = q.run("交付时留了个问题的目标")
        text, err = asked.lead().call("ask_user", {"question": "要不要顺便发版？", "why": "发版要你的账号", "options": ["发", "不发"]})
        c(not err, f"负责人交出一个决定，没等回答就交付（{text}）")
        left = asked.wait_event("question.escalated", actor="lead")["data"]["key"]
        asked.finish("先交付，发不发版等你定")
        # Paused by the person before the restart: it waits for them afterwards.
        p = ctx.team("restart-paused", members=("m1",))
        paused = p.run("暂停着跨过重启的目标")
        paused.wait_status("running")
        paused.act("pause")
        paused.wait_event("run.paused")
        # The person stopped the lead and gave it a new goal: that hands the session back, so the
        # restart does not hold the lead for them.
        g = ctx.team("restart-goal", members=("m1",))
        regoal = g.run("接管中换了目标")
        regoal.wait_event("session.prompt", to="lead")
        regoal.act("interrupt", member="lead")
        wait(lambda: any("人工接管" in e["text"] for e in regoal.has("member.status", actor="lead")), "负责人转为人工接管")
        regoal.act("goal", text="接管后换的目标")
        handed = regoal.wait_event("session.handed_back", to="lead")
        g.fake.wait_call("goal 接管后换的目标")
        c(handed["text"] == "交还托管：负责人推进新目标",
          "接管中发新目标就是交还：记一条交还托管，负责人收到新目标")
        h = ctx.team("restart-chat", members=("m1",))
        chat = ctx.chat(h.member("m1"), "重启前说的话")
        # The person is looking at the working run when the server goes away.
        if ctx.app:
            watching = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == run.id and s["run"]["live"] and s["run"]["status"] == "running",
                                     "应用开着这个进行中的任务页", f"open {ctx.owner(run.id)}:{run.id}", "page plan")

        ctx.server.stop()
        meta = ctx.server.start()
        c(meta["home"] == ctx.home, "服务在同一个 Janus home 上重新启动")
        interrupted = run.wait_event("run.interrupted")
        c(interrupted["data"].get("after") == "goes_on", "重启时没结束的 Run 记为中断，写明服务启动后自动继续")
        c(done.status() == "delivered", "已交付的 Run 不受影响")
        if ctx.app:
            # The page left open keeps up on its own: the app is only read, nothing opened or reloaded.
            back = run.wait_event("run.recovered")["seq"]

            def caught_up(s):
                r = s.get("run") or {}
                if r.get("id") != run.id or r["events"] < back:
                    return False
                view = ctx.api("GET", f"{ctx.at(run.id)}/view")
                return r["live"] and r["status"] == view["run"]["status"] and r["allowed"] == {k: v["ok"] for k, v in view["actions"].items()}
            st = ctx.app.until(caught_up, "开着的任务页在服务回来后自己跟上", timeout=60)
            c(st["screen"] == watching["screen"] and st["run"]["panel"] == watching["run"]["panel"],
              f"应用：开着的任务页在服务断开又回来后自己读到恢复（第 {st['run']['events']} 条事件，{st['run']['status']}），"
              f"状态和能做的操作与服务端视图一致，页面没换（{st['screen']}，右边是 {st['run']['panel']}）")

        # The person paused this one: it waits for them, and nothing that needs a running run works.
        paused.wait_status("interrupted")
        c(paused.has("run.interrupted")[-1]["data"].get("after") == "paused", "重启前暂停的 Run 不自动继续，等你决定")
        c(not ctx.api("GET", ctx.at(paused.id))["live"], "暂停的 Run 不在内存中运行")
        row = next(r for r in ctx.api("GET", f"/api/records?project={p.project['id']}&lang=zh")["records"] if r["id"] == paused.id)
        inbox = ctx.api("GET", "/api/inbox?lang=zh")
        c(row["label"]["text"] == row["time"] == "已暂停" and row["waiting"] == 0
          and not [e for e in inbox["pending"] + inbox["later"] if e["run"] == paused.id],
          f"用户暂停的 Run 重启后照旧写「已暂停」，不进收件箱（{row['time']!r}，{row['waiting']}）")
        code, _ = paused.act_error("pause")
        c(code == 409, "中断的 Run 不能执行要求它正在运行的操作（409）")
        st = ctx.ui(c, paused.id, lambda r, s: r["status"] == "interrupted" and r["capsule"] == "已暂停", "应用重新连上服务，暂停的 Run 照旧写「已暂停」", pages=("talk",))
        if st:
            ok = same_actions(ctx, c, st, paused.id, "中断的 Run ")
            c(ok["resumeRun"] and not ok["pause"] and not ok["cancel"] and st["run"]["resumeNote"],
              "中断的 Run 可以从中断处继续，不能暂停或停止，任务标题下写着怎样继续")
        paused.act("resumeRun")
        resumed = paused.wait_event("run.recovered")
        c(resumed["actor"] == "user" and not resumed["data"].get("auto"), "你点「从中断处继续」后它接着做")
        paused.finish("继续后完成")

        # Nobody touched the working one: it went on by itself, with its lead's own session.
        lead_sid = next(e["data"]["session"] for e in run.events() if e["actor"] == "lead" and (e.get("data") or {}).get("session"))
        recovered = run.wait_event("run.recovered")
        c(recovered["actor"] == "janus" and recovered["data"].get("auto") is True, "没人操作，服务启动后自动从中断处继续")
        wait(lambda: len([u for u in t.fake.urls(run.id) if u.endswith("/lead")]) >= 2, "负责人会话以新的看板地址重新打开")
        c(True, "恢复后的负责人会话拿到新的看板地址（旧令牌作废）")
        # The lead's own session comes back with everything it did; it is told what the restart
        # changed instead of being given the goal again.
        t.fake.wait_call(f"lead resumed {lead_sid} ")
        calls = t.fake.calls()
        c(f"load {lead_sid}" in calls and calls.count("goal 跨越重启的目标") == 1,
          "负责人恢复原来的会话（session/load），没有重发 /goal")
        told = next(line for line in calls.splitlines() if line.startswith(f"lead resumed {lead_sid} "))
        c("T1 (" in told and "· 已完成" in told and "T2 (" in told and "Janus 停下时它正在工作" in told,
          "恢复提示列出重启时的看板：T1 已完成，T2 正在执行、接回自己的会话继续")
        c(any(e["type"] == "session.prompt" and e["data"].get("channel") == "resume" and e["data"].get("session") == lead_sid
              for e in run.events()), "恢复提示记在负责人原来的会话里（channel resume）")
        c(not [e for e in run.events() if e["seq"] > run.has("run.recovered")[-1]["seq"] and e["type"] == "session.prompt"
               and e["actor"] == "janus" and e.get("to") == "lead" and e["data"].get("via")],
          "恢复的负责人会话没有再注入负责人说明和指令")
        c(run.id in ctx.api("GET", "/api/meta")["atWork"], "服务报告这个 Run 在干活（/api/meta 的 atWork），应用自动更新会等它")
        ctx.ui(c, run.id, lambda r, s: r["status"] == "running", "恢复后的负责人会话显示恢复提示", pages=("member:lead",))
        # Handed back with its new goal, the lead goes on after the restart instead of waiting.
        regoal.wait_event("run.recovered")
        wait(lambda: [e for e in regoal.events() if e["type"] == "session.prompt" and e["data"].get("channel") == "resume"],
             "换了目标的负责人在重启后接着做")
        c(not regoal.has("session.taken_over", actor="janus"), "接管中换过目标的负责人，重启后不再等你的消息")
        ctx.ui(c, regoal.id, lambda r, s: "交还托管：负责人推进新目标" in json.dumps(r, ensure_ascii=False)
               and "仍等你的消息" not in json.dumps(r, ensure_ascii=False),
               "负责人的会话写着交还托管、推进新目标，没有「仍等你的消息」", pages=("member:lead",))
        regoal.finish("换了目标后完成")
        board = run.read_board(lambda b: "[完成] T3" in b, timeout=90)
        c("[完成] T2" in board, "中断的 T2 重新执行并完成，下游 T3 随后完成")
        broke = [e["data"]["next"] for e in run.has("attempt.failed") if e.get("subtask") == "T2"]
        c(broke == ["retry"] and not run.has("subtask.failed"), f"被重启打断的那次不算次数：T2 恢复后又断了一次，照样自动重试（{broke}）")
        c(not [e for e in run.has("attempt.started") if e.get("subtask") == "T1"][1:], "已完成的 T1 不重跑")
        lead = run.lead()
        detail, _ = lead.call("board", {"subtask": "T1"})
        c("a.txt" in detail, "重启后 T1 改过的文件（痕迹）仍在")
        run.finish("重启后也完成了")
        c(run.status() == "delivered", "恢复的 Run 交付")
        broken = [r for r in ctx.api("GET", f"/api/runs/{run.id}/view?lang=zh")["audit"] if not r["ok"]]
        c(broken == [], f"审计页的系统规则都满足：被重启打断的那次尝试已经结束，不算和下一次同时进行（{broken}）")
        wait(lambda: run.id not in ctx.api("GET", "/api/meta")["atWork"], "交付后负责人在等人，不再算在干活")
        c(True, "交付后负责人等你的消息，atWork 里不再有它，应用可以自动更新")

        # Delivered before the restart, it is no longer in the service's memory: the
        # card is shown in full and the page is not marked read-only, for the person to go on.
        st = ctx.ui(c, done.id, lambda r, s: r["status"] == "delivered" and r["review"], "重启前交付的 Run 在应用中已交付")
        if st:
            rv = st["run"]["review"]
            c(not st["run"]["live"] and rv["stage"] == "delivered" and rv["full"] and not st["run"]["readOnly"],
              f"应用：重启前交付、不在服务内存里的 Run 完整显示交付，不标只读"
              f"（live {st['run']['live']}，阶段 {rv['stage']}，只读 {st['run']['readOnly']}）")
            ok = same_actions(ctx, c, st, done.id, "重启前交付的 Run ")
            c("accept" not in ok and ok["resumeRun"] and not ok["cancel"] and ok["delete"],
              "重启前交付的 Run 能继续（服务端允许交付过的 Run 继续），不能停止，可以删除")
            # Replaying it shows the lead's session read-only: a draft typed there stays and is not sent.
            shot = f"{done.id}-replay-draft"
            ctx.app.do(f"open {ctx.owner(done.id)}:{done.id}", "page replay:3", "draft member:lead 回放时写的草稿", f"shot {shot}")
            c(drawn(ctx.app.picture(shot)), f"应用：回放中负责人会话显示「回放中」、输入框只读、草稿保留（{shot}.png）")
            ctx.app.do("page talk")
            c(not done.has("user.message"), "回放中写的草稿没有发出去")

        # The decision left with a delivery: the run is not in the service's memory, and the card
        # can still be answered; the answer reopens the lead's session and reaches it.
        if ctx.app:
            st = ctx.ui(c, asked.id, lambda r, s: any(x["key"] == left for x in r["cards"]),
                        "重启前交付、留了决定的 Run 在应用中列出这张卡片", pages=("talk",))
            card = next(x for x in st["run"]["cards"] if x["key"] == left)
            c(not st["run"]["live"] and card["answerable"],
              f"应用：Run 不在服务内存里，负责人留下的决定仍能回答（live {st['run']['live']}，answerable {card['answerable']}）")
            ctx.app.do(f"open {ctx.owner(asked.id)}:{asked.id}", f"card-pick {left} 发", f"card-send {left}")
        else:
            asked.act("answer", key=left, subtask="", answer="发")
        answered = asked.wait_event("question.answered", data__key=left, timeout=30)
        c(answered["data"]["answer"] == "发" and answered["data"].get("asMessage") is True,
          "回答记下，作为一条消息交给负责人")
        wait(lambda: [e for e in asked.events() if e["type"] == "user.message" and e["actor"] == "janus" and "要不要顺便发版？" in e["text"]],
             "回答重新打开负责人会话并送到", 60)
        c(True, "回答把 Run 重新打开，负责人收到「发」")

        # A run delivered before the restart takes a message: the lead's session reopens. Two sent at
        # once bring it back once, and both reach the lead.
        texts = ("重启后还记得吗", "再补一句")
        sends = [threading.Thread(target=done.act, args=("message",), kwargs={"member": "lead", "text": t}) for t in texts]
        for s in sends:
            s.start()
        for s in sends:
            s.join()
        said = wait(lambda: done.has("user.message")[1:] and done.has("user.message"), "两条消息都记下")
        sent = max(e["seq"] for e in said)
        wait(lambda: [e for e in done.events() if e["type"] == "member.message" and e["actor"] == "lead" and e["seq"] > sent], "负责人回复")
        c(sum(line.startswith("load ") for line in d.fake.calls().splitlines()) == 1, "两条消息同时发给只有事件记录的历史 Run，只加载一次原会话（session/load）")

        def reached(m):
            mid = m["data"]["id"]
            return any(e["type"] == "message.routed" and e["data"].get("id") == mid and e["data"].get("delivery") in ("steer", "prompt")
                       or e["type"] == "message.delivered" and mid in e["data"].get("ids", []) for e in done.events())
        wait(lambda: all(reached(m) for m in said), "两条消息都送到负责人")
        c(True, "同时发来的两条消息都送到恢复的负责人会话")
        kept_layer(c, d.fake.calls(), "重启前交付的 Run")
        c(not [e for e in done.events() if e["seq"] > sent and e["type"] == "session.prompt" and e["data"].get("via")],
          "恢复的负责人会话没有再注入任何系统层内容（没有交付摘要、之前的对话和第二份指令）")

        # A chat opened before the restart: the next message loads its session, which hears nothing again.
        before = max(e["seq"] for e in ctx.api("GET", ctx.at(chat))["events"])
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "重启后还在吗"})
        wait(lambda: ctx.replied(chat, "重启后还在吗"), "重新打开的对话回复", 60)
        kept_layer(c, h.fake.calls(), "重启前的对话")
        c(not [e for e in ctx.api("GET", ctx.at(chat))["events"] if e["seq"] > before and e["type"] == "session.prompt" and e["data"].get("via")],
          "恢复的对话没有注入之前的对话，也没有第二份数字员工的指令")
        ctx.ui(c, chat, lambda r, s: r.get("chat") and r["status"] == "running", "重启后重新打开的对话", pages=("density detail",))
        ctx.ui(c, run.id, lambda r, s: r["status"] == "delivered" and all(x["status"] == "succeeded" for x in r["subtasks"]),
               "恢复后的 Run 在应用中已交付，任务都已完成", pages=("talk", "audit"))


def kept_layer(c, calls, what):
    """The stand-in agent logs the system layer of each `session/new` and `session/load`: a loaded
    session must get exactly the one it was opened with."""
    layers = [line.split(" ", 3) for line in calls.splitlines() if line.startswith("layer ")]
    loads = [(sid, json.loads(text)) for _, method, sid, text in layers if method == "load"]
    opened = {sid: json.loads(text) for _, method, sid, text in layers if method == "new"}
    c(len(loads) == 1 and loads[0][0] in opened and loads[0][1] == opened[loads[0][0]],
      f"{what}：恢复原会话（session/load）时交回的系统层和打开时完全一样")
