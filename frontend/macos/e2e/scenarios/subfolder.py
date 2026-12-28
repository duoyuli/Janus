"""`repo-subfolder` fails on the code as of 2026.12.26: it reproduces what goes wrong there.

A project that is a folder inside a repository (`apps/client`): the same work is told the same way
as in a project at the repository's top."""

import os
import subprocess
from urllib.parse import quote

from lib import read_file, subtask, wait
from scenarios import scenario

SUB = "apps/client"
LINES = "".join(f"line {i}\n" for i in range(9))
# subtask: what it does, on which file (from the repository's top), whether it is told to own it.
# A project in a folder cannot have a subtask own a file outside it (the orchestration is refused).
WORK = {
    "T1": ("write", f"{SUB}/budget.py", True),    # tracked, by a command: no tool call names it
    "T2": ("write", f"{SUB}/new.md", True),       # new, by a command
    "T3": ("edit", f"{SUB}/code.py", True),       # tracked, by an edit tool
    "T4": ("write", f"{SUB}/shared.py", False),   # tracked, by a command, owned by nobody
    "T5": ("write", f"{SUB}/extra.md", False),    # new, by a command, owned by nobody
    "T6": ("write", "lib/util.py", False),        # outside the folder: tracked, by a command
    "T7": ("write", "lib/new.py", False),         # outside: new, by a command
    "T8": ("edit", "lib/tool.py", False),         # outside: tracked, by an edit tool
    "T9": ("write", "lib/loose.py", False),       # outside: new, by a command, owned by nobody
}
TRACKED = [f"{SUB}/budget.py", f"{SUB}/code.py", f"{SUB}/shared.py", "lib/util.py", "lib/tool.py"]


def _inside(ctx, t, name, folder):
    """Team `t` works in a project at `folder` of its repository."""
    if folder:
        t.project = ctx.api("POST", "/api/setup/projects", {
            "id": f"{name}-in", "name": f"{name}-in", "path": os.path.join(t.repo, folder), "who": {"preset": t.preset["id"]},
            "sharedContext": "", "readCommits": False})


def _work(ctx, c, name, folder):
    """One run of `WORK` in a project at `folder` of its repository."""
    at = lambda f: os.path.relpath(f, folder or ".")  # noqa: E731
    t = ctx.team(name, members=("m1",), script={i: [f"{how}:{at(f)}"] for i, (how, f, _) in WORK.items()},
                 files={f: LINES for f in TRACKED})
    _inside(ctx, t, name, folder)
    run = t.run("在项目里干活")
    ids = list(WORK)
    # One after another: what each diff covers does not depend on who is quicker.
    run.orchestrate(*[subtask(i, t.member("m1"), deps=ids[:n][-1:], **({"owns": [at(f)]} if owned else {}))
                      for n, (i, (_, f, owned)) in enumerate(WORK.items())])
    board = run.read_board(lambda b: all(f"[完成] {i}" in b for i in ids))
    say = lambda what: print(f"    <{name}> {what}", flush=True)  # noqa: E731
    say(f"工作目录 …/{run.workdir().split('/work/')[-1]}")
    for line in board.splitlines():
        if line.startswith("[完成]") or "痕迹核对" in line or "工作目录之外" in line:
            say(f"看板：{line.strip()}")

    def shown(path):
        return [f["path"] for f in ctx.api("GET", f"/api/runs/{run.id}/diff?path={quote(path)}")["files"]]

    loose = []
    for i, (how, f, owned) in WORK.items():
        d = run.wait_event("subtask.succeeded", subtask=i)["data"]
        c(d["traceGaps"] == [], f"{name} {i} {f}：没有对不上的提醒（{d['traceGaps']}；{d['traceNotes']}）")
        diffs = [e["data"] for e in run.has("output.created", subtask=i) if e["data"]["kind"] == "subtask_changes"]
        files = shown(diffs[-1]["path"]) if diffs else None
        # One that nothing tells the files of is given all that nobody else claims.
        if not owned and how == "write":
            loose.append(f)
        want = loose if not owned and how == "write" else [f]
        c(sorted(files or []) == sorted(want), f"{name} {i} {f}：子任务的改动是 {want}（{files}；{diffs[-1]['desc'] if diffs else '没有存'}）")
    for q, f in (("budget", f"{SUB}/budget.py"), ("util", "lib/util.py")):
        rows = [r["completion"].strip() for r in ctx.api("GET", f"/api/runs/{run.id}/suggest?key=subtask:T1&draft={quote('@' + q)}")["rows"]]
        # The menu lists the project's folder alone.
        offered = [] if at(f).startswith("..") else [f"@{at(f)}"]
        c(rows == offered, f"{name} @{q}：@ 菜单给出 {offered}（{rows}）")

    # The person has edits of their own, not committed, in files the run changed too.
    mine = [f"{SUB}/budget.py", "lib/util.py"]
    for f in mine:
        with open(os.path.join(t.repo, f), "w") as out:
            out.write(LINES.replace("line 0", "mine 0"))
    d = run.finish("## 结论\n都写好了")["data"]
    every = sorted(f for _, f, _ in WORK.values())
    c(sorted(d["changed"]) == every, f"{name} 交付：changed 是改过的全部文件（{d['changed']}）")
    say(f"合并：{d['merge']}")
    c("不会随交付合并" not in d["merge"]["note"], f"{name} 交付：没有把合并了的文件说成不会合并")
    c(d["merge"]["state"] == "merged" and all(read_file(os.path.join(t.repo, f)).startswith("mine 0\n") for f in mine)
      and all(i in read_file(os.path.join(t.repo, f)) for i, (_, f, _) in WORK.items()),
      f"{name} 合并：全部改动都到了用户的仓库，没提交的改动还在")
    saved = [e["data"] for e in run.has("output.created") if e["data"]["kind"] == "run_changes"][-1]
    c(sorted(shown(saved["path"])) == every, f"{name} 改动页：列出改过的全部文件，写法一致（{shown(saved['path'])}；{saved['desc']}）")
    view = ctx.api("GET", f"{ctx.at(run.id)}/view")
    docs = [(x["path"].split(f"/{run.id}/")[-1], x["source"]) for x in view["page"]["inspector"]["delivered"]]
    c(sorted(docs) == [(f"{SUB}/extra.md", "deliverable"), (f"{SUB}/new.md", "deliverable")], f"{name} 文档：交付的两份 Markdown 都在（{docs}）")
    for posts in view["feed"]["topics"].values():
        for p in posts:
            for line in p.get("lines", []):
                say(f"团队动态 {p.get('subtask')}：{line}")

    # What is not committed in the person's checkout, before another run and brought into it.
    subprocess.run(["git", "-C", t.repo, "stash", "-q"], check=True)
    for f in (f"{SUB}/budget.py", f"{SUB}/draft.md", "lib/util.py", "lib/draft.md"):
        with open(os.path.join(t.repo, f), "a") as out:
            out.write("draft\n")
    say(f"开始之前：{t.draft()['uncommitted']}")
    other = t.run("带上没提交的", carry=True)
    carried = other.wait_event("run.created")["data"]["worktree"]["carried"]
    root = other.workdir()[: -len(folder)] if folder else other.workdir()
    c(sorted(carried) == sorted([f"{SUB}/budget.py", f"{SUB}/draft.md", "lib/draft.md", "lib/util.py"])
      and all(read_file(os.path.join(root, f)).endswith("draft\n") for f in carried), f"{name} 带上没提交的改动：四个文件都带进副本（{carried}）")
    other.act("cancel")
    wait(lambda: other.status() == "cancelled", "取消")


def _others_change(ctx, c, name, folder):
    """A subtask nothing tells the files of, after one that owns the file it changed: both tracked,
    both changed with commands."""
    top = f"{folder}/" if folder else ""
    t = ctx.team(f"{name}-others", members=("m1",), script={"M1": ["write:owned.py"], "M2": ["write:loose.py"]},
                 files={f"{top}owned.py": LINES, f"{top}loose.py": LINES})
    _inside(ctx, t, f"{name}-others", folder)
    run = t.run("各改各的")
    run.orchestrate(subtask("M1", t.member("m1"), owns=["owned.py"]), subtask("M2", t.member("m1"), deps=["M1"]))
    run.wait_event("subtask.succeeded", subtask="M2")
    d = run.wait_event("output.created", subtask="M2", data__kind="subtask_changes")["data"]
    files = [f["path"] for f in ctx.api("GET", f"/api/runs/{run.id}/diff?path={quote(d['path'])}")["files"]]
    c(files == [f"{top}loose.py"], f"{name} M2：别人负责的 owned.py 不算在它的改动里（{files}；{d['desc']}）")
    run.finish()


def _folder_owned(ctx, c, name, folder):
    """Subtasks that own a folder (`src`) and work in it with commands alone."""
    top = f"{folder}/" if folder else ""
    script = {"K1": ["write:src/a.py"], "K2": ["write:src/b.py"], "K3": ["write:src/a.py"]}
    t = ctx.team(f"{name}-owned", members=("m1",), script=script, files={f"{top}src/a.py": LINES})
    _inside(ctx, t, f"{name}-owned", folder)
    run = t.run("改 src 里的文件")
    run.orchestrate(*[subtask(i, t.member("m1"), deps=d, owns=["src"]) for i, d in (("K1", []), ("K2", ["K1"]), ("K3", ["K2"]))])
    for i, what in (("K1", "改已跟踪的"), ("K2", "新建"), ("K3", "再改已跟踪的，目录里已有新文件")):
        gaps = run.wait_event("subtask.succeeded", subtask=i)["data"]["traceGaps"]
        c(gaps == [], f"{name} {i} 负责 src，用命令{what}：没有对不上的提醒（{gaps}）")
    run.finish()


@scenario("repo-root", budget=120, app=False)
def repo_root(ctx, c):
    """对照：项目就是仓库根，改 apps/client 里外的文件"""
    _folder_owned(ctx, c, "repo-root", "")
    _others_change(ctx, c, "repo-root", "")
    _work(ctx, c, "repo-root", "")


@scenario("repo-subfolder", budget=120, app=False)
def repo_subfolder(ctx, c):
    """项目是仓库的子目录 apps/client：核对、改动、交付和合并说的都和项目是仓库根时一样"""
    _folder_owned(ctx, c, "repo-subfolder", SUB)
    _others_change(ctx, c, "repo-subfolder", SUB)
    _work(ctx, c, "repo-subfolder", SUB)
