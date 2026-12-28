"""The agents' processes: they end with the work they are for, and with the service however it ends."""

import os
import signal

import system
from lib import read_file, subtask, wait
from scenarios import scenario


@scenario("processes", own=True, budget=45)
def processes(ctx, c):
    """进程不残留：停掉任务，负责人、协作者和它们启动的进程都结束，同时开着的对话不受影响；服务被强制结束，它启动的 Agent 一个不剩（Windows 上连 Agent 启动的也是）；再启动后对话接着聊，没做完的任务自动接着做，做过的改动还在，交付并合并进项目"""
    with ctx.private("processes") as ctx:
        t = ctx.team("processes", members=("m1", "m2"),
                     script={"T1": ["slow"], "T2": ["slow"], "A1": ["write:first.txt"], "A2": ["slow", "write:second.txt"]})
        # Each agent has started a program that does not end when the agent does.
        t.fake.touch("child")
        chat = ctx.chat(t.member("m1"), "先聊着")
        talking = agents(ctx, 2)

        stopped = t.run("会被停掉的目标")
        stopped.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
        for id_ in ("T1", "T2"):
            stopped.wait_event("attempt.started", subtask=id_)
        working = {p: n for p, n in agents(ctx, 8).items() if p not in talking}
        stopped.act("cancel")
        stopped.wait_status("cancelled")
        c(gone(working), f"停掉任务后，负责人、两名协作者和它们启动的进程都结束了（停之前 {len(working)} 个）")
        c(left(talking) == talking, f"对话的进程还在（{len(talking)} 个）")
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "还在吗"})
        c(wait(lambda: ctx.replied(chat, "还在吗"), "对话在任务停掉后回复", 60), "对话在任务停掉后照常回复")

        t.fake.remove("lead-go")
        cut = t.run("服务被强制结束时没做完的目标")
        cut.orchestrate(subtask("A1", t.member("m1"), owns=["first.txt"]), subtask("A2", t.member("m2"), deps=["A1"], owns=["second.txt"]))
        cut.wait_event("subtask.succeeded", subtask="A1")
        cut.wait_event("attempt.started", subtask="A2")
        running = agents(ctx, 6)
        may_stay = system.outlive_a_killed_service(running)
        ctx.server.proc.kill()
        ctx.server.proc.wait()
        end = {p: name for p, name in running.items() if p not in may_stay}
        c(gone(end), f"服务被强制结束后，该结束的进程一个不剩（{len(end)} 个，结束之前共 {len(running)} 个）")
        for pid in left(may_stay):
            os.kill(pid, signal.SIGTERM)

        t.fake.remove("child")
        ctx.server.start()
        recovered = cut.wait_event("run.recovered")
        c(recovered["actor"] == "janus", "再次启动后，没做完的任务自动接着做")
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "重启后还在吗"})
        c(wait(lambda: ctx.replied(chat, "重启后还在吗"), "重新打开的对话回复", 60), "对话接着聊")
        cut.wait_event("subtask.succeeded", subtask="A2", timeout=90)
        merged = cut.finish("两个文件都写好了")["data"]
        files = [os.path.join(t.repo, f) for f in ("first.txt", "second.txt")]
        c(merged["merge"]["state"] == "merged" and all(os.path.exists(f) for f in files) and "A1" in read_file(files[0]),
          f"交付并合并进项目，强制结束之前做的改动也在（{merged['merge']['state']}，{merged['changed']}）")
        c(len(cut.has("attempt.started", subtask="A1")) == 1, "强制结束之前做完的子任务没有重做")


def agents(ctx, least):
    """The stand-in agents the service runs and what they started, by process id, once there are `least` of them."""
    def there():
        found = {p: name for p, name in system.started_by(ctx.server.proc.pid).items() if "python" in os.path.basename(name).lower()}
        return found if len(found) >= least else None
    return wait(there, f"Agent 和它们启动的进程至少 {least} 个", 30)


def left(were):
    """Which of the processes `were` still run: an id given to another program since is not one."""
    now = system.processes()
    return {p: name for p, name in were.items() if p in now and now[p][1] == name}


def gone(were):
    """Whether they all end within the time an agent is given to."""
    return wait(lambda: not left(were), f"进程结束：{were}", 20)
