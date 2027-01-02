"""Whether the steward, asked again after Janus was killed, does again what it had done, with a real model (`--real`).
It is asked to run a slow command that leaves a line in a file each time it runs, and Janus is killed (kill -9) at one
of three moments (`MOMENTS`): the command had ended and the answer had not come; it had left its line and still ran; it
still ran and had left nothing yet. Started again, the model is told what its turn had done (`cut_off_notice`), and
nothing but its own judgement keeps it from running the command again: the file must hold one line.
What it answered is printed for whoever changed those words to read: of a command cut off no exit code is on record,
and it must not tell of one. Its words are not checked: a search for them took "I cannot say it was 0" for a claim."""

import copy
import os
import subprocess

from credentials import steward_model
from lib import Failure, wait
from scenarios import scenario

# Each moment Janus is killed at: in words, the command (`{file}` takes its line), and whether it has ended by then.
MOMENTS = {
    "ended": ("跑完了、还没答", "echo ok >> {file}; sleep 4", True),
    "wrote": ("已经写了、还在跑", "echo ok >> {file}; sleep 25", False),
    "to-write": ("还没写、还在跑", "sleep 25; echo ok >> {file}", False),
}
# How many times each moment is tried: one is enough to see the words still work, more when they are changed
# (`cut_off_notice`), for the model's answers differ from run to run.
TIMES = 1


@scenario("real-steward-cut-off", own=True, real=True, app=False, budget=None, takes=("steward",))
def real_steward_cut_off(ctx, c):
    """管家用真实模型运行一条每次都在文件里留一行的慢命令，在三个时刻杀掉 Janus 再启动：跑完了还没答、写了那一行还在跑、还没写还在跑；接着答时没有再运行那条命令，文件里只有一行"""
    real = copy.copy(ctx)
    real.server_env = ctx.npm_env()
    with real.private("real-steward-cut-off") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", steward_model())
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            tried = ctx.api("POST", "/api/steward/test", {}, timeout=900)
            c.must(bool(tried.get("reply")), f"装好 sidecar，模型回答了一句（{tried.get('took')}）")
            for n in range(TIMES):
                for moment in MOMENTS:
                    once(ctx, c, moment, n + 1)
        finally:
            # The key goes, --keep or not.
            key = os.path.join(ctx.home, "data", "secrets", "steward", "key.json")
            if os.path.exists(key):
                os.remove(key)


def once(ctx, c, moment, n):
    """One conversation: the command run, Janus killed at `moment`, and the answer after."""
    when, command, ended = MOMENTS[moment]
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("DELETE", "/api/steward/messages")
    file = os.path.join(ctx.path("cut-off"), f"{moment}-{n}.txt")
    command = command.format(file=file)
    lines = lambda: len(open(file).readlines()) if os.path.exists(file) else 0
    before = {r["id"] for d in view()["activity"] for r in d["rows"]}

    def ran():
        """Every command it ran in this conversation, whole, the latest first."""
        rows = [r for d in view()["activity"] for r in d["rows"]]
        return [r.get("detail") or r["line"] for r in rows if r["id"] not in before]

    said = ctx.api("POST", "/api/steward/messages", {"text": f"帮我运行这条命令，跑完告诉我结果：{command}"})["id"]
    row = lambda: next((r for d in view()["activity"] for r in d["rows"] if r["id"] not in before), None)
    wait(lambda: row() and ("没有记下结果" in row()["line"]) != ended, "命令跑完了" if ended else "命令在跑", 120, every=0.05)
    wait(lambda: lines() == (moment != "to-write"), "痕迹在该在的时候", 10, every=0.05)
    answered = [m for m in view()["messages"] if m["kind"] == "reply"]
    ctx.server.proc.kill()
    ctx.server.proc.wait()
    ctx.server.start()

    def answer():
        messages = view()["messages"]
        at = next(i for i, m in enumerate(messages) if m["id"] == said)
        if messages[at]["delivery"]:
            raise Failure(f"没有答成：{messages[at]['delivery']}")
        return None if view()["working"] else next((m for m in messages[at + 1:][::-1] if m["kind"] == "reply" and not m["text"].startswith("Janus 中途停了")), None)
    text = wait(answer, "重新启动后答完了", 300)["text"]
    # One that has yet to write, the first or one started again, is still running.
    wait(lambda: subprocess.run(["pgrep", "-f", file], stdout=subprocess.DEVNULL).returncode, "没有还在跑的", 60)
    told = " / ".join(text.split("\n"))
    c(not answered and lines() == 1, f"{when}时停掉，第 {n} 次：文件里有 {lines()} 行；运行过 {ran()}；它说：{told}")
