"""Windows 验收的报告：虚拟机（windows_vm/janus_tests.py）和 GitHub 的机器（acceptance.py）写同一种 `summary.json`，打测过的标记时读它。"""
# @project-doc docs/operations/20261227-windows.md#acceptance

import json
import subprocess
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def reported(at):
    """`at` 里的场景报告有哪些场景的结果，没有报告就是没有。"""
    try:
        return [r["name"] for r in json.loads(at.joinpath("report.json").read_text(encoding="utf-8"))["scenarios"]]
    except (OSError, ValueError):
        return []


def flaky(at):
    """第一次没过、单独再跑才过的界面场景：{名字: 第一次哪里没过}。"""
    try:
        return json.loads(at.joinpath("flaky.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def write_json(at, commit, command, args, ran, steps, seconds, passed, known, flaky, **more):
    """`summary.json`，和 `just e2e` 的一样，打测过的标记时读它；GitHub 上的验收写的也是它。`commit` 不能算数时是 None。"""
    at.write_text(json.dumps({"system": "windows", "commit": commit, "ran": ran, "args": args, "command": command, "seconds": round(seconds, 1), "passed": passed,
                              "steps": steps, "known": known, "flaky": sorted(flaky), **more}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def known(commit):
    """这个提交里写着还过不了的测试和场景：它们没有通过也不算红，所以要在报告里列出来。"""
    found = []
    for name, key in (("known_failures.toml", "tests"), ("known_scenarios.toml", "scenarios")):
        text = subprocess.run(["git", "-C", str(ROOT), "show", f"{commit}:backend/e2e/windows/{name}"], capture_output=True, text=True, check=True).stdout
        for group in tomllib.loads(text).get("group", []):
            listed = group[key]
            found += [{"name": one, "why": group["why"], **({"checks": listed[one]} if key == "scenarios" else {})} for one in listed]
    return found


def lasted(seconds):
    return f"{int(seconds) // 60} 分 {int(seconds) % 60} 秒"
