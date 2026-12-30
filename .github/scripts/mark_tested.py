#!/usr/bin/env python3
"""`just mark-tested REPORT [REPORT]`: gives the commit checked out here the status `janus/tested`, the one thing a release asks for
(release-tested.sh), on the word of the reports of the tests that ran on it.

A report is the summary.json that `just e2e` leaves on the Mac and names at its end; that of Windows is looked for on GitHub, where every commit of main is
tried (windows-acceptance.yml), unless one of `just e2e-windows run` is given too. A report counts when all it ran passed, when that has every step and
scenario the commit needs, worked out here again (release_scope.py), when it was of this very commit, with nothing uncommitted beside it, and with the
arguments asked for. It also counts for a commit that differs from the one tested in documents alone (`stands_for` in ci_passed.py, the rule of the CI).
What a report lists as not passing yet, or as passing only when tried again, is printed for whoever marks.

The commit has to be on GitHub already, on any branch, and ci.yml has to have passed on it as a whole. When GitHub does not say, nothing is marked, and no
argument leaves this out.
"""
# @project-doc docs/operations/20261228-release_flow.md#tested

import datetime
import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[2] / "backend" / "e2e")]

import ci_passed  # noqa: E402
import release_scope  # noqa: E402

REPO = os.environ.get("GITHUB_REPOSITORY") or "duoyuli/Janus"
# Whose tests a release needs, and the arguments they have to have run with: without the Mac's two the app is not the packed one and no
# real model answers. Those of Windows have none to ask for.
SYSTEMS = {"mac": ("--packaged", "--real"), "windows": ()}


def run(*cmd):
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    return done.returncode, done.stdout.strip()


def lacking(system, args):
    """The arguments a release asks of the tests of `system` that a run with `args` went without."""
    return [arg for arg in SYSTEMS[system] if arg not in args]


# What a report calls the kinds of things it ran.
KINDS = {"steps": "步骤", "scenarios": "场景", "window": "界面场景"}


def read(at):
    try:
        return json.loads(Path(at).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        raise SystemExit(f"{at} 不是 just e2e 或 just e2e-windows 的报告") from None


def checked(said, at, commits, scope):
    """The report `said`, from `at`; stops unless it says that all `scope` asks for ran on one of `commits`, and that all that ran passed."""
    try:
        system, tested, args, passed, steps = (said[key] for key in ("system", "commit", "args", "passed", "steps"))
        for kind in KINDS if system == "windows" else ("steps", "scenarios"):
            set(said["ran"][kind])
        # Only the Windows tests keep such a list; theirs has to be in the report, empty or not.
        for one in said["known"] if system == "windows" else ():
            one["name"], one["why"]
        failed = [step["name"] for step in steps if not step["passed"]]
    except (KeyError, TypeError):
        raise SystemExit(f"{at} 不是 just e2e 或 just e2e-windows 的报告") from None
    if system not in SYSTEMS:
        raise SystemExit(f"不认识的系统 {system}")
    if not tested:
        raise SystemExit("这份报告测的时候工作区有没提交的改动，或者中途换了提交，不能算数：提交后重新跑")
    if tested not in commits:
        raise SystemExit(f"这份报告测的是 {tested}，不是检出的 {commits[0]}，两者之间也不只差文档")
    without = lacking(system, args)
    if without:
        raise SystemExit(f"{said['command']} 缺 {'、'.join(without)}，不能算数：验收要带上 {' '.join(SYSTEMS[system])} 跑")
    if passed is not True or failed or not steps:
        raise SystemExit(f"测试没有全部通过：{'、'.join(failed) or '没有结果'}")
    if short := ci_passed.missing(said, scope.needs(system)):
        raise SystemExit(f"{said['command']} 少跑了验收要跑的，不能算数：{'；'.join(f"{KINDS[kind]} {'、'.join(names)}" for kind, names in short.items())}。为什么要跑它们，运行 just e2e-scope 看")
    return said


def noted(said, commit):
    """The lines that tell what whoever marks should know of the report `said`."""
    lines = [] if said["commit"] == commit else [f"{said['command']}：测的是 {said['commit']}，到检出的提交只改了文档，沿用"]
    if flaky := said.get("flaky"):
        lines.append(f"{said['command']}：{len(flaky)} 个场景第一次没通过，单独重跑才通过：{'、'.join(flaky)}")
    if listed := said.get("known"):
        lines += [f"{said['command']}：{len(listed)} 项列为「还过不了」，没算进结果：",
                  *(f"- {one['name']}：{one['why']}" + (f"（{'；'.join(one['checks'])}）" if one.get("checks") else "") for one in listed)]
    elif "known" in said:
        lines.append(f"{said['command']}：没有列为「还过不了」的测试或场景")
    return lines


def last_whole_on_windows(said):
    """When everything last passed on Windows, in seconds since 1970, by GitHub's weekly run; None when it does not say. Now, when the report `said` is of everything."""
    if "--all" in said["args"]:
        return time.time()
    try:
        runs = ci_passed.ask(f"repos/{REPO}/actions/workflows/{ci_passed.ACCEPTANCE}/runs?event=schedule&status=success&per_page=1")["workflow_runs"]
        return datetime.datetime.fromisoformat(runs[0]["created_at"]).timestamp()
    except ci_passed.UNKNOWN:
        return None


def main(reports):
    if not reports or reports[0].startswith("-"):
        raise SystemExit("用法：just mark-tested <just e2e 的 summary.json> [<just e2e-windows run 的 summary.json>]")
    if run("git", "status", "--porcelain", "--untracked-files=all") != (0, ""):
        raise SystemExit("工作区有没提交的改动，不打标记")
    code, commit = run("git", "rev-parse", "HEAD")
    if code:
        raise SystemExit("这里不是 Git 仓库")
    # Of the repository it is run in, as the commit is.
    scope, commits = release_scope.plan(commit, repo="."), ci_passed.stands_for(commit)
    said = [checked(read(at), at, commits, scope) for at in reports]
    if "mac" not in [one["system"] for one in said]:
        raise SystemExit("还缺 mac 的测试报告：just e2e --packaged --real")
    if run("gh", "api", f"repos/{REPO}/commits/{commit}", "--jq", ".sha") != (0, commit):
        raise SystemExit(f"GitHub 上还没有提交 {commit}：先推送它所在的分支")
    try:
        ci, why = ci_passed.covered(REPO, commit)
        if not ci:
            raise SystemExit(f"CI 没有在这个提交上整套通过，不打标记：{why}。等它跑完；红了就修好，换了提交要重新测")
        print(why)
        if "windows" not in [one["system"] for one in said]:
            tried, why = ci_passed.covered(REPO, commit, ci_passed.ACCEPTANCE)
            if not tried:
                raise SystemExit(f"Windows 的验收没有在这个提交上通过，不打标记：{why}。等它跑完；GitHub 用不了时在本机跑 just e2e-windows run，把报告一起给")
            print(why)
            said.append(checked(tried.summary, tried.url, commits, scope))
    except ci_passed.UNKNOWN as e:
        raise SystemExit(f"查不到 GitHub 上 {commit} 的检查结果，不打标记（{type(e).__name__}：{e}）。GitHub 恢复后再运行一次") from None
    for one in said:
        for line in noted(one, commit):
            print(line)
    # The Mac's own note of it is on the Mac that ran it: this one.
    windows = next(one for one in said if one["system"] == "windows")
    for line in (release_scope.overdue("Mac", release_scope.last_whole(), release_scope.MAC_WHOLE),
                 release_scope.overdue("Windows", last_whole_on_windows(windows), "在 GitHub 上手动运行 Acceptance (Windows)，选全套")):
        if line:
            print(line)
    # GitHub takes 140 characters.
    what = "、".join(one["command"] + ("" if one["commit"] == commit else f"（{one['commit'][:7]}）") for one in said)[:100] + " 通过"
    code, _ = run("gh", "api", "-X", "POST", f"repos/{REPO}/statuses/{commit}", "-f", "state=success", "-f", "context=janus/tested", "-f", f"description={what}")
    if code:
        raise SystemExit("GitHub 没有收下标记")
    print(f"已标记 {commit}：{what}")


if __name__ == "__main__":
    main(sys.argv[1:])
