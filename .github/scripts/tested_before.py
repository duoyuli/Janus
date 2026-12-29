#!/usr/bin/env python3
"""Whether the workflow this runs in has already passed as a whole on the commit it runs on; then its jobs are left out (tested-before.yml).

    tested_before.py [--by-hand JOB] ...     (needs GH_TOKEN or a signed-in gh)

It answers `tested=true` in GITHUB_OUTPUT only on proof: a run of the same workflow that a push started on the same commit, that ended as a
success, and none of whose jobs was left out but those of `--by-hand`, which no push runs. So a run that was itself left out is no proof: its jobs
were skipped. Nor is a run started by hand, which may have been given other inputs. Anything else, GitHub not answering too, answers nothing, and the jobs run.

Only the first attempt of a push to main asks. A run by hand, a push to a win/ branch and "Re-run all jobs" are how someone has the tests run.
"""

import argparse
import json
import os
import subprocess
import sys

NOT_PASSED = {"failure": "失败", "cancelled": "取消", "timed_out": "超时"}


def ask(path):
    done = subprocess.run(["gh", "api", path], capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise OSError(done.stderr.strip() or "gh 出错")
    return json.loads(done.stdout)


def lacking(repo, run, by_hand):
    """Why `run` does not prove that everything passed; None when it does."""
    if run["status"] != "completed":
        return "还没跑完"
    if run["conclusion"] != "success":
        return NOT_PASSED.get(run["conclusion"], run["conclusion"])
    said = ask(f"repos/{repo}/actions/runs/{run['id']}/jobs?filter=latest&per_page=100")
    jobs = said["jobs"]
    if not jobs or said["total_count"] != len(jobs):
        return "任务没有列全"
    left = [job["name"] for job in jobs if job["conclusion"] != "success" and not (job["conclusion"] == "skipped" and job["name"] in by_hand)]
    return f"没有跑或没有通过：{'、'.join(left)}" if left else None


def proof(env, by_hand):
    """The run that proves it, or None, and why."""
    if (env["GITHUB_EVENT_NAME"], env["GITHUB_REF"]) != ("push", "refs/heads/main"):
        return None, "只有推送到 main 才看以前测过没有"
    if env["GITHUB_RUN_ATTEMPT"] != "1":
        return None, "这是手动重跑"
    repo, sha = env["GITHUB_REPOSITORY"], env["GITHUB_SHA"]
    # <owner>/<repo>/.github/workflows/<file>@<ref>, of the workflow that calls, not of the one called.
    workflow = env["GITHUB_WORKFLOW_REF"].split("@")[0].rsplit("/", 1)[1]
    runs = ask(f"repos/{repo}/actions/workflows/{workflow}/runs?head_sha={sha}&event=push&per_page=100")["workflow_runs"]
    why = []
    for run in runs:
        if str(run["id"]) == env["GITHUB_RUN_ID"] or (run["head_sha"], run["event"]) != (sha, "push"):
            continue
        without = lacking(repo, run, by_hand)
        if without is None:
            return run, f"提交 {sha} 已经由[这一次运行]({run['html_url']})（推送到 `{run['head_branch']}`）整套测过"
        why.append(f"[{run['id']}]({run['html_url']})（{without}）")
    return None, f"提交 {sha} 没有整套通过的记录" + (f"：{'、'.join(why)}" if why else "")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--by-hand", action="append", default=[])
    by_hand = parser.parse_args().by_hand
    try:
        run, why = proof(os.environ, by_hand)
    except (OSError, subprocess.SubprocessError, ValueError, LookupError, TypeError, AttributeError) as e:
        run, why = None, f"查不到以前测过没有（{type(e).__name__}：{e}）"
    said = f"**这次没有重跑测试**：{why}。要再跑一遍，点「Re-run all jobs」或手动运行这个工作流。" if run else f"照常跑：{why}。"
    print(said)
    for name, line in (("GITHUB_STEP_SUMMARY", said), ("GITHUB_OUTPUT", "tested=true" if run else "")):
        if line and os.environ.get(name):
            with open(os.environ[name], "a", encoding="utf-8") as f:
                f.write(line + "\n")


if __name__ == "__main__":
    sys.exit(main())
