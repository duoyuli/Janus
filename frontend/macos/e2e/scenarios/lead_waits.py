"""A lead that waits for its board in its own way:
a Claude Code lead with nothing to do is told to watch its events file with Monitor and end its
turn, instead of calling `janus.wait` again and again; while a collaborator works it is not taken
for quiet, and the subtask's finish is written to the file and wakes it into a turn of its own. A
Codex lead sleeps instead: a finish wakes it whether `wait` told it to sleep or it slept again by itself.
In a round after a delivery, where no goal goes on and a turn's end is the report, the Claude Code lead's `wait`
is held until the subtask it handed out is done; one that ends its turn without `wait` is woken by the result, and
delivers what it says then."""

import threading
import time

from lib import subtask, wait
from scenarios import scenario


@scenario("lead_waits", own=True, budget=100)
def lead_waits(ctx, c):
    """负责人在等协作者时不空转：Claude Code 负责人第一次调用 janus.wait 就拿到「用 Monitor 盯事件文件，然后结束这一轮」的说明，之后负责人会话里只有这一次 janus.wait；停滞检测缩短到 3 秒，协作者干了很久，「待处理」里也没有「负责人没有动静」；子任务完成后这次看板推送记成「看板推送 · 写进负责人用 Monitor 盯的文件」，接着是负责人自己开的一轮；应用里负责人的会话有这一轮，janus.wait 不超过一次，「待处理」里没有「负责人没有动静」；交付后用户再要一件事，负责人派出子任务后调用 janus.wait，这次一直挂到子任务完成、不叫它挂 Monitor，中途返回时写明要等就再次调用，读到结果后才写报告，这一轮只交付一次；用户再要一件事，负责人派出子任务后没调用 janus.wait 就结束这一轮，子任务完成前不交付，完成后负责人被结果叫醒，看过才写的报告是这一轮的交付；Codex 负责人被第一个子任务的完成叫醒后，不再调用 janus.wait、自己又睡下，睡着时不算没有动静，第二个子任务完成照样把它叫醒"""
    # A session quiet for 3 seconds counts as stalled, instead of 10 minutes.
    with ctx.private("lead-waits", JANUS_STALL_AFTER_MS="3000") as ctx:
        run_it(ctx, c)
        sleeps_again(ctx, c)


def run_it(ctx, c):
    t = ctx.team("lead-waits", lead="claude", members=("m1",), script={"T1": ["hold:t1-go"], "T2": ["hold:t2-go"], "T3": ["hold:t3-go"], "unknown": ["round:round-go"]}, fake_files=("monitor",))
    run = t.run("等一个要跑很久的子任务")
    run.orchestrate(subtask("T1", t.member("m1")))
    run.wait_event("attempt.started", subtask="T1")

    began = time.time()
    told, err = run.lead().call("wait", {"timeout_sec": 600})
    cmd = told.split("`")[1] if told.count("`") >= 2 else ""
    c(not err and time.time() - began < 10 and cmd.startswith("tail -n +1 -F '") and "lead-events" in cmd,
      f"janus.wait 立即返回，告诉负责人用 Monitor 盯事件文件（{time.time() - began:.1f} 秒，{told[-160:]!r}）")
    t.fake.touch("monitor-go", cmd)
    t.fake.wait_call("monitor tail")

    # The collaborator works on for longer than the shortened stall: the lead is waiting, not quiet.
    time.sleep(8)
    waits = [e for e in run.has("tool.started") if not e.get("subtask") and "janus.wait" in e["text"]]
    c(len(waits) == 1, f"负责人会话里只有一次 janus.wait（{len(waits)} 次）")
    stalls = run.has("lead.stalled")
    pending = [e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == run.id and e["kind"] == "lead_stall"]
    c(not stalls and not pending, f"停滞检测 3 秒，8 秒里负责人没算作没有动静，「待处理」里没有它（{stalls}，{pending}）")

    t.fake.touch("t1-go")
    run.wait_event("subtask.succeeded", subtask="T1")
    pushes = wait(lambda: [e for e in run.has("session.prompt", data__channel="board") if "[完成] T1" in e["data"]["prompt"]],
                  "T1 的完成推给负责人", 30)
    c(len(pushes) == 1 and pushes[0]["data"]["monitor"] is True,
      f"T1 完成后推送写进事件文件，记成一次看板推送（{[e['data'].get('monitor') for e in pushes]}）")
    later = wait(lambda: [e for e in run.has("member.message", actor="lead") if e["seq"] > pushes[0]["seq"] and "看板来了" in e["text"]],
                 "推送之后负责人自己开的一轮", 30)
    c(later, f"推送之后负责人自己开了一轮，读到了看板推送（{later[0]['text'][:60]!r}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?session=member:lead&detail=1&lang=zh")
    line = view["lines"].get(str(pushes[0]["seq"]))
    c(line and "写进负责人用 Monitor 盯的文件" in str(line), f"服务端：这次推送写明是写进 Monitor 盯的文件（{line}）")

    if ctx.app:
        def lead(s):
            return ((s.get("run") or {}).get("conversations") or {}).get("member:lead") or {"rows": [], "calls": []}

        # The lead's conversation shows the push as the group's posts it carried, then the turn it woke.
        st = ctx.ui(c, run.id, lambda r, s: any(x["kind"] in ("reply", "text") and "看板来了" in x["text"] for x in lead(s)["rows"]),
                    "负责人的会话里有推送叫醒的那一轮", pages=("member:lead",), on=("page member:lead", "density detail"))
        if st:
            calls = [x for x in lead(st)["calls"] if "等待看板" in (x.get("what") or "")]
            c(len(calls) <= 1, f"应用：负责人的会话里没有反复的 janus.wait（{calls}）")
            c(not [e for e in st["pending"] if e["run"] == run.id and e["kind"] == "lead_stall"], "应用：「待处理」里没有「负责人没有动静」")
    run.finish("等到了")
    after_delivery(run, t, c)


def after_delivery(run, t, c):
    """The person asks the delivered run for one more thing."""
    run.wait_status("delivered")
    run.act("message", member="lead", text="再等一个子任务")
    run.wait_event("session.prompt", data__prompt="再等一个子任务")
    run.lead().call("wait", {"timeout_sec": 5})
    run.orchestrate(subtask("T2", t.member("m1")))
    run.wait_event("attempt.started", subtask="T2")
    told = []

    def reads():
        # A quiet T2 is reported stalled once in between: the lead reads that and waits on.
        while not told or not (told[-1][1] or "[完成] T2" in told[-1][0]):
            told.append(run.lead().call("wait", {"timeout_sec": 60}))

    waiting = threading.Thread(target=reads, daemon=True)
    waiting.start()
    # Longer than the shortened stall.
    time.sleep(6)
    c(not run.has("lead.stalled") and len(run.has("run.delivered")) == 1, f"交付后的一轮里负责人用 janus.wait 等着，6 秒里没算作没有动静，也没有交付（{run.has('lead.stalled')}）")
    t.fake.touch("t2-go")
    waiting.join(60)
    c(told and not told[-1][1] and "[完成] T2" in told[-1][0] and len(told) <= 2, f"T2 完成后 janus.wait 带着它的结果返回（{len(told)} 次，{told[-1:]}）")
    c(not any("tail -n" in text for text, _ in told) and all("再次调用 wait" in text for text, _ in told[:-1]) and "再次调用 wait" not in told[-1][0],
      "没有一次叫它挂 Monitor；T2 还没完成就返回的，写明要等就再次调用 wait")
    t.fake.touch("round-go", "T2 看过了，没问题")
    wait(lambda: len(run.has("run.delivered")) == 2, "这一轮交付", 30)
    time.sleep(2)
    said = [e["data"]["summary"] for e in run.has("run.delivered")]
    c(len(said) == 2 and said[1] == "T2 看过了，没问题", f"看过结果后写的报告才是这一轮的交付，只交付一次（{said}）")
    ends_early(run, t, c)


def ends_early(run, t, c):
    """The person asks for another thing, and the lead ends its turn without waiting for the subtask it handed out."""
    t.fake.remove("round-go")
    run.act("message", member="lead", text="再做一件")
    run.wait_event("session.prompt", data__prompt="再做一件")
    run.lead().call("wait", {"timeout_sec": 5})
    run.orchestrate(subtask("T3", t.member("m1")))
    run.wait_event("attempt.started", subtask="T3")
    t.fake.touch("round-go", "派出去了，等 T3")
    wait(lambda: run.has("member.message", actor="lead", text="派出去了，等 T3"), "负责人结束这一轮", 30)
    t.fake.remove("round-go")
    time.sleep(3)
    c(len(run.has("run.delivered")) == 2, "负责人没调用 janus.wait 就结束了这一轮，T3 还在做，没有交付")
    t.fake.touch("t3-go")
    woke = wait(lambda: [e for e in run.has("session.prompt") if "都有了结果" in e["data"]["prompt"]], "T3 的结果叫醒负责人", 30)
    c("[完成] T3" in woke[0]["data"]["prompt"] and len(run.has("run.delivered")) == 2, f"T3 完成后 Janus 把结果发给负责人，还没有交付（{woke[0]['data']['prompt'][:80]!r}）")
    t.fake.touch("round-go", "T3 看过了，可以交付")
    wait(lambda: len(run.has("run.delivered")) == 3, "这一轮交付", 30)
    time.sleep(2)
    said = [e["data"]["summary"] for e in run.has("run.delivered")]
    c(len(woke) == 1 and len(said) == 3 and said[2] == "T3 看过了，可以交付", f"看过 T3 的结果后写的才是交付，只交付一次（{said[2:]}）")


def sleeps_again(ctx, c):
    t = ctx.team("lead-sleeps", lead="codex", members=("m1", "m2"), script={"T1": ["hold:t1-go"], "T2": ["hold:t2-go"]}, fake_files=("steer",))
    run = t.run("等两个要跑很久的子任务")
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
    for s in ("T1", "T2"):
        run.wait_event("attempt.started", subtask=s)

    def pushes(of):
        return [e for e in run.has("session.prompt", data__channel="board") if of in e["data"]["prompt"]]

    def woken():
        return t.fake.calls().count("lead woke steered")

    def sleep():
        slept = len([e for e in run.has("tool.started") if e["text"] == "Sleep 43200s"])
        t.fake.touch("lead-call", '{"sleep": 43200000}')
        wait(lambda: len([e for e in run.has("tool.started") if e["text"] == "Sleep 43200s"]) > slept, "负责人睡下", 30)

    def sleep_until(done, nth):
        before = woken()
        sleep()
        # Longer than the shortened stall.
        time.sleep(5)
        stalls = run.has("lead.stalled")
        c(not stalls, f"Codex 负责人第 {nth} 次睡着的 5 秒里没算作没有动静（{stalls}）")
        t.fake.touch(f"{done.lower()}-go")
        run.wait_event("subtask.succeeded", subtask=done)
        wait(lambda: woken() > before, f"{done} 的完成叫醒负责人", 30)
        # The push is on record just after it went to the agent.
        pushed = wait(lambda: pushes(f"[完成] {done}"), f"{done} 完成的推送", 10)
        c(len(pushed) == 1, f"{done} 完成后推送一次，叫醒了睡着的 Codex 负责人（{len(pushed)} 次）")

    told, err = run.lead().call("wait", {"timeout_sec": 600})
    c(not err and "sleep 工具" in told, f"janus.wait 告诉 Codex 负责人去睡（{told[-120:]!r}）")
    # Both subtasks go quiet, which wakes the lead too. Heard first: whether that comes ahead of a
    # result or with it depends on when Janus looks.
    sleep()
    wait(lambda: woken() and pushes("[停滞] T1") and pushes("[停滞] T2"), "两个子任务的停滞提醒叫醒负责人", 30)
    sleep_until("T1", 1)
    sleep_until("T2", 2)
    waits = [e for e in run.has("tool.started") if not e.get("subtask") and "janus.wait" in e["text"]]
    c(len(waits) == 1, f"第二次睡下之前没有再调用 janus.wait（{len(waits)} 次）")
    run.finish("都等到了")
