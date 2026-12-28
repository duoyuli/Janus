#!/usr/bin/env python3
"""The product's end-to-end scenarios on Windows, without the app (`frontend/macos/e2e/product.py --no-app`):
the real service, stand-in agents. Judged against the list of what does not hold there yet
(`known_scenarios.toml`), as `tests.py` does with the orchestrator's tests: the run is red when a check off the
list fails, when one on it holds, and when a scenario that was to run has no result or checked nothing.

Usage: python -X utf8 run_scenarios.py <folder with janus.exe> [--report FOLDER] [--only NAME ...] [--jobs N]
The machine's Python must have been made ready (`tests.py --only-prepare-python`).
"""
# @project-doc docs/operations/20261227-windows.md#scenarios

import argparse
import json
import os
import subprocess
import sys
import tempfile
import tomllib

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
PRODUCT = os.path.join(ROOT, "frontend", "macos", "e2e", "product.py")
KNOWN = os.path.join(HERE, "known_scenarios.toml")
# A run that is not over by then hangs.
LIMIT = 20 * 60


def read_known(text):
    """What is on the list: for each scenario, the words of the checks that do not hold in it; and the (scenario,
    words) of those that hold at times."""
    known, sometimes = {}, set()
    for group in tomllib.loads(text).get("group", []):
        if not group["why"].strip():
            raise ValueError(f"「{group['name']}」没有写原因")
        for scenario, words in group["scenarios"].items():
            if not words:
                raise ValueError(f"{scenario} 没有写哪几项不成立")
            known.setdefault(scenario, []).extend(words)
            if group.get("sometimes"):
                sometimes |= {(scenario, w) for w in words}
    return known, sometimes


def said(result):
    """What went wrong in a scenario of the report: its checks that failed, and what ended it early."""
    wrong = [c["what"] for c in result["checks"] if not c["ok"]]
    return wrong + ([result["error"].splitlines()[0]] if result["error"] else [])


def judge(results, chosen, known, sometimes=frozenset(), whole=True):
    """What makes the run red. `results` are the report's scenarios, `chosen` the names that were to run;
    with `whole`, those are all there are, so that a name on the list that is none of them is wrong."""
    ran = {r["name"]: r for r in results}
    new, holds = [], []
    for name, r in ran.items():
        wrong, listed = said(r), known.get(name, [])
        new += [f"{name}：{w}" for w in wrong if not any(words in w for words in listed)]
        holds += [f"{name}：{words}" for words in listed
                  if (name, words) not in sometimes and not any(words in w for w in wrong)]
    return {
        "没在清单里的检查没通过：修好它，或者查明原因后写进清单": new,
        "清单里的检查已经成立：从清单里去掉": holds,
        "该跑的场景没有结果": sorted(set(chosen) - set(ran)),
        "一项也没有检查的场景": sorted(n for n, r in ran.items() if not r["checks"] and not r["error"]),
        "清单里的名字对不上任何要跑的场景": sorted(set(known) - set(chosen)) if whole else [],
    }


def chosen_scenarios(only):
    """The scenarios product.py runs on Windows without the app, as it chooses them."""
    sys.path[:0] = [os.path.dirname(PRODUCT), os.path.join(ROOT, "backend", "e2e")]
    import product
    names = set(only) | {s.needs for s in product.SCENARIOS if s.name in only and s.needs}
    return [s.name for s in product.SCENARIOS if not s.real and product.runs_here(s, no_app=True) and (not only or s.name in names)]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("folder", help="where janus.exe is")
    ap.add_argument("--report", help="put the report and the logs in this folder, which must be new or empty")
    ap.add_argument("--only", action="append", default=[], help="run this scenario (repeatable)")
    ap.add_argument("--jobs", default="6", help="scenarios at once")
    args = ap.parse_args()
    with open(KNOWN, encoding="utf-8") as f:
        known, sometimes = read_known(f.read())
    chosen = chosen_scenarios(args.only)
    # Never where an earlier run wrote: its report would pass for this one's.
    tmp = os.path.abspath(args.report or tempfile.mkdtemp(prefix="janus-e2e-"))
    if os.path.isdir(tmp) and os.listdir(tmp):
        sys.exit(f"{tmp} 不是空的：里面的旧报告会被当成这一次的")
    env = {**os.environ, "JANUS_SERVER_BUILT": os.path.join(os.path.abspath(args.folder), "janus.exe"), "JANUS_E2E_SCRATCH": tmp}
    run = [sys.executable, "-X", "utf8", PRODUCT, "--no-app", "--jobs", args.jobs, *(x for n in args.only for x in ("--only", n))]
    try:
        code = subprocess.run(run, env=env, timeout=LIMIT).returncode
    except subprocess.TimeoutExpired:
        code = f"{LIMIT} 秒没有结束"
    try:
        with open(os.path.join(tmp, "report", "report.json"), encoding="utf-8") as f:
            results = json.load(f)["scenarios"]
    except (OSError, ValueError) as e:
        sys.exit(f"✗ 没有报告，不能算通过（product.py：{code}）：{e}")
    red = {what: names for what, names in judge(results, chosen, known, sometimes, not args.only).items() if names}
    listed = [r["name"] for r in results if said(r) and r["name"] in known]
    passed = [r for r in results if not said(r)]
    # product.py fails with any scenario, those on the list too: only its being red with none is news.
    if code != 0 and len(passed) == len(results):
        red["product.py 没有正常结束"] = [str(code)]
    summary = [f"场景：通过 {len(passed)}，部分还过不了 {len(listed)}，检查 {sum(len(r['checks']) for r in results)} 项"]
    for what, names in red.items():
        summary += ["", f"**{what}**", "", *(f"- {n}" for n in names)]
    print("\n" + "\n".join(summary))
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("\n".join(summary) + "\n")
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main())
