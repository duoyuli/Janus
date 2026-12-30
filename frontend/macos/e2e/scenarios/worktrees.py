"""Runs on one repository work apart, each in its own worktree; outside git the person is reminded
of a run still working there."""

import os
import subprocess
from urllib.parse import quote

import system
from lib import read_file, subtask, wait
from scenarios import scenario


def _git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True).stdout


@scenario("worktrees")
def worktrees(ctx, c):
    """worktree：同一个仓库上的两个任务各自在 worktree 里改同一个文件互不干扰、.worktreeinclude 带上被忽略的文件、未提交改动的提醒和带上它们开始、删除时把副本里没提交的改动存成补丁、没删完时侧栏写着补丁在哪、交付时合并回任务开始时的分支且不碰用户没提交的改动、交付后负责人按要求做的提交再次交付并合并、冲突时不动用户目录并交给负责人一次；非 Git 目录上有任务在跑时提醒"""
    t = ctx.team("worktrees", members=("m1", "m2"), script={"T1": ["write:a.txt"], "T2": ["write:a.txt"]},
                 files={"README.md": "wt\n", ".gitignore": ".env\n", ".worktreeinclude": ".env\n"}, clean=True)
    with open(os.path.join(t.repo, ".env"), "w") as f:
        f.write("KEY=1\n")
    with open(os.path.join(t.repo, "draft.md"), "w") as f:
        f.write("half done\n")
    pre = t.draft()
    c(len(pre["uncommitted"]["files"]) == 1 and pre["uncommitted"]["canCarry"] is True and pre["warnings"] == []
      and pre["place"]["line"].startswith("在副本里改，因为有 1 个文件没提交"),
      f"开始之前：在副本里改，因为有 1 个文件没提交，可以带进任务（{pre['place']['line']}，{pre['uncommitted']['line']}）")
    # Brought along at the person's choice: the run's copy has it, theirs stays as it was.
    carried = t.run("带上改动的任务", carry=True)
    created = carried.wait_event("run.created")["data"]
    c(read_file(f"{carried.workdir()}/draft.md") == "half done\n" and created["worktree"]["carried"] == ["draft.md"]
      and read_file(f"{t.repo}/draft.md") == "half done\n",
      "选了带上改动：任务的副本里有 draft.md，run.created 记下带上的文件，用户目录里的原样不动")
    carried.act("cancel")
    carried.wait_status("cancelled")
    # Deleted, its copy's uncommitted draft.md is kept as a patch, and the answer says where.
    patch = os.path.join(ctx.home, "data", "deleted-runs", f"{carried.id}.patch")
    if ctx.app:
        # The app lets a run go by the view it holds; it has to have heard of the cancel first.
        ctx.ui(c, carried.id, lambda r, s: r["allowed"].get("delete"), "取消以后，应用里这个任务可以删除")
        note = ctx.app.do(f"delete-run {carried.id}")["toast"]
    else:
        note = ctx.api("DELETE", ctx.at(carried.id)).get("note")
    c(os.path.exists(patch) and "draft.md" in read_file(patch) and "half done" in read_file(patch) and patch in (note or ""),
      f"删除带着没提交改动的任务：改动存成 data/deleted-runs/{carried.id}.patch，" + ("应用的提示" if ctx.app else "删除的回答") + f"说出补丁在哪（{note}）")
    c(ctx.api_error("GET", f"/api/runs/{carried.id}")[0] == 404, "删除后任务不在了")

    # One that cannot all go, a file of its logs held back: its patch is written by then, and the
    # sidebar says where it is, also once the rest went.
    stuck = t.run("没删完的任务", carry=True)
    stuck.wait_event("run.created")
    stuck.act("cancel")
    stuck.wait_status("cancelled")
    with system.undeletable(os.path.join(ctx.home, "logs", "goals", stuck.id, "held")):
        code, said = ctx.api_error("DELETE", ctx.at(stuck.id))
        c(code == 400 and ctx.api_error("GET", f"/api/runs/{stuck.id}")[0] == 200, f"日志删不掉的任务没删完，还在列表里（{said}）")
        patch = os.path.join(ctx.home, "data", "deleted-runs", f"{stuck.id}.patch")
        told = lambda: next((k for k in ctx.api("GET", "/api/sidebar?lang=zh")["kept"] if k["id"] == stuck.id), None)  # noqa: E731
        c(told()["files"] == [patch] and "删除「没删完的任务」时" in told()["line"] and "half done" in read_file(patch),
          f"没删完，侧栏写着它的改动存在哪（{told()['line']}）")
    ctx.api("DELETE", ctx.at(stuck.id))
    c(ctx.api_error("GET", f"/api/runs/{stuck.id}")[0] == 404 and told()["files"] == [patch], "再删一次删完了，侧栏仍写着，直到关掉")
    if ctx.app:
        ctx.app.until(lambda s: any(k["files"] == [patch] for k in s["sidebar"]["kept"]), "应用的侧栏写着这个任务的补丁在哪")
    ctx.api("DELETE", f"/api/kept-patches/{stuck.id}?until={told()['keptAt']}")
    c(told() is None and os.path.exists(patch), "关掉以后不再提醒，补丁还在")

    branch = _git(t.repo, "branch", "--show-current").strip()
    start = _git(t.repo, "rev-parse", "HEAD").strip()
    first = t.run("第一个任务")
    second = t.run("第二个任务")
    # The person goes on editing a tracked file meanwhile, not committed: no delivery may lose it.
    with open(os.path.join(t.repo, "README.md"), "w") as f:
        f.write("wt, edited\n")
    kept = lambda: read_file(f"{t.repo}/README.md") == "wt, edited\n" and not _git(t.repo, "stash", "list").strip()  # noqa: E731
    first.orchestrate(subtask("T1", t.member("m1")))
    second.orchestrate(subtask("T2", t.member("m2")))
    first.wait_event("subtask.succeeded", subtask="T1")
    second.wait_event("subtask.succeeded", subtask="T2")
    a, b = first.workdir(), second.workdir()
    c(a != b and a != t.repo and b != t.repo, "两个任务各有一个 worktree，都不是项目的文件夹")
    c(read_file(f"{a}/a.txt") == "T1\n" and read_file(f"{b}/a.txt") == "T2\n",
      "两个任务同时改同一个文件 a.txt，各改各的")
    c(not os.path.exists(f"{t.repo}/a.txt"), "项目的文件夹不受影响")
    c(read_file(f"{a}/.env") == "KEY=1\n" and not os.path.exists(f"{a}/draft.md"),
      ".worktreeinclude 带上了被忽略的 .env，未提交的 draft.md 没有带进去")
    c(not first.has("subtask.conflict") and not second.has("subtask.conflict"), "两个任务之间没有冲突")
    git = first.wait_event("attempt.started", subtask="T1")["data"].get("git") or {}
    c(git.get("branch") == branch and git.get("head") == start and os.path.realpath(git.get("worktree", "")) == os.path.realpath(a),
      f"子任务的每次执行记下 Git 信息：分支、开始时的提交和 worktree 路径（{git}）")
    ctx.ui(c, first.id, lambda r, s: any(x["id"] == "T1" and branch in (x.get("git") or "") and start[:8] in (x.get("git") or "")
                                         and os.path.basename(a) not in (x.get("git") or "") for x in r["subtasks"]),
           "子任务页显示 Git 仓库、分支和提交，不显示 Janus 放副本的路径", pages=("subtask:T1", "workbench"), on=("page subtask:T1",))

    # Both leads read the same go file, so both runs deliver now and race to the branch: the one
    # that delivers first merges, the other's change to the same a.txt conflicts with it.
    first.finish("两个任务都完成")
    wait(lambda: first.has("run.delivered") and second.has("run.delivered"), "两个任务都交付", 60)
    won, lost = (first, second) if first.has("run.merged") else (second, first)
    won_cwd, text = (a, "T1\n") if won is first else (b, "T2\n")
    won.wait_status("delivered")
    head = _git(t.repo, "rev-parse", "HEAD").strip()
    merge = won.has("run.delivered")[0]["data"]["merge"]
    c(merge["state"] == "merged" and "结果已合并到" in merge["note"] and branch in merge["note"],
      f"先交付的任务：交付说明结果已合并到分支 {branch}（{merge}）")
    merged = won.wait_event("run.merged", actor="janus")["data"]
    c(merged.get("branch") == branch and merged.get("commit") == head and _git(t.repo, "rev-parse", "HEAD^").strip() == start,
      f"交付时结果作为一个提交合并回 {branch}（快进，没有合并提交），记为 Janus 的 run.merged")
    c(read_file(f"{t.repo}/a.txt") == text and read_file(f"{t.repo}/draft.md") == "half done\n"
      and _git(t.repo, "branch", "--show-current").strip() == branch,
      "项目的文件夹里有了结果，用户没提交的 draft.md 原样保留，还在原来的分支上")
    c(kept(), "合并时用户改了没提交的 README.md 原样保留，没有留下 stash")
    c(not _git(t.repo, "branch", "--list", "janus/*").strip(), "不新建 janus/ 分支")
    ctx.ui(c, won.id, lambda r, s: r["status"] == "delivered" and r.get("branch") == branch and r.get("merged"),
           "应用显示结果已合并到哪个分支")

    # The other run changed the same file: its result conflicts with what the first brought back.
    told = lambda: [e for e in lost.has("user.message", actor="janus") if "a.txt" in e["data"].get("text", "")]
    c(told() and "git rebase" in told()[0]["data"]["text"] and lost.has("run.delivered")[0]["data"]["merge"]["state"] == "resolving"
      and "负责人正在处理" in lost.has("run.delivered")[0]["data"]["merge"]["note"],
      "后交付的任务冲突：Janus 把冲突的文件和解决步骤交给负责人，交付说明负责人在处理")
    c(read_file(f"{t.repo}/a.txt") == text and _git(t.repo, "status", "--porcelain", "--untracked-files=no").strip() == "M README.md"
      and not lost.has("run.merged"),
      "冲突时用户的分支不动，目录里没有半合并的状态，只有用户自己改的 README.md")
    c(kept(), "冲突时用户改了没提交的 README.md 也原样保留，没有留下 stash")
    wait(lambda: len(lost.has("run.delivered")) == 2, "负责人处理冲突的一轮结束后再次交付", 60)
    c(lost.has("run.delivered")[1]["data"]["merge"]["state"] == "conflict" and "负责人这一轮之后仍是这样" in lost.has("run.delivered")[1]["data"]["merge"]["note"] and len(told()) == 1,
      "负责人这一轮没解决时再次交付说明仍是这样，同一个冲突不再自动交给负责人")
    lost.wait_status("delivered")
    lost.act("message", member="lead", text="帮我合并进去 [merge]")
    wait(lambda: len(lost.has("run.delivered")) == 3, "负责人试过之后再次交付", 60)
    lost.wait_status("delivered")
    c("merge refused" in t.fake.calls() and not lost.has("run.merged") and _git(t.repo, "rev-parse", "HEAD").strip() == head,
      "用户要求合并时仍然冲突：git 拒绝，用户的分支不动，也不记成合并了")
    # The lead settles the conflict in the copy and merges it with git.
    copy = b if won is first else a
    _git(copy, "reset", "-q", "--soft", head)
    with open(f"{copy}/a.txt", "w") as f:
        f.write("T1\nT2\n")
    _git(copy, "commit", "-q", "-am", "both")
    lost.say("两边都留着，合并进去 [merge]")
    merged = lost.has("run.merged")[-1]["data"]
    c(merged["by"] == "lead" and merged["result"] == _git(t.repo, "rev-parse", "HEAD").strip() and read_file(f"{t.repo}/a.txt") == "T1\nT2\n",
      f"解决冲突后负责人用 git 合进 {branch}：Janus 认出来，记下是谁合的、哪个提交（{merged}）")
    c(kept(), "负责人用 git 合并时，用户改了没提交的 README.md 原样保留")

    before = _git(t.repo, "rev-parse", "HEAD").strip()
    won.say("合并了吗？")
    c(len(won.has("run.merged")) == 1 and _git(t.repo, "rev-parse", "HEAD").strip() == before, "结果已经在分支里时再问一次，不再记一次合并")
    # After the delivery the person asks the lead for more and for a commit: committed in the
    # worktree, it is delivered again, and that delivery brings the lead's commit to the branch.
    # The person already has the same more.md, not committed: it is no reason to stop.
    with open(f"{t.repo}/more.md", "w") as f:
        f.write("follow-up\n")
    won.act("message", member="lead", text="再补一份说明 [write more.md] 并提交 [commit]")
    wait(lambda: len(won.has("run.delivered")) == 2, "交付后负责人提交的改动再次交付", 60)
    won.wait_status("delivered")
    c(not _git(won_cwd, "status", "--porcelain").strip() and read_file(f"{t.repo}/more.md") == "follow-up\n"
      and _git(t.repo, "log", "-1", "--format=%s").strip() == "follow-up"
      and not _git(t.repo, "status", "--porcelain", "more.md").strip(),
      "交付后负责人按要求提交，再次交付时它的提交直接出现在用户的分支和目录里；用户目录里内容相同、没纳入版本的 more.md 不挡路")
    c(len(won.has("run.merged")) == 2, "第二次交付也记一条 run.merged")

    # Where the code came from and where it goes, as the server words it, beside the run's lists;
    # then the person sends the result to the run's own new branch instead.
    def place(run):
        g = ctx.api("GET", f"{ctx.at(run.id)}/view")["page"]["git"]
        return {"from": g["from"], "to": g["to"], "targets": [{"label": t["label"], "chosen": t["chosen"]} for t in g["targets"]]}
    served = place(won)
    c(f"从分支 {branch} 的 {start[:8]} 切出" in served["from"] and served["from"].startswith("在副本里改") and served["to"].startswith(f"结果已合并到 {branch}")
      and [t["chosen"] for t in served["targets"]] == [True, False],
      f"服务端写好来源和去向：{served['from']} · {served['to']}")
    ctx.ui(c, won.id, lambda r, s: r.get("git") == served, "右栏上方的来源和去向、合并目标的选项与服务端一致", pages=("talk",))
    own = f"janus/{won.id}"
    won.act("mergeTarget", branch=own)
    before = _git(t.repo, "rev-parse", "HEAD").strip()
    won.act("message", member="lead", text="再写一份 [write extra.md]")
    wait(lambda: len(won.has("run.merged")) == 3, "改了合并目标后的交付合并到新分支", 60)
    c(won.has("run.merged")[2]["data"]["branch"] == own and _git(t.repo, "rev-parse", "HEAD").strip() == before
      and not os.path.exists(f"{t.repo}/extra.md") and _git(t.repo, "show", f"{own}:extra.md"),
      f"选了新分支 {own}：结果放在新分支上，用户的 {branch} 和目录都没动")
    after = place(won)
    c(after["to"].startswith(f"结果在新分支 {own}") and [x["chosen"] for x in after["targets"]] == [False, True],
      f"去向改成新分支：{after['to']}")
    ctx.ui(c, won.id, lambda r, s: r.get("git") == after, "应用显示结果已放到新分支")

    # Outside git there is no worktree: the person is reminded of a run still working there.
    plain = ctx.team("plain", members=("m1",), script={"P1": ["slow"]})
    system.remove_tree(os.path.join(plain.repo, ".git"))
    run = plain.run("非 Git 目录上的任务")
    run.orchestrate(subtask("P1", plain.member("m1")))
    run.wait_event("attempt.started", subtask="P1")
    c(os.path.realpath(run.workdir()) == os.path.realpath(plain.repo), "非 Git 目录上的任务直接在目录里运行")
    c(not os.path.exists(os.path.join(plain.repo, ".git")) and not os.path.exists(os.path.join(ctx.home, "work", "goals", run.id)), "没有给它建 worktree，也没有把目录变成仓库")
    pre = plain.draft()
    c(len(pre["warnings"]) == 1 and "非 Git 目录上的任务" in pre["warnings"][0] and "不是 Git 仓库" in pre["place"]["line"],
      f"非 Git 目录上有任务在跑时，开始之前提醒（{pre['warnings']}）")
    run.act("cancel")
    wait(lambda: run.status() == "cancelled", "非 Git 目录上的任务取消", 30)


@scenario("file-names")
def file_names(ctx, c):
    """文件名是中文、带空格、引号或换行（系统允许的话）：子任务改了自己负责的文件不会被说成没改，交付、改动页和输入框的 @ 菜单里都是原名，你没提交的改动照样保留"""
    odd = {"T1": "预算.py", "T2": "新 增.md", **dict(zip(("T3", "T4"), system.ODD_NAMES))}
    t = ctx.team("file-names", members=("m1", "m2"), script={id_: [f"write:{name}"] for id_, name in odd.items()},
                 files={"README.md": "names\n", "预算.py": "".join(f"x{i} = {i}\n" for i in range(9))})
    run = t.run("改预算，再写三份说明")
    # The person edits the same file's first line meanwhile, and does not commit it.
    text = read_file(f"{t.repo}/预算.py")
    with open(f"{t.repo}/预算.py", "w") as f:
        f.write(text.replace("x0 = 0", "x0 = 100"))
    run.orchestrate(*[subtask(id_, t.member("m1" if i % 2 else "m2"), owns=[name]) for i, (id_, name) in enumerate(odd.items())])
    done = {id_: run.wait_event("subtask.succeeded", subtask=id_)["data"] for id_ in odd}
    c(all(d["traceGaps"] == [] for d in done.values()), f"每个子任务都改了自己负责的文件，没有对不上的提醒（{[d['traceGaps'] for d in done.values()]}）")
    listed = [r["completion"] for r in ctx.api("GET", f"/api/runs/{run.id}/suggest?key=subtask:T1&draft={quote('@预')}")["rows"]]
    c(len(listed) == 1 and "预算.py" in listed[0], f"输入框的 @ 菜单找得到中文名的文件（{listed}）")
    board = run.read_board(lambda b: all(f"[完成] {id_}" in b for id_ in odd))
    c("没有改动" not in board, "负责人读到的看板上没有「这些文件没有改动」")
    d = run.finish("都写好了")["data"]
    c(d["changed"] == sorted(odd.values()), f"交付记录列的是原名：{d['changed']}")
    c(d["merge"]["state"] == "merged" and read_file(f"{t.repo}/预算.py") == text.replace("x0 = 0", "x0 = 100") + "T1\n",
      f"结果合并回来，你没提交的那一行还在（{d['merge']['note']}）")
    saved = [e["data"]["path"] for e in run.has("output.created") if e["data"]["kind"] == "run_changes"][-1]
    files = ctx.api("GET", f"/api/runs/{run.id}/diff?path={quote(saved)}")["files"]
    c(sorted((f["path"], f["untracked"]) for f in files) == sorted((name, id_ != "T1") for id_, name in odd.items()),
      f"改动页每个文件只列一次，都是原名（{[f['path'] for f in files]}）")
    ctx.ui(c, run.id, lambda r, s: (r.get("review") or {}).get("changed") == d["changed"], "交付卡片列的文件和服务端一致，都是原名", pages=("talk",))
