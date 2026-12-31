"""A project that is a folder inside a repository (`apps/client`): the same work is told the same way
as in a project at the repository's top."""

import os
import subprocess
from urllib.parse import quote

import system
from app import drawn
from lib import LEFT_OPEN, read_file, subtask, wait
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
    """Team `t` works in a project at `folder` of its repository (or at that path, when absolute)."""
    if folder:
        t.project = ctx.api("POST", "/api/setup/projects", {
            "id": f"{name}-in", "name": f"{name}-in", "path": os.path.join(t.repo, folder), "who": {"agent": t.member_agent["id"]},
            "sharedContext": "", "readCommits": False})


def _delivered(ctx, run):
    """The documents the run's page lists as delivered, by path."""
    return [d["path"] for d in ctx.api("GET", f"{ctx.at(run.id)}/view")["page"]["inspector"]["delivered"]]


def _work(ctx, c, name, folder):
    """One run of `WORK` in a project at `folder` of its repository."""
    # As Git and Janus write a file of the project, on every system.
    at = lambda f: os.path.relpath(f, folder or ".").replace(os.sep, "/")  # noqa: E731
    t = ctx.team(name, members=("m1",), script={i: [f"{how}:{at(f)}"] for i, (how, f, _) in WORK.items()},
                 files={f: LINES for f in TRACKED})
    _inside(ctx, t, name, folder)
    run = t.run("在项目里干活")
    ids = list(WORK)
    # One after another: what each diff covers does not depend on who is quicker.
    run.orchestrate(*[subtask(i, t.member("m1"), deps=ids[:n][-1:], **({"owns": [at(f)]} if owned else {}))
                      for n, (i, (_, f, owned)) in enumerate(WORK.items())])
    run.read_board(lambda b: all(f"[完成] {i}" in b for i in ids))

    def shown(path):
        return [f["path"] for f in ctx.api("GET", f"/api/runs/{run.id}/diff?path={quote(path)}")["files"]]

    loose = []
    for i, (how, f, owned) in WORK.items():
        d = run.wait_event("subtask.succeeded", subtask=i)["data"]
        c(d["traceGaps"] == d["traceNotes"] == [], f"{name} {i} {f}：没有对不上的提醒，也没说不会合并（{d['traceGaps']}；{d['traceNotes']}）")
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
    c("不会随交付合并" not in d["merge"]["note"], f"{name} 交付：没有把合并了的文件说成不会合并")
    c(d["merge"]["state"] == "merged" and all(read_file(os.path.join(t.repo, f)).startswith("mine 0\n") for f in mine)
      and all(i in read_file(os.path.join(t.repo, f)) for i, (_, f, _) in WORK.items()),
      f"{name} 合并：全部改动都到了用户的仓库，没提交的改动还在")
    saved = [e["data"] for e in run.has("output.created") if e["data"]["kind"] == "run_changes"][-1]
    c(sorted(shown(saved["path"])) == every, f"{name} 改动页：列出改过的全部文件，写法一致（{shown(saved['path'])}；{saved['desc']}）")
    # A review names the files as the agent it goes to writes them, new and tracked, in the folder and beside it.
    said = []
    for i in ("T1", "T2", "T6", "T7"):
        path = [e["data"]["path"] for e in run.has("output.created", subtask=i) if e["data"]["kind"] == "subtask_changes"][-1]
        files = ctx.api("GET", f"/api/runs/{run.id}/diff?path={quote(path)}")["files"]
        own = next(f for f in files if f["path"] == WORK[i][1])
        line = own["hunks"][0]["lines"][-1]["id"]
        text = ctx.api("POST", f"{ctx.at(run.id)}/diff/message", {"path": path, "comments": [{"line": line, "text": "改一下"}]})["text"]
        said.append((f"\n- {at(WORK[i][1])} " in text, text))
    c(all(ok for ok, _ in said), f"{name} 审阅意见：文件从 Agent 干活的文件夹写（{[t.splitlines()[-2:] for _, t in said]}）")
    copy = run.workdir()[: -len(folder) - 1] if folder else run.workdir()
    docs = _delivered(ctx, run)
    notes = [os.path.normpath(f"{copy}/{SUB}/{n}") for n in ("extra.md", "new.md")]
    c(sorted(docs) == notes, f"{name} 文档：交付的两份 Markdown 都在（{docs}）")
    texts = [ctx.api("GET", f"/api/runs/{run.id}/doc?path={quote(p)}", raw=True)[1].decode() for p in notes]
    c(texts == ["T5\n", "T2\n"], f"{name} 文档：两份都能打开（{texts}）")
    code, _ = ctx.api_error("GET", f"/api/runs/{run.id}/doc?path={quote(f'{copy}/lib/util.py')}")
    c(code == 403, f"{name} 文档：不是文档的文件仍不能从这里读（{code}）")
    _in_app(ctx, c, run, name, notes, every)

    # What is not committed in the person's checkout, before another run and brought into it.
    subprocess.run(["git", "-C", t.repo, "stash", "-q"], check=True)
    for f in (f"{SUB}/budget.py", f"{SUB}/draft.md", "lib/util.py", "lib/draft.md"):
        with open(os.path.join(t.repo, f), "a") as out:
            out.write("draft\n")
    pre = t.draft()["uncommitted"]
    c(len(pre["files"]) == 5, f"{name} 开始之前：提醒有 5 个文件没提交（{pre['files']}）")
    other = t.run("带上没提交的", carry=True)
    carried = other.wait_event("run.created")["data"]["worktree"]["carried"]
    root = other.workdir()[: -len(folder)] if folder else other.workdir()
    c(sorted(carried) == sorted([f"{SUB}/budget.py", f"{SUB}/draft.md", "lib/draft.md", "lib/util.py", LEFT_OPEN])
      and all(read_file(os.path.join(root, f)).endswith("draft\n") for f in carried if f != LEFT_OPEN), f"{name} 带上没提交的改动：五个文件都带进副本（{carried}）")
    other.act("cancel")
    wait(lambda: other.status() == "cancelled", "取消")


def _in_app(ctx, c, run, name, notes, every):
    """The app's page of changes and list of what the run delivered, and a document opened from it."""
    st = ctx.ui(c, run.id, lambda r, s: sorted(r["deliverables"]) == notes and r["review"]["changed"] == every,
                f"{name}：交付的卡片列出改过的全部文件，产出列出两份文档")
    if not st:
        return
    page = f"open {ctx.owner(run.id)}:{run.id}"
    for what, shot in (("changes", "改动页"), ("files", "产出页")):
        ctx.app.do("size 1500x1000", page, f"page {what}", f"shot {name}-{what}", "size 1000x800")
        c(drawn(ctx.app.picture(f"{name}-{what}")), f"应用：{shot}画出来了（{name}-{what}.png）")
    r = ctx.app.until(lambda s: (s.get("review") or {}).get("files"), "审阅窗口读到 T8 的改动", page, "review T8")["review"]
    c([f["path"] for f in r["files"]] == ["lib/tool.py"], f"应用：T8 的审阅窗口只有它改的文件（{[f['path'] for f in r['files']]}）")
    ctx.app.do(page, f"doc {notes[1]}", "window new.md", f"shot {name}-doc", "window ", f"doc close:{notes[1]}")
    c(drawn(ctx.app.picture(f"{name}-doc")), f"应用：从产出打开 new.md（{name}-doc.png）")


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


def _loop(ctx, c, name, folder):
    """A Loop that changed a file in the project's folder, and one beside it, says which. On a service of its
    own: the project hub does it, and there is one to a service."""
    with ctx.private(f"{name}-loop") as ctx:
        _loop_changed(ctx, c, name, folder)


def _loop_changed(ctx, c, name, folder):
    t = ctx.team(f"{name}-loop", members=("m1",), files={f"{SUB}/a.py": LINES, "lib/a.py": LINES})
    _inside(ctx, t, f"{name}-loop", folder)
    t.project_hub()
    for f in (f"{SUB}/loop.md", "lib/loop.md"):
        made = ctx.api("POST", f"/api/projects/{t.project['id']}/loops", {
            "prompt": f"看看 [write {os.path.relpath(f, folder or '.')}]", "schedule": None, "wakeNow": True})
        run = ctx.run(made["solo"])
        run.wait_event("loop.slept")
        files = run.wait_event("loop.touched")["data"]["files"]
        said = [p["sub"] for p in ctx.api("GET", f"{ctx.at(run.id)}/view")["board"]["pending"] if p["kind"] == "loop_touched"]
        c(files == [f] and said == [f], f"{name} 值班：提醒改了 {f}，从仓库根写（{files}，{said}）")


def _memory(ctx, c, name, folder):
    """A consolidation is told the files of a commit as a memory names the ones it rests on."""
    t = ctx.team(f"{name}-memory", members=("m1",), files={f"{SUB}/release.md": "just release\n", "lib/a.py": LINES})
    _inside(ctx, t, f"{name}-memory", folder)
    pid = t.project["id"]
    ctx.api("POST", "/api/setup/projects", {"id": pid, "readCommits": True})
    # Asked for, it starts at once. The one saving starts waits behind the other scenarios' (one at a
    # time over all projects); when that one was quicker, this is refused and it is the one running.
    ctx.api_error("POST", f"/api/projects/{pid}/memories/consolidate")
    solo = wait(lambda: ctx.api("GET", f"/api/projects/{pid}/memories?lang=zh")["consolidation"]["running"], "第一次整理开始", 30)
    t.fake.wait_call("consolidation prompt")
    prompt = ctx.run(solo).wait_event("user.message")["data"]["text"]
    told = [line.split("改了：")[1].split("、") for line in prompt.splitlines() if "改了：" in line]
    want = ["release.md"] if folder else ["README.md", f"{SUB}/release.md", "lib/a.py"]
    c([f for f in told[0] if f != "README.md"] == [f for f in want if f != "README.md"], f"{name} 记忆：提交改的文件从项目文件夹写（{told}）")
    release = next(f for f in told[0] if f.endswith("release.md"))
    text, err = t.fake.board(solo, "lead").call("remember", {
        "kind": "howto", "title": "发布", "hook": "用 just release 发布", "body": "用 just release 发布。", "refs": [release]})
    c(not err, f"{name} 记忆：照提示里的写法就能写成依据（{release}：{text[:60]}）")
    t.fake.touch("consolidation-go", "从提交记录记下 1 条")
    ctx.run(solo).wait_status("delivered")


def _through_a_link(ctx, c, name):
    """The project's folder is a link to the one in the repository."""
    t = ctx.team(f"{name}-link", members=("m1",), script={"L1": ["write:budget.py"], "L2": ["edit:../../lib/a.py"]},
                 files={f"{SUB}/budget.py": LINES, "lib/a.py": LINES})
    link = f"{t.repo}-link"
    system.link_folder(os.path.join(t.repo, SUB), link)
    _inside(ctx, t, f"{name}-link", link)
    run = t.run("从链接进来")
    run.orchestrate(subtask("L1", t.member("m1"), owns=["budget.py"]), subtask("L2", t.member("m1"), deps=["L1"]))
    said = [run.wait_event("subtask.succeeded", subtask=i)["data"] for i in ("L1", "L2")]
    c(all(d["traceGaps"] == d["traceNotes"] == [] for d in said), f"{name} 符号链接：没有对不上的提醒（{[d['traceGaps'] + d['traceNotes'] for d in said]}）")
    d = run.finish()["data"]
    c(d["changed"] == [f"{SUB}/budget.py", "lib/a.py"] and d["merge"]["state"] == "merged"
      and "L1" in read_file(f"{link}/budget.py"), f"{name} 符号链接：改动都合并回仓库（{d['changed']}，{d['merge']['state']}）")


def _outside_git(ctx, c, name):
    """The project's folder is in no repository: work in place, files from that folder."""
    t = ctx.team(f"{name}-plain", members=("m1",), script={"P1": ["edit:docs/plan.md"], "P2": ["write:note.md"]}, files={"docs/plan.md": LINES})
    system.remove_tree(os.path.join(t.repo, ".git"))
    run = t.run("不在 Git 里")
    run.orchestrate(subtask("P1", t.member("m1"), owns=["docs"]), subtask("P2", t.member("m1"), deps=["P1"], owns=["docs"]))
    gaps = [run.wait_event("subtask.succeeded", subtask=i)["data"]["traceGaps"] for i in ("P1", "P2")]
    c(gaps[0] == [] and len(gaps[1]) == 1 and "没有看到改动这些文件的工具调用" in gaps[1][0], f"{name} 不是 Git：按工具调用核对（{gaps}）")
    d = run.finish()["data"]
    docs = _delivered(ctx, run)
    c(d["changed"] == ["docs/plan.md"] and d["merge"]["state"] == "in_place" and docs == [os.path.normpath(f"{run.workdir()}/docs/plan.md")],
      f"{name} 不是 Git：交付列出改过的文件和文档（{d['changed']}，{d['merge']['state']}，{docs}）")


@scenario("repo-root", budget=120)
def repo_root(ctx, c):
    """对照：项目就是仓库根，改 apps/client 里外的文件；项目不在 Git 里时照原样"""
    _folder_owned(ctx, c, "repo-root", "")
    _others_change(ctx, c, "repo-root", "")
    _outside_git(ctx, c, "repo-root")
    _loop(ctx, c, "repo-root", "")
    _memory(ctx, c, "repo-root", "")
    _work(ctx, c, "repo-root", "")


@scenario("repo-subfolder", budget=120)
def repo_subfolder(ctx, c):
    """项目是仓库的子目录 apps/client（也可以是指向它的符号链接）：核对、改动、交付、文档、合并、值班的提醒和记忆读的提交记录说的都和项目是仓库根时一样"""
    _folder_owned(ctx, c, "repo-subfolder", SUB)
    _others_change(ctx, c, "repo-subfolder", SUB)
    _through_a_link(ctx, c, "repo-subfolder")
    _loop(ctx, c, "repo-subfolder", SUB)
    _memory(ctx, c, "repo-subfolder", SUB)
    _work(ctx, c, "repo-subfolder", SUB)
