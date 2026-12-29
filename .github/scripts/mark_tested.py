#!/usr/bin/env python3
"""`just mark-tested REPORT REPORT`: gives the commit checked out here the status `janus/tested`, the one thing a release asks for
(release-tested.sh), on the word of the reports of the tests that ran on it.

A report is the summary.json that `just e2e` (the Mac's) and `just e2e-windows run` leave and name at their end. It counts when all it ran passed, when that has
every scenario and step a release of this commit needs, worked out here again (backend/e2e/release_scope.py), and
when it was of this very commit, with nothing uncommitted beside it, and with the arguments a release asks for. There has to be one of every system in `SYSTEMS`. What
a report lists as not passing yet, which it does not count as failed, is printed for whoever marks. The commit has to be on GitHub
already, on any branch, and ci.yml has to have passed on it as a whole (ci_passed.py): the report of the Windows machine does not repeat what it checks.
So has ci-mac.yml, or GitHub had no Mac for it, which is said: the Mac's report has all of that in it. When GitHub does not say, nothing is marked,
and no argument leaves this out.
"""
# @project-doc docs/operations/20261228-release_flow.md#tested

import json
import os
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[2] / "backend" / "e2e")]

import ci_passed  # noqa: E402
import release_scope  # noqa: E402

REPO = os.environ.get("GITHUB_REPOSITORY") or "duoyuli/Janus"
# Whose tests a release needs, and the arguments they have to have run with: without the Mac's two the app is not the packed one and no
# real model answers. The run in the Windows machine has none to ask for.
SYSTEMS = {"mac": ("--packaged", "--real"), "windows": ()}


def run(*cmd):
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    return done.returncode, done.stdout.strip()


def lacking(system, args):
    """The arguments a release asks of the tests of `system` that a run with `args` went without."""
    return [arg for arg in SYSTEMS[system] if arg not in args]


# What a report calls the kinds of things it ran.
KINDS = {"steps": "步骤", "scenarios": "场景", "window": "界面场景"}


def checked(at, commit, scope):
    """The report in the file `at`; stops unless it says that all `scope` asks for ran on `commit`, and that all that ran passed."""
    try:
        said = json.loads(Path(at).read_text(encoding="utf-8"))
        system, tested, args, passed, steps = (said[key] for key in ("system", "commit", "args", "passed", "steps"))
        ran = {kind: set(said["ran"][kind]) for kind in (KINDS if system == "windows" else ("scenarios",))}
        # Only the Windows tests keep such a list; theirs has to be in the report, empty or not.
        for one in said["known"] if system == "windows" else ():
            one["name"], one["why"]
    except (OSError, ValueError, KeyError, TypeError):
        raise SystemExit(f"{at} 不是 just e2e 或 just e2e-windows 的报告") from None
    if system not in SYSTEMS:
        raise SystemExit(f"不认识的系统 {system}")
    if not tested:
        raise SystemExit("这份报告测的时候工作区有没提交的改动，或者中途换了提交，不能算数：提交后重新跑")
    if tested != commit:
        raise SystemExit(f"这份报告测的是 {tested}，不是检出的 {commit}")
    without = lacking(system, args)
    if without:
        raise SystemExit(f"{said['command']} 缺 {'、'.join(without)}，不能算数：发布前要带上 {' '.join(SYSTEMS[system])} 跑")
    failed = [step["name"] for step in steps if not step["passed"]]
    if passed is not True or failed or not steps:
        raise SystemExit(f"测试没有全部通过：{'、'.join(failed) or '没有结果'}")
    missing = [f"{KINDS[kind]} {'、'.join(left)}" for kind, names in scope.needs(system).items() if (left := [n for n in names if n not in ran[kind]])]
    if missing:
        raise SystemExit(f"{said['command']} 少跑了发版要跑的，不能算数：{'；'.join(missing)}。为什么要跑它们，运行 just e2e-scope 看")
    return said


def still_failing(said):
    """The lines that tell what the report `said` lists as not passing yet; none for a system that keeps no such list."""
    if "known" not in said:
        return []
    listed = said["known"]
    if not listed:
        return [f"{said['command']}：没有列为「还过不了」的测试或场景"]
    return [f"{said['command']}：{len(listed)} 项列为「还过不了」，没算进结果：",
            *(f"- {one['name']}：{one['why']}" + (f"（{'；'.join(one['checks'])}）" if one.get("checks") else "") for one in listed)]


def main(reports):
    if not reports or reports[0].startswith("-"):
        raise SystemExit("用法：just mark-tested <just e2e 的 summary.json> <just e2e-windows run 的 summary.json>")
    if run("git", "status", "--porcelain", "--untracked-files=all") != (0, ""):
        raise SystemExit("工作区有没提交的改动，不打标记")
    code, commit = run("git", "rev-parse", "HEAD")
    if code:
        raise SystemExit("这里不是 Git 仓库")
    # Of the repository it is run in, as the commit is.
    scope = release_scope.plan(commit, repo=".")
    said = [checked(at, commit, scope) for at in reports]
    for one in said:
        for line in still_failing(one):
            print(line)
    missing = [system for system in SYSTEMS if system not in [one["system"] for one in said]]
    if missing:
        raise SystemExit(f"还缺 {'、'.join(missing)} 的测试报告")
    if run("gh", "api", f"repos/{REPO}/commits/{commit}", "--jq", ".sha") != (0, commit):
        raise SystemExit(f"GitHub 上还没有提交 {commit}：先推送它所在的分支")
    try:
        run_, why = ci_passed.proof(REPO, commit)
        mac, mac_why = ci_passed.proof(REPO, commit, ci_passed.CI_MAC)
        no_mac = not mac and ci_passed.no_mac(REPO, commit)
    except ci_passed.UNKNOWN as e:
        raise SystemExit(f"查不到 CI 在 {commit} 上的结果，不打标记（{type(e).__name__}：{e}）。GitHub 恢复后再运行一次") from None
    if not run_:
        raise SystemExit(f"CI 没有在这个提交上整套通过，不打标记：{why}。等它跑完；红了就修好，换了提交要重新测")
    if not mac and not no_mac:
        raise SystemExit(f"CI 在 Mac 上没有通过，也不是没排到机器，不打标记：{mac_why}。等它跑完；红了就修好，换了提交要重新测")
    print(why)
    print("没排到 Mac：CI 没有在 Mac 上测过这个提交，只有本机的报告测过" if no_mac else f"Mac：{mac_why}")
    # GitHub takes 140 characters.
    what = "、".join(one["command"] for one in said)[:100] + " 通过"
    code, _ = run("gh", "api", "-X", "POST", f"repos/{REPO}/statuses/{commit}", "-f", "state=success", "-f", "context=janus/tested", "-f", f"description={what}")
    if code:
        raise SystemExit("GitHub 没有收下标记")
    print(f"已标记 {commit}：{what}")


if __name__ == "__main__":
    main(sys.argv[1:])
