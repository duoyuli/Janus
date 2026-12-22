"""Having someone find fault with the work before it is delivered (docs/domains/20261031-run_lifecycle.md#critique):
what they find goes back to whoever did it, round after round, and what the lead leaves as it is
stays on the delivery; and a critique starts ahead of the queue within a run's concurrency cap."""

import os

from lib import read_file, subtask
from scenarios import scenario


@scenario("critique")
def critique(ctx, c):
    """交付前挑错：改了成果的任务，负责人说完结论之后先由没做这件事的人在新会话里挑错，找到的问题发回做它的人在原会话改，再挑一轮；负责人写明不改的问题仍算没解决，列在交付里，结果先不放进分支；成果没改过的任务直接交付。应用里挑错的子任务、问题在哪一步和交付的提醒都和服务端一致"""
    t = ctx.team("critique", members=("m1", "m2"),
                 script={"T1": ["write:notes.md"], "C1": ["find:T1 find"], "C2": ["still:I2"], "lead-told": ["decline:I2", "ok"]})
    m = t.member
    run = t.run("写一份笔记")
    run.orchestrate(subtask("T1", m("m1")))
    run.read_board(lambda b: "[完成] T1" in b)
    c(not run.has("critique.opened"), "负责人还没说完结论时不挑错")
    delivered = run.finish("## 结论\n笔记写好了")["data"]
    opened = [e["data"]["subtasks"][0] for e in run.has("critique.opened")]
    first = run.has("attempt.started", subtask="C1")[0]
    c([x["id"] for x in opened] == ["C1", "C2"] and opened[0]["member"] != m("m1"),
      f"挑错两轮，由没做 T1 的人来做（{[(x['id'], x['member']) for x in opened]}）")
    c(first["data"]["session"] not in [e["data"]["session"] for e in run.has("attempt.started") if e["seq"] != first["seq"]],
      "每一轮挑错都是新会话")
    raised = [e["data"] for e in run.has("issue.raised")]
    sent = run.has("issue.sent_back")[0]["data"]
    c([x["id"] for x in raised] == ["I1", "I2"] and sent["subtasks"] == [{"subtask": "T1", "issues": ["I1"]}] and sent["lead"] == ["I2"],
      f"T1 的问题发回 T1，说不清是谁的交给负责人（{sent}）")
    t1 = [e["data"] for e in run.has("attempt.started", subtask="T1")]
    c(len(t1) == 2 and t1[1]["session"] == t1[0]["session"] and raised[0]["what"] in t1[1]["prompt"],
      "T1 在原来的会话里改，问题原样交给它")
    c([e["data"]["id"] for e in run.has("issue.resolved")] == ["I1"], "第二轮确认 I1 已经解决，I2 还在")
    left = delivered["issues"]
    c([(i["id"], i.get("declined")) for i in left] == [("I2", "用户要的就是这样")] and delivered["critique"]["rounds"] == 2,
      f"负责人写明不改的 I2 和理由列在交付里（{left}，{delivered['critique']}）")
    c(delivered["merge"]["state"] == "held" and "1 个问题没解决" in delivered["merge"]["note"] and not os.path.exists(f"{t.repo}/notes.md"),
      f"有问题没解决：照常交付，结果先不放进分支（{delivered['merge']}）")

    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    pills = {x["id"]: x["pill"]["text"] for x in view["subtasks"]}
    issues = {t: [(i["id"], i["pill"]["text"], i.get("reason", "")) for i in e["issues"]] for t, e in view["evidence"].items() if e["issues"]}
    c(issues["T1"] == [("I1", "已解决", "")] and issues["C1"] == [("I1", "已解决", ""), ("I2", "负责人不改", "用户要的就是这样")],
      f"服务端：T1 和挑错 C1 的页上都写着问题到了哪一步（{issues}）")
    signals = [(s["kind"], s["serious"]) for s in view["review"]["signals"] if s["kind"] == "issue"]
    c(signals == [("issue", True)] and view["capsule"]["text"] == "已交付 · 有没完成的" and "挑错 2 轮" in view["delivery"]["facts"],
      f"服务端：交付的提醒里有没解决的问题，算重的（{signals}，{view['capsule']['text']}，{view['delivery']['facts']}）")
    ctx.ui(c, run.id, lambda r, s: {x["id"]: x["pill"] for x in r["subtasks"]} == pills
           and {t: [(i["id"], i["pill"], i["reason"]) for i in e] for t, e in r["issues"].items()} == issues
           and r["review"]["facts"] == view["delivery"]["facts"]
           and [x["text"] for x in r["review"]["signals"]] == [x["text"] for x in view["review"]["signals"]],
           "子任务、问题和交付的提醒和服务端一致", pages=("talk", "plan", "subtask:T1", "subtask:C1"))
    run.act("accept")
    run.wait_status("accepted")
    c(read_file(f"{t.repo}/notes.md") == "T1\nT1\n", "验收后结果带着这个问题放进分支")

    # Nothing changed: nobody has anything to look at.
    quiet = ctx.team("critique-none", members=("m1",))
    look = quiet.run("只查一下")
    look.orchestrate(subtask("T1", quiet.member("m1")))
    look.read_board(lambda b: "[完成] T1" in b)
    done = look.finish("## 结论\n查过了")["data"]
    c(not look.has("critique.opened") and "critique" not in done, "什么都没改的任务不挑错，直接交付")


@scenario("critique-first", own=True)
def critique_first(ctx, c):
    """并发上限内的先后：同时只能做一个子任务时，依赖都完成、只在排队的子任务写「排队中」，依赖没完成的写「等上游」；负责人要求挑错的子任务完成后，对它的挑错先于排在前面的普通子任务开始，依赖它的下游等挑错结束；应用里子任务的状态和服务端一致"""
    # A server of its own: one subtask in progress at a time.
    with ctx.private("critique-first", JANUS_MAX_CONCURRENT_ATTEMPTS="1", **ctx.short_waits) as ctx:
        t = ctx.team("critique-first", members=("m1", "m2", "m3"),
                     script={"T1": ["hold:t1-go"], "C1": ["hold:c1-go"], "T2": ["hold:t2-go"]})
        m = t.member
        run = t.run("先挑错再接着做")
        run.orchestrate(subtask("T1", m("m1"), critique=True), subtask("T2", m("m3")), subtask("T3", m("m2"), deps=["T1"]))
        run.wait_event("attempt.started", subtask="T1")

        def pills():
            """Each subtask's status and pill as the server words them in Chinese."""
            view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
            return {x["id"]: (x["status"], x["pill"]["text"]) for x in view["subtasks"]}

        def shown(want):
            """The app draws these subtasks' pills (the others are not checked)."""
            return lambda r, s: {k: v for k, v in ((x["id"], x["pill"]) for x in r["subtasks"]) if k in want} == want

        p = pills()
        c(p["T2"] == ("pending", "排队中") and p["T3"] == ("pending", "等上游"),
          f"T1 占着唯一的位置：没有依赖的 T2 写「排队中」，等 T1 的 T3 写「等上游」（{p}）")
        ctx.ui(c, run.id, shown({"T2": "排队中", "T3": "等上游"}),
               "子任务的状态和服务端一致：T2 排队中、T3 等上游", pages=("talk",))

        t.fake.touch("t1-go")
        run.wait_event("attempt.started", subtask="C1")
        c(not run.has("attempt.started", subtask="T2"), "T1 完成后空出的位置给了对它的挑错 C1，T2 仍在排队")
        p = pills()
        c(p["C1"][1] == "挑错中" and p["T2"][1] == "排队中" and p["T3"][1] == "等上游",
          f"C1 写「挑错中」，T2 仍在排队，T1 完成了但 T3 还等着挑错（{p}）")
        ctx.ui(c, run.id, shown({"C1": "挑错中", "T2": "排队中", "T3": "等上游"}),
               "C1 挑错中、T2 排队中、T3 等上游", pages=("page talk",))  # a picture of its own name

        t.fake.touch("c1-go")
        t.fake.touch("t2-go")
        for id_ in ("T2", "T3"):
            run.wait_event("subtask.succeeded", subtask=id_)
        seq = {e["subtask"]: e["seq"] for e in reversed(run.has("attempt.started"))}  # each one's first start
        c(seq["T1"] < seq["C1"] < min(seq["T2"], seq["T3"]), f"开始的先后是 T1、C1，然后才是 T2 和 T3（{seq}）")
        run.finish()
