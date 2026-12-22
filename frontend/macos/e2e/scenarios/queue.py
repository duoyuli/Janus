"""The dispatch queue: goal runs wait for a free slot, in order; a queued run only starts or is cancelled."""

from app import drawn
from lib import subtask
from scenarios import listed, scenario


@scenario("queue", own=True)
def queue(ctx, c):
    """派发队列：同时在做的任务满了时新目标排队，按先后开始；排队的任务只能马上开工或取消；暂停的任务让出位置；应用显示排位；队列跨项目，服务重启后在做的目标先自动继续、排队的目标等它让出位置"""
    # A server of its own with one slot.
    with ctx.private("queue", JANUS_MAX_RUNNING_RUNS="1") as ctx:
        t = ctx.team("queue", members=("m1",), script={"Q1": ["slow"]})

        first = t.run("占着位置的目标")
        first.orchestrate(subtask("Q1", t.member("m1")))
        first.wait_event("attempt.started", subtask="Q1")
        c(first.status() == "running", "第一个目标拿到唯一的位置，直接开始")

        second = t.run("排在第一位的目标")
        third = t.run("排在第二位的目标")
        c(second.status() == "queued" and third.status() == "queued", "位置满了，后两个目标排队")
        c([e["type"] for e in second.events()] == ["run.queued"], "排队的目标只有 run.queued，没有开始任何东西")
        c(second.detail()["run"].get("queuePosition") == 1 and third.detail()["run"].get("queuePosition") == 2, "详情按先后给出排位 1、2")
        served = third.detail()["run"]["label"]["text"]
        c(served in ("排队中 · 第 2 位", "Queued · #2"), f"详情带写好的排队胶囊（{served}）")
        rows = {r["id"]: r for r in ctx.api("GET", f"/api/records?project={t.project['id']}")["records"]}
        c(rows[third.id].get("queuePosition") == 2, "列表里的行也带排位")
        ctx.ui(c, third.id, lambda r, s: r["status"] == "queued" and r["label"] == served and r["goal"] == "排在第二位的目标",
               "排队的任务显示目标和服务端写好的排位 2", pages=("talk",))
        if ctx.app:
            ctx.app.until(lambda s: listed(s, t.project["id"])[third.id]["label"] == served, "侧栏任务的提示写出排位",
                          f"open project:{t.project['id']}")
            ctx.app.do("shot queue-project")
            c(drawn(ctx.app.picture("queue-project")), f"应用：侧栏任务的提示写「{served}」，项目页画出来了（queue-project.png）")

        code, _ = second.act_error("message", member="lead", text="你好")
        c(code == 409, "排队的目标不能发消息（409）")
        third.act("cancel")
        third.wait_status("cancelled")
        c(third.has("run.cancelled"), "取消排队的目标，它不会再开始")

        # Pausing the working run gives its slot to the next one.
        first.act("pause")
        second.wait_status("running")
        c(second.has("run.created"), "暂停第一个目标后，排在第一位的目标自动开始")
        first.act("resume")

        fourth = t.run("不等位置的目标")
        c(fourth.status() == "queued", "两个目标在做时新目标排队")
        first_in_line = fourth.detail()["run"]["label"]["text"]
        ctx.ui(c, fourth.id, lambda r, s: r["status"] == "queued" and r["label"] == first_in_line and "1" in first_in_line,
               "排队的任务排在第一位")
        fourth.act("start")
        fourth.wait_status("running")
        c(True, "「马上开工」越过位置开始排队的目标")
        if ctx.app:
            cancelled = next(r["label"]["text"] for r in ctx.api("GET", f"/api/records?project={t.project['id']}&lang=zh")["records"] if r["id"] == third.id)
            ctx.app.until(lambda s: listed(s, t.project["id"])[third.id]["label"] == cancelled, "侧栏任务的提示读到取消")
            c(True, f"应用：排队后取消的目标在侧栏的提示写「{cancelled}」")
        for r in (first, second, fourth):
            r.act("cancel")
            r.wait_status("cancelled")

        # One queue for every team, and it survives the service stopping.
        u = ctx.team("queue-other", members=("m1",), script={"Q2": ["slow"]})
        blocker = u.run("另一个项目占着位置的目标")
        blocker.orchestrate(subtask("Q2", u.member("m1")))
        blocker.wait_event("attempt.started", subtask="Q2")
        waiting = t.run("排在另一个项目后面的目标")
        c(waiting.status() == "queued", "队列跨项目：另一个项目的目标占着唯一的位置，这个目标排队")
        ctx.server.stop()
        ctx.server.start()
        blocker.wait_event("run.recovered")
        c(blocker.status() == "running" and blocker.has("run.interrupted")[-1]["data"].get("after") == "goes_on",
          "服务重启后，在做的目标记为中断并自动继续，拿回自己的位置")
        c(waiting.status() == "queued", "排队的目标仍在排队，没有抢走自动继续的目标的位置")
        blocker.act("cancel")
        blocker.wait_status("cancelled")
        waiting.wait_status("running")
        c([e["type"] for e in waiting.events()][:3] == ["run.queued", "run.starting", "run.created"],
          "位置空出后，排队的目标自动开始（排队、开始准备、开始，各一次）")
        ctx.ui(c, waiting.id, lambda r, s: r["status"] == "running" and r["live"], "重启后开始的目标在应用里是进行中")
        waiting.act("cancel")
        waiting.wait_status("cancelled")
