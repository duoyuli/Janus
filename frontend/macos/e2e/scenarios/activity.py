"""How a subtask is being done, seen on the board while it is: the lead and the other collaborators
look at what its assignee says and calls, open one entry in full and later only what is new; whoever critiques
the work cannot."""

import re

from lib import subtask
from scenarios import scenario


def number(text, what):
    """The number of the first entry whose line has `what`."""
    return int(next(n[1] for n, x in ((re.match(r"(\d+) ", x), x) for x in text.splitlines()) if n and what in x))


def listed(text):
    """The lines of the entries, without how long ago each was."""
    return [x.split("（")[0] for x in text.split("过程，共", 1)[1].splitlines()]


@scenario("subtask-activity", budget=60)
def subtask_activity(ctx, c):
    """看一个子任务是怎样做的：协作者还在做时，负责人用 status 看到它的发言、失败的命令、正在运行的命令和思考，按编号展开一条；另一个协作者看到的一样；做完后按上次的编号往后看；挑错的人没有 status，它的提示里也没有做的人说的话，它的过程别人也看不到"""
    t = ctx.team("subtask-activity", members=("m1", "m2"),
                 script={"T1": ["midway:t1-go"], "T2": ["hold:t2-go"], "C1": ["hold:c1-go"]})
    run = t.run("改支付")
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
    run.wait_event("tool.started", subtask="T1", text="cargo build")
    lead, peer = run.lead(), t.fake.board(run.id, "T2")
    seen, err = lead.call("status", {"id": "T1"})
    c(not err and "T1 的测试都通过了。" in seen and "工具 [失败，退出码 101]" in seen and "工具 [还在运行]" in seen and "先想一想" in seen,
      f"T1 还在做，负责人看到它说测试通过、测试命令却失败了，两条都在，还有正在运行的命令和思考（{seen[:300]!r}）")
    failed, building = number(seen, "失败"), number(seen, "还在运行")
    one, err = peer.call("status", {"id": "T1", "entry": failed})
    c(not err and "cargo test -p pay" in one and "pay::refund ... FAILED" in one and "工作目录里的文件" in one,
      f"另一个协作者展开失败的那条：有完整的命令和输出的结尾，写明没列全、去哪看（{one[-160:]!r}）")
    same, err = peer.call("status", {"id": "T1"})
    c(not err and listed(same) == listed(seen), "另一个协作者看到的过程和负责人看到的一样")
    wrong, err = lead.call("status", {"id": "T2", "entry": failed})
    c(err and f"没有第 {failed} 条" in wrong, f"T1 的编号在 T2 里打不开（{wrong}）")

    t.fake.touch("t1-go")
    run.wait_event("subtask.succeeded", subtask="T1")
    new, err = lead.call("status", {"id": "T1", "entry": building})
    later = new.split("在它之后", 1)[-1]
    c(not err and "cargo build" in new.splitlines()[0] + new.split("在它之前", 1)[0] and "janus.submit" in later and "测试都通过了" not in later,
      f"T1 做完后，拿上次还在运行的那条的编号去看：它已经跑完，后面是新的过程和交结果（{new!r}）")

    t.fake.touch("t2-go")
    run.wait_event("subtask.succeeded", subtask="T2")
    t.fake.finish_lead("## 结论\n改好了")
    first = run.wait_event("attempt.started", subtask="C1")
    critic = t.fake.board(run.id, "C1")
    c(critic.tools() == ["report_issues"], f"挑错的人只有交问题的工具（{critic.tools()}）")
    text, err = critic.call("status", {"id": "T1"})
    c(err and "测试都通过了" not in text, f"挑错的人用自己的凭据调用 status 被拒绝（{text}）")
    prompt = first["data"]["prompt"]
    c("cargo test -p pay" in prompt and "测试都通过了" not in prompt and "自己说做得很好" not in prompt, "挑错的人的提示里有命令记录，没有做的人说的话")
    text, err = lead.call("status", {"id": "C1", "entry": failed})
    c(err and "C1 是挑错" in text, f"挑错的过程负责人也看不到（{text}）")
    t.fake.touch("c1-go")
    run.wait_event("run.delivered")
