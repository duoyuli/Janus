#!/usr/bin/env python3
"""Whether ci.yml, or ci-mac.yml, has already passed as a whole on a commit, so that what a ci/ branch tested is not tested again as it goes to main.

    ci_passed.py [--workflow FILE] [--cache KEY]     in the workflow asked about (needs GH_TOKEN or a signed-in gh)

`proof` is the rule, for whoever asks: a run that a push started on the very commit, that ended as a success, and every job of which ran and succeeded.
A run on main that was left out ends as a success too, but its jobs were skipped: it proves nothing. Nor does one of ci-mac.yml for which there was no Mac
(`NO_MAC`), though it is green.

Run in a workflow, it answers in GITHUB_OUTPUT, for the first attempt of a push to main alone: `tested=true` on proof, and with it `cached=true` when main has the
cache KEY, which only main can fill. Whatever cannot be told, GitHub not answering too, is left unsaid, and what goes by it runs.
"""
# @project-doc docs/operations/20261101-ci_release.md#ci

import argparse
import json
import os
import subprocess
import sys
import urllib.parse

CI, CI_MAC = "ci.yml", "ci-mac.yml"
# The job of ci-mac.yml that runs only when GitHub had no Mac, and what is said of a run it is in.
NO_MAC, NOT_ON_A_MAC = "No Mac was free", "没排到 Mac，没有测"

UNKNOWN = (OSError, subprocess.SubprocessError, ValueError, LookupError, TypeError, AttributeError)


def ask(path):
    done = subprocess.run(["gh", "api", path], capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise OSError(done.stderr.strip() or "gh 出错")
    return json.loads(done.stdout)


def lacking(repo, run):
    """Why `run` does not prove that everything passed; None when it does."""
    if run["status"] != "completed":
        return "还没跑完"
    if run["conclusion"] != "success":
        return f"没有通过：{run['conclusion']}"
    said = ask(f"repos/{repo}/actions/runs/{run['id']}/jobs?filter=latest&per_page=100")
    jobs = said["jobs"]
    if not jobs or said["total_count"] != len(jobs):
        return "任务没有列全"
    left = [job["name"] for job in jobs if job["conclusion"] != "success" and job["name"] != NO_MAC]
    if any((job["name"], job["conclusion"]) == (NO_MAC, "success") for job in jobs):
        return NOT_ON_A_MAC
    return f"没有跑：{'、'.join(left)}" if left else None


def looked_at(repo, commit, workflow):
    """The runs of `workflow` on the commit, each with what it lacks to prove that everything passed (None: nothing)."""
    runs = ask(f"repos/{repo}/actions/workflows/{workflow}/runs?head_sha={commit}&event=push&per_page=100")["workflow_runs"]
    return [(run, lacking(repo, run)) for run in runs if (run["head_sha"], run["event"]) == (commit, "push")]


def proof(repo, commit, workflow=CI):
    """The run that proves it, or None; and in words. Raises one of `UNKNOWN` when GitHub does not say."""
    seen = looked_at(repo, commit, workflow)
    for run, without in seen:
        if without is None:
            return run, f"提交 {commit} 已经由 {run['html_url']}（推送到 {run['head_branch']}）整套测过"
    why = "；".join(f"{run['html_url']} {without}" for run, without in seen)
    return None, f"提交 {commit} 没有整套通过的检查" + (f"（{why}）" if why else "")


def no_mac(repo, commit):
    """Whether all that keeps ci-mac.yml from having passed on the commit is that there was no Mac."""
    return {without for _, without in looked_at(repo, commit, CI_MAC)} == {NOT_ON_A_MAC}


def cached(repo, key):
    """Whether main has a cache of exactly this key: GitHub answers with those that begin like it, too."""
    said = ask(f"repos/{repo}/actions/caches?ref=refs/heads/main&per_page=100&key={urllib.parse.quote(key, safe='')}")
    return any(one["key"] == key for one in said["actions_caches"])


def answers(env, key, workflow=CI):
    """What to say in GITHUB_OUTPUT, and why."""
    if (env.get("GITHUB_EVENT_NAME"), env.get("GITHUB_REF"), env.get("GITHUB_RUN_ATTEMPT")) != ("push", "refs/heads/main", "1"):
        return [], "照常跑：只有第一次推送到 main 才看以前测过没有。"
    try:
        run, why = proof(env["GITHUB_REPOSITORY"], env["GITHUB_SHA"], workflow)
    except UNKNOWN as e:
        return [], f"照常跑：查不到以前测过没有（{type(e).__name__}：{e}）。"
    if not run:
        return [], f"照常跑：{why}。"
    why = f"**这次不重跑**：{why}。要再跑一遍，点「Re-run all jobs」。"
    try:
        if not key:
            return ["tested=true"], why
        if cached(env["GITHUB_REPOSITORY"], key):
            return ["tested=true", "cached=true"], why
        return ["tested=true"], why + "只编译一次，把依赖存进缓存。"
    except UNKNOWN as e:
        return ["tested=true"], why + f"查不到缓存在不在（{type(e).__name__}），所以编译一次。"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cache", default="", metavar="KEY")
    parser.add_argument("--workflow", default=CI, choices=(CI, CI_MAC))
    args = parser.parse_args()
    said, why = answers(os.environ, args.cache, args.workflow)
    print(why)
    for name, lines in (("GITHUB_STEP_SUMMARY", [why]), ("GITHUB_OUTPUT", said)):
        if lines and os.environ.get(name):
            with open(os.environ[name], "a", encoding="utf-8") as f:
                f.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    sys.exit(main())
