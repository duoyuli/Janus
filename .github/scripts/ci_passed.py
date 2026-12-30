#!/usr/bin/env python3
"""Whether a workflow has passed on a commit: ci.yml, or windows-acceptance.yml with its report. What passed is not run again as it goes from a ci/
branch to main, nor when all that changed since is documents.

    ci_passed.py [--cache KEY]     in ci.yml (needs GH_TOKEN or a signed-in gh)

`covered` is the rule, for whoever asks. A run counts when it ran itself, all of it, and passed: one that was left out is green too, and counts for
nothing. A commit goes by its own runs first, and one that failed there is never made up for by another commit. Only when its own passed and were
left out does an earlier commit stand for it, one that differs from it in documents alone (`stands_for`).

Run in ci.yml, it answers in GITHUB_OUTPUT, for the first attempt of a push alone: `tested=true` when this very commit passed, `code=true` when that or
an earlier one says all but the documents, the rules and the scripts is right, and with it `cached=true` when main, which alone can fill the cache KEY,
need not. Whatever cannot be told, GitHub not answering too, is left unsaid, and what goes by it runs.
"""
# @project-doc docs/operations/20261101-ci_release.md#ci

import argparse
import io
import json
import os
import re
import subprocess
import sys
import urllib.parse
import zipfile
from dataclasses import dataclass

CI, ACCEPTANCE = "ci.yml", "windows-acceptance.yml"
# What starts a run that counts.
EVENTS = {CI: ("push",), ACCEPTANCE: ("push", "schedule", "workflow_dispatch")}
# The file of ACCEPTANCE that has its report; a run that was left out has none.
REPORT = "acceptance-windows"
# Only these: a program, a test or a script may read anything else.
DOCUMENT = re.compile(r"docs/.+\.md|CHANGELOG\.md")
FILE, NOTHING = "100644", "000000"

UNKNOWN = (OSError, subprocess.SubprocessError, ValueError, LookupError, TypeError, AttributeError, zipfile.BadZipFile)


@dataclass
class Covered:
    """What passed for a commit: the one that ran, itself or an earlier one, its run, and the report of ACCEPTANCE (None: ci.yml has none)."""
    commit: str
    url: str
    summary: dict | None = None


def get(path):
    done = subprocess.run(["gh", "api", path], capture_output=True, timeout=60)
    if done.returncode:
        raise OSError(done.stderr.decode("utf-8", "replace").strip() or "gh 出错")
    return done.stdout


def ask(path):
    return json.loads(get(path))


def git(at, *args):
    return subprocess.run(["git", "-C", str(at), *args], check=True, capture_output=True, encoding="utf-8", timeout=60).stdout


def documents_alone(old, new, repo="."):
    """Whether the two commits, compared whole, differ in documents alone; one that was added, removed or renamed is a document too, a link is not."""
    said = git(repo, "diff-tree", "-r", "-z", "--no-renames", old, new, "--").split("\0")
    for what, path in zip(said[::2], said[1::2]):
        before, after = what.removeprefix(":").split()[:2]
        if not DOCUMENT.fullmatch(path) or not {before, after} <= {FILE, NOTHING}:
            return False
    return True


def stands_for(commit, repo="."):
    """`commit`, and after it the commits before it, nearest first, that differ from it in documents alone: what is right of their code is of its."""
    found = []
    for one in git(repo, "rev-list", "--first-parent", "--max-count=100", commit, "--").split():
        if found and not documents_alone(one, found[0], repo):
            break
        found.append(one)
    return found


# ---- what a run says

def lacking(repo, run, workflow):
    """Why `run` is not one that ran and passed as a whole, None when it is; and its report."""
    if run["status"] != "completed":
        return "还没跑完", None
    if run["conclusion"] != "success":
        return f"没有通过：{run['conclusion']}", None
    if workflow == ACCEPTANCE:
        said = report(repo, run)
        return (None, said) if said else ("没有报告：它沿用了别的提交的结果，或者报告过期了", None)
    said = ask(f"repos/{repo}/actions/runs/{run['id']}/jobs?filter=latest&per_page=100")
    jobs = said["jobs"]
    if not jobs or said["total_count"] != len(jobs):
        raise ValueError(f"{run['html_url']} 的任务没有列全")
    left = [job["name"] for job in jobs if job["conclusion"] != "success"]
    return (f"没有跑：{'、'.join(left)}" if left else None), None


def report(repo, run):
    """The report in a green run of ACCEPTANCE; None when it left none."""
    there = [one for one in ask(f"repos/{repo}/actions/runs/{run['id']}/artifacts?name={REPORT}&per_page=100")["artifacts"] if one["name"] == REPORT and not one["expired"]]
    if not there:
        return None
    with zipfile.ZipFile(io.BytesIO(get(f"repos/{repo}/actions/artifacts/{max(one['id'] for one in there)}/zip"))) as z:
        said = json.loads(z.read("summary.json"))
    if (said["system"], said["commit"], said["passed"]) != ("windows", run["head_sha"], True):
        raise ValueError(f"{run['html_url']} 的报告和它自己对不上")
    return said


def missing(summary, needs):
    """What a report did not run of `needs` (`Plan.needs` in release_scope.py): names by kind."""
    return {kind: left for kind, names in needs.items() if (left := [name for name in names if name not in summary["ran"][kind]])}


def ran(repo, commit, workflow, mine=None):
    """The runs of `workflow` on the commit but `mine`, the last started first, each with what `lacking` says; as far as one that settles it: that
    passed as a whole, or that failed."""
    runs = ask(f"repos/{repo}/actions/workflows/{workflow}/runs?head_sha={commit}&per_page=100")["workflow_runs"]
    for run in sorted(runs, key=lambda run: run["run_started_at"], reverse=True):
        if run["head_sha"] == commit and run["event"] in EVENTS[workflow] and str(run["id"]) != mine:
            without, said = lacking(repo, run, workflow)
            yield run, without, said
            if without is None or run["conclusion"] in ("failure", "timed_out", "startup_failure"):
                return


def told(seen):
    why = "；".join(f"{run['html_url']} {without}" for run, without, _ in seen)
    return f"（{why}）" if why else ""


def covered(repo, commit, workflow=CI, at=".", mine=None):
    """(`Covered`, in words), or (None, why not). `at` is a repository with the commit and those before it. `mine` is the id of the run that asks,
    which has not ended: without it, `commit` has to have passed what it did run itself. Raises one of `UNKNOWN` when it cannot be told."""
    stand = stands_for(commit, at)
    for one in stand:
        seen = list(ran(repo, one, workflow, mine if one == commit else None))
        if seen and seen[-1][1] is None:
            run, _, said = seen[-1]
            itself = f"提交 {one} 由 {run['html_url']}（{run['head_branch']}）整套测过"
            return Covered(one, run["html_url"], said), itself if one == commit else f"{itself}，{commit} 和它只差文档"
        if one == commit and (not seen and not mine or any(run["conclusion"] != "success" for run, *_ in seen)):
            return None, f"提交 {commit} 自己没有通过" + (told(seen) or "：没有跑过")
        if seen and seen[-1][0]["conclusion"] in ("failure", "timed_out", "startup_failure"):
            return None, f"和它只差文档的 {one} 没有通过{told(seen)}"
    return None, f"提交 {commit} 没有整套通过的检查，和它只差文档的 {len(stand) - 1} 个祖先也没有"


# ---- for ci.yml

def cached(repo, key):
    """Whether main has a cache of exactly this key: GitHub answers with those that begin like it, too."""
    said = ask(f"repos/{repo}/actions/caches?ref=refs/heads/main&per_page=100&key={urllib.parse.quote(key, safe='')}")
    return any(one["key"] == key for one in said["actions_caches"])


def passed_before(env, workflow, at="."):
    """`covered`, for a run of `workflow` that begins: only the first attempt of a push may be left out, whoever asks for it otherwise gets it."""
    if (env.get("GITHUB_EVENT_NAME"), env.get("GITHUB_RUN_ATTEMPT")) != ("push", "1"):
        return None, "照常跑：只有推送后的第一次才看以前测过没有。"
    try:
        found, why = covered(env["GITHUB_REPOSITORY"], env["GITHUB_SHA"], workflow, at, env["GITHUB_RUN_ID"])
    except UNKNOWN as e:
        return None, f"照常跑：查不到以前测过没有（{type(e).__name__}：{e}）。"
    return found, f"**这次不重跑**：{why}。要再跑一遍，点「Re-run all jobs」。" if found else f"照常跑：{why}。"


def answers(env, key):
    """What to say in GITHUB_OUTPUT, and why."""
    found, why = passed_before(env, CI)
    if not found:
        return [], why
    said = ["code=true"]
    if found.commit == env["GITHUB_SHA"]:
        said.insert(0, "tested=true")
    else:
        why = f"只查文档、规则和脚本。{why}"
    try:
        if env.get("GITHUB_REF") != "refs/heads/main" or cached(env["GITHUB_REPOSITORY"], key):
            return [*said, "cached=true"], why
        return said, why + "只编译一次，把依赖存进缓存。"
    except UNKNOWN as e:
        return said, why + f"查不到缓存在不在（{type(e).__name__}），所以编译一次。"


def tell(why, said=()):
    """Print it, and put it where the workflow reads it."""
    print(why)
    for name, lines in (("GITHUB_STEP_SUMMARY", [why]), ("GITHUB_OUTPUT", said)):
        if lines and os.environ.get(name):
            with open(os.environ[name], "a", encoding="utf-8") as f:
                f.write("\n".join(lines) + "\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cache", required=True, metavar="KEY")
    said, why = answers(os.environ, parser.parse_args().cache)
    tell(why, said)


if __name__ == "__main__":
    sys.exit(main())
