"""Order within a run's concurrency cap: a ready independent verification starts ahead of the queue,
and a subtask that only waits its turn reads 「排队中」, not 「等上游」."""

from lib import subtask
from scenarios import scenario


@scenario("verify-first", own=True)
def verify_first(ctx, c):
    """并发上限内的先后：同时只能做一个子任务时，依赖都完成、只在排队的子任务写「排队中」，依赖没完成的写「等上游」；被验证的子任务完成后，写在后面的独立验证先于排在它前面的普通子任务开始；应用里子任务的状态和服务端一致"""
    # A server of its own: one subtask in progress at a time.
    with ctx.private("verify-first", JANUS_MAX_CONCURRENT_ATTEMPTS="1", **ctx.short_waits) as ctx:
        t = ctx.team("verify-first", members=("m1", "m2", "m3"),
                     script={"T1": ["hold:t1-go"], "V1": ["hold:v1-go"], "T2": ["ok"]})
        m = t.member
        run = t.run("先核对再接着做")
        # V1 is written last: board order alone would start T2 before it.
        run.orchestrate(subtask("T1", m("m1")), subtask("T2", m("m3")), subtask("V1", m("m2"), verifies="T1"))
        run.wait_event("attempt.started", subtask="T1")

        def pills():
            """Each subtask's status and pill as the server words them in Chinese."""
            view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
            return {x["id"]: (x["status"], x["pill"]["text"]) for x in view["subtasks"]}

        def shown(want):
            """The app draws these subtasks' pills (the others are not checked)."""
            return lambda r, s: {k: v for k, v in ((x["id"], x["pill"]) for x in r["subtasks"]) if k in want} == want

        p = pills()
        c(p["T2"] == ("pending", "排队中") and p["V1"] == ("pending", "等上游"),
          f"T1 占着唯一的位置：没有依赖的 T2 写「排队中」，等 T1 的 V1 写「等上游」（{p}）")
        ctx.ui(c, run.id, shown({"T2": "排队中", "V1": "等上游"}),
               "子任务的状态和服务端一致：T2 排队中、V1 等上游", pages=("workbench",))

        t.fake.touch("t1-go")
        run.wait_event("attempt.started", subtask="V1")
        c(not run.has("attempt.started", subtask="T2"), "T1 完成后空出的位置给了就绪的 V1，T2 仍在排队")
        p = pills()
        c(p["T2"] == ("pending", "排队中") and p["V1"][0] != "pending", f"V1 开始了，T2 仍写「排队中」（{p}）")
        ctx.ui(c, run.id, shown({"T2": "排队中", "V1": p["V1"][1]}),
               "V1 在做、T2 排队中", pages=("page workbench",))  # a picture of its own name

        t.fake.touch("v1-go")
        run.wait_event("subtask.succeeded", subtask="T2")
        seq = {e["subtask"]: e["seq"] for e in reversed(run.has("attempt.started"))}  # each one's first start
        c(seq["T1"] < seq["V1"] < seq["T2"], f"开始的先后是 T1、V1、T2（{seq}）")
        run.finish()
