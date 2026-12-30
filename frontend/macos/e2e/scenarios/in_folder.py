"""A team's task changes the project's folder itself when nothing there is uncommitted and nothing
else works in it, and commits what it changed as it delivers. The others, in copies, are in worktrees.py."""

import json
import os
import subprocess

from app import drawn
from lib import read_file, subtask, wait
from scenarios import scenario


def _git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, check=True).stdout


def _shown(ctx, c, run, what, waits, pages=()):
    """The delivery as the service words it, and the app's card and the task's page saying the same."""
    view = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")
    note, place = "\n".join(view["review"]["mergeNote"]), view["page"]["git"]
    ctx.ui(c, run.id, lambda r, s: r["review"] and r["review"]["mergeNote"] == note and r["review"]["mergeWaits"] == waits
           and (r["git"]["from"], r["git"]["to"]) == (place["from"], place["to"]), f"{what}，和服务端写的一致", pages=pages)
    return note, place


@scenario("in-folder", budget=150)
def in_folder(ctx, c):
    """没有未提交内容的仓库里，团队直接改项目的文件夹：开始前和任务页写明在哪改、为什么；同时开始的第二个任务进副本，先做完也等第一个交付才合并；交付时文件夹里没提交的一起提交，用户同时写的也在内；暂存区里另有一份版本时一个都不提交、内容不丢，用户自己提交以后任务显示已提交"""
    t = ctx.team("in-folder", script={"T1": ["sh:a.txt,t1-go"], "T2": ["sh:same.txt,t2-go"]}, clean=True)
    # Another team in the same project, on a stand-in of its own: each lead finishes when told.
    other = ctx.team("in-folder-second", script={"T1": ["sh:b.txt"]}, clean=True)
    here = {"project": t.project["id"]}
    folder, branch, start = os.path.realpath(t.repo), _git(t.repo, "branch", "--show-current").strip(), _git(t.repo, "rev-parse", "HEAD").strip()

    team = f'start-who {json.dumps({"preset": t.preset["id"]})}'
    pre = t.draft()
    c(pre["place"]["line"].startswith("直接改这个文件夹") and pre["place"]["copy"] is False and pre.get("uncommitted") is None and pre["warnings"] == [],
      f"开始之前：写明直接改文件夹和为什么（{pre['place']['line']}）")
    if ctx.app:
        ctx.app.until(lambda s: s["start"]["project"] == t.project["id"] and s["start"]["place"] == pre["place"]["line"], "应用的开始页写着同一句",
                      "open start", f"start-project {t.project['id']}", team, "shot in-folder-start")
    first = t.run("第一件事")
    made = first.wait_event("run.created")["data"]
    c(made["place"] == {"why": "clean"} and not made.get("worktree") and os.path.realpath(first.workdir()) == folder, f"第一个任务直接在项目的文件夹里做（{made['place']}）")

    pre = other.draft(**here)
    c(pre["place"]["copy"] is True and "「第一件事」正在直接改" in pre["place"]["line"], f"它做着的时候，再开始会进副本，写明因为谁（{pre['place']['line']}）")
    if ctx.app:
        ctx.app.until(lambda s: s["start"]["place"] == pre["place"]["line"], "应用的开始页也改成进副本",
                      "open start", f"start-project {t.project['id']}", team, "shot in-folder-second")
    second = other.run("第二件事", **here)
    made = second.wait_event("run.created")["data"]
    c(made["place"] == {"why": "at_work", "other": "第一件事"} and os.path.realpath(second.workdir()) != folder, f"第二个任务在副本里做（{made['place']}）")

    first.orchestrate(subtask("T1", t.member("m1")))
    second.orchestrate(subtask("T1", other.member("m1")))
    second.wait_event("subtask.succeeded", subtask="T1")
    first.wait_event("tool.call", subtask="T1")
    c(not os.path.exists(f"{t.repo}/b.txt"), "第二个任务的文件不在项目的文件夹里")
    # The person writes meanwhile: a file they stage, one they do not, and the member's own.
    for name in ("mine.md", "idea.md", "a.txt"):
        with open(f"{t.repo}/{name}", "a") as f:
            f.write("mine\n")
    _git(t.repo, "add", "mine.md")

    second.finish("第二件事做完了")
    second.wait_status("delivered")
    note, _ = _shown(ctx, c, second, "先做完的第二个任务等第一个", False, pages=("talk",))
    c(second.has("run.delivered")[0]["data"]["merge"]["state"] == "waiting" and "第一件事" in note and _git(t.repo, "rev-parse", "HEAD").strip() == start
      and not os.path.exists(f"{t.repo}/b.txt"), f"第二个任务先交付：写明在等谁，分支没动（{note}）")

    t.fake.touch("t1-go")
    first.wait_event("subtask.succeeded", subtask="T1")
    first.finish("第一件事做完了")
    second.wait_event("run.merged")
    mine, theirs = _git(t.repo, "log", "--format=%H", f"{start}..HEAD").split()[::-1]
    names = lambda commit: _git(t.repo, "show", "--name-only", "--format=", commit).split()  # noqa: E731
    c(names(mine) == ["a.txt", "idea.md", "mine.md"] and names(theirs) == ["b.txt"], f"第一个任务的提交里有任务写的和用户写的，第二个随后自己合并（{names(mine)}，{names(theirs)}）")
    c(_git(t.repo, "status", "--porcelain") == "" and read_file(f"{t.repo}/a.txt") == "T1\nmine\n", "文件夹里没有剩下没提交的，两边写在同一个文件里的都在")
    first.wait_status("delivered")
    note, place = _shown(ctx, c, first, "第一个任务写明提交到哪、提交了什么", False, pages=("talk",))
    c(f"已提交到 {branch}（提交 {mine[:8]}）" in note and "3 个文件" in note, f"交付写明提交到哪、几个文件（{note}）")
    c("直接改" in place["from"], f"任务页写明在哪改（{place['from']} · {place['to']}）")
    note, _ = _shown(ctx, c, second, "等到以后，第二个任务写明已合并", False)
    c("结果已合并到" in note, f"第二个任务的交付换成已合并（{note}）")

    # The person stages the task's file and then writes on: a commit would lose what is staged.
    t.fake.remove("lead-go")
    third = t.run("第三件事")
    c(third.wait_event("run.created")["data"]["place"] == {"why": "clean"}, "文件夹空出来、也没有没提交的内容了，下一个任务又直接改")
    third.orchestrate(subtask("T2", t.member("m1")))
    wait(lambda: os.path.exists(f"{t.repo}/same.txt"), "任务改了 same.txt")
    third.wait_event("tool.call", subtask="T2")
    _git(t.repo, "add", "same.txt")
    with open(f"{t.repo}/same.txt", "a") as f:
        f.write("mine\n")
    t.fake.touch("t2-go")
    third.wait_event("subtask.succeeded", subtask="T2")
    head = _git(t.repo, "rev-parse", "HEAD").strip()
    third.finish("第三件事做完了")
    third.wait_status("delivered")
    note, _ = _shown(ctx, c, third, "没提交的写明为什么、怎么办", True, pages=("talk",))
    c("还没提交" in note and "same.txt" in note and _git(t.repo, "rev-parse", "HEAD").strip() == head and _git(t.repo, "status", "--porcelain") == "AM same.txt\n"
      and read_file(f"{t.repo}/same.txt") == "T2\nmine\n", f"暂存区里另有一份：没有自动提交，两份都在（{note}）")
    if ctx.app:
        ctx.app.do("appearance dark", f"open run:{third.id}", "page changes", "shot in-folder-dark", "appearance light")
        c(drawn(ctx.app.picture("in-folder-dark")), "深色下的交付和「改动」页（in-folder-dark.png）")
    _git(t.repo, "add", "same.txt")
    _git(t.repo, "commit", "-q", "-m", "both")
    third.wait_event("run.merged", timeout=90)
    note, _ = _shown(ctx, c, third, "用户自己提交以后，不再提醒", False)
    c(_git(t.repo, "log", "-1", "--format=%s").strip() == "both", f"用户自己提交以后，任务写明已经提交，Janus 没有再加提交（{note}）")


@scenario("in-folder-restart", own=True, budget=90)
def in_folder_restart(ctx, c):
    """直接改文件夹的任务交付以后，用户再要求改一处，这一轮没做完时服务重启：改动没提交，任务写明；用户说一句话、负责人没再改，这一轮结束就提交。只问了一句话时重启，用户写到一半的文件不提交，也不提醒。命令写的、用户写的都一起提交，不分是谁写的"""
    with ctx.private("in-folder-restart") as ctx:
        t = ctx.team("in-folder-restart", script={"T1": ["sh:a.txt"]}, clean=True)
        run = t.run("改一个文件")
        run.orchestrate(subtask("T1", t.member("m1")))
        run.wait_event("subtask.succeeded", subtask="T1")
        run.finish("做完了")
        run.wait_status("delivered")
        head = lambda: _git(t.repo, "rev-parse", "HEAD").strip()  # noqa: E731
        status = lambda: _git(t.repo, "status", "--porcelain")  # noqa: E731

        def cut_off(text):
            """Janus restarts while the lead is still in the turn `text` began."""
            turns = t.fake.calls().count("stays")
            run.act("message", member="lead", text=text)
            wait(lambda: t.fake.calls().count("stays") > turns, "负责人在这一轮里", 60)
            ctx.server.stop()
            ctx.server.start()

        start = head()
        with open(f"{t.repo}/half.md", "w") as f:
            f.write("half\n")
        cut_off("[stay] 这里为什么这样写？")
        c(not run.has("run.merge_handed_back") and head() == start and status() == "?? half.md\n", "只问了一句话时重启：用户写到一半的文件没提交，也不提醒")
        _git(t.repo, "add", "half.md")
        _git(t.repo, "commit", "-q", "-m", "half")

        start = head()
        cut_off("[write more.md] [stay] 再补一份")
        run.wait_event("run.merge_handed_back")
        note, _ = _shown(ctx, c, run, "重启以后写明还没提交", True, pages=("talk",))
        c("还没提交" in note and "重启" in note and head() == start and status() == "?? more.md\n", f"被打断的一轮改了文件：没提交，写明（{note}）")
        delivered = len(run.has("run.delivered"))
        run.act("message", member="lead", text="谢谢")
        wait(lambda: len(run.has("run.delivered")) > delivered, "下一轮结束又交付一次", 60)
        note, _ = _shown(ctx, c, run, "提交以后写明已提交", False)
        c(head() != start and status() == "" and _git(t.repo, "show", "--name-only", "--format=", "HEAD").split() == ["more.md"], f"负责人没再改文件，也把它提交了（{note}）")

        start = head()
        cut_off("[quiet odd.md] [stay] 用命令写一份")
        wait(lambda: len(run.has("run.merge_handed_back")) == 2, "重启以后又写明一次")
        with open(f"{t.repo}/mine.md", "w") as f:
            f.write("mine\n")
        delivered = len(run.has("run.delivered"))
        run.act("message", member="lead", text="好的")
        wait(lambda: len(run.has("run.delivered")) > delivered, "下一轮结束又交付一次", 60)
        note, _ = _shown(ctx, c, run, "命令写的提交以后写明已提交", False)
        c(head() != start and status() == "" and _git(t.repo, "show", "--name-only", "--format=", "HEAD").split() == ["mine.md", "odd.md"],
          f"命令写的和用户写的，不分是谁写的，一起提交（{note}）")
