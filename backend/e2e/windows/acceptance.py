#!/usr/bin/env python3
"""The acceptance on Windows, on GitHub's machines (windows-acceptance.yml): what release_scope.py has a release run, shared out over machines side by side,
each with a desktop of its own, and one report of it all.

    acceptance.py plan      whether it ran before, else who runs what (needs GH_TOKEN)
    acceptance.py run       what $MACHINE says, on that machine; leaves $RUNNER_TEMP/out/piece.json beside the reports and pictures
    acceptance.py report    of the pieces in pieces/, held against $NEEDS: summary.json, which marks a commit as tested

What is run is not written here or in the workflow. A piece that did not come is a failure.
"""
# @project-doc docs/operations/20261227-windows.md#acceptance

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path[:0] = [str(HERE), str(HERE.parent), str(ROOT / ".github" / "scripts")]

import ci_passed  # noqa: E402
import installing  # noqa: E402
import release_scope  # noqa: E402
import reports  # noqa: E402

PY, DEBUG, DIST = sys.executable, ROOT / "backend" / "target" / "debug", ROOT / "dist"
# Not in the repository: the scenarios work beside their report, and some in a folder that is to be in none.
OUT = Path(os.environ.get("RUNNER_TEMP") or tempfile.gettempdir(), "out")
# How many scenarios a machine takes: some five minutes of those with windows, which mostly run one by one, and of the others, which run side by side.
EACH = {"window": 9, "scenarios": 27}
TITLES = {"start": "启动服务，核对别的账户读不到数据", "scenarios": "不开界面的场景", "upgrade": "旧版本数据的升级", "window": "界面场景", "agents": "真实 Agent 接替身模型",
          "pack": "打安装包", "install": "安装、打开、更新、卸载"}


def shares(names, each):
    """`names` in as few parts as leave no more than `each` in one: every Nth, so that the long ones, which stand together, are spread."""
    parts = -(-len(names) // each)
    return [names[at::parts] for at in range(parts)]


def machines(scope):
    """Who runs what: the steps, in this order, and the scenarios of the one that has any. Packing and installing have machines of their own."""
    found = [{"name": f"window-{n}", "steps": ["window"], "only": names} for n, names in enumerate(shares(scope.window, EACH["window"]), 1)]
    found += [{"name": f"service-{n}", "steps": ["scenarios"], "only": names} for n, names in enumerate(shares(scope.service, EACH["scenarios"]), 1)]
    return [*found, {"name": "data", "steps": ["start", "upgrade"], "only": []}, {"name": "agents", "steps": ["agents"], "only": []}]


def commands(step, only):
    """What `step` is, run in the repository."""
    e2e = "backend/e2e"
    return {
        "start": lambda: [[PY, f"{e2e}/windows/start.py", str(DEBUG)], [PY, f"{e2e}/windows/other_account.py", str(DEBUG)]],
        "scenarios": lambda: [[PY, f"{e2e}/windows/run_scenarios.py", str(DEBUG), "--report", str(OUT / "scenarios"), "--jobs", "4", *(x for name in only for x in ("--only", name))]],
        "upgrade": lambda: [[PY, f"{e2e}/upgrade.py", "--packed", "backend/testdata/upgrade/v152.json"]],
        "window": lambda: [[PY, "frontend/windows/e2e/product.py", "--out", str(OUT / "window"), "--beside", "3", "--again", "--only", *only]],
        "agents": lambda: [[PY, f"{e2e}/windows/agents.py", str(DEBUG)]],
        "pack": lambda: installing.packing(PY, str(Path(os.environ["RUNNER_TEMP"], "keys")), str(DIST)),
        "install": lambda: installing.trying(PY, str(DIST), str(OUT)),
    }[step]()


def plan(env):
    """(what to say in GITHUB_OUTPUT, in words)."""
    commit, whole = env["GITHUB_SHA"], env["GITHUB_EVENT_NAME"] == "schedule" or env.get("WHOLE") == "true"
    scope = release_scope.plan(commit, whole)
    needs = scope.needs("windows")
    found, why = ci_passed.passed_before(env, ci_passed.ACCEPTANCE, ROOT)
    if found and (less := ci_passed.missing(found.summary, needs)):
        found, why = None, f"照常跑：{found.commit} 测过，但少跑了这次要跑的 {'、'.join(name for names in less.values() for name in names)}。"
    if found:
        return ["tested=true"], why
    return [f"machines={json.dumps(machines(scope))}", f"install={json.dumps(scope.install)}", f"needs={json.dumps(needs)}", f"whole={json.dumps(whole)}", f"began={int(time.time())}"], \
        f"{why}\n\n{release_scope.told(scope, 'windows')}"


def run(machine, call=subprocess.run):
    """Every step of `machine`, one that failed holding up none of the others; whether all passed."""
    env, steps = {**os.environ, "JANUS_SERVER_BUILT": str(DEBUG / "janus.exe"), "JANUS_APP_BUILT": str(ROOT / "frontend/windows/bin/app/Janus.exe")}, []
    if not set(machine["steps"]) & {"pack", "install"}:
        call([PY, "backend/e2e/windows/tests.py", "--only-prepare-python"], cwd=ROOT, check=True)
    for step in machine["steps"]:
        print(f"== {TITLES[step]}", flush=True)
        began, asked = time.monotonic(), commands(step, machine["only"])
        passed = all(call(argv, cwd=ROOT, env=env).returncode == 0 for argv in asked)
        steps.append({"id": step, "name": f"{TITLES[step]}（{machine['name']}）" if machine["only"] else TITLES[step], "command": " && ".join(" ".join(argv) for argv in asked),
                      "seconds": round(time.monotonic() - began, 1), "passed": passed})
    OUT.mkdir(exist_ok=True)
    (OUT / "piece.json").write_text(json.dumps({
        "steps": steps, "scenarios": reports.reported(OUT / "scenarios/report"), "window": reports.reported(OUT / "window"),
        "flaky": reports.flaky(OUT / "window")}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    return all(step["passed"] for step in steps)


def report(pieces, needs, env, at):
    """Writes the summary.json of the whole at `at`; whether all passed, and in words."""
    whole, steps = json.loads(env["WHOLE"]), [step for piece in pieces for step in piece["steps"]]
    ran = {"steps": sorted({step["id"] for step in steps}), **{kind: sorted({name for piece in pieces for name in piece[kind]}) for kind in ("scenarios", "window")}}
    flaky, known = {name: wrong for piece in pieces for name, wrong in piece["flaky"].items()}, reports.known(env["GITHUB_SHA"])
    less = ci_passed.missing({"ran": ran}, needs)
    passed = bool(steps) and all(step["passed"] for step in steps) and not less
    reports.write_json(at, env["GITHUB_SHA"], "Acceptance (Windows)", ["--all"] if whole else [], ran, [{key: step[key] for key in ("name", "command", "seconds", "passed")} for step in steps],
                           time.time() - int(env["BEGAN"]), passed, known, flaky, run=f"{env['GITHUB_SERVER_URL']}/{env['GITHUB_REPOSITORY']}/actions/runs/{env['GITHUB_RUN_ID']}")
    lines = [f"# Windows 验收：{'通过' if passed else '没有通过'}{'，全套' if whole else ''}", "", "| 步骤 | 结果 | 用时 |", "| --- | --- | --- |",
             *(f"| {step['name']} | {'通过' if step['passed'] else '没通过'} | {reports.lasted(step['seconds'])} |" for step in steps), ""]
    lines += [f"- **该跑的没有结果**：{'、'.join(names)}" for names in less.values()]
    lines += [f"- **偶发**，第一次没过、单独再跑才过：{name}：{'；'.join(wrong)}" for name, wrong in flaky.items()]
    lines += [f"- 还过不了、没算进结果：{one['name']}：{one['why']}" for one in known]
    return passed, "\n".join(lines)


def main(asked):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    env = os.environ
    if asked == ["plan"]:
        said, why = plan(env)
        ci_passed.tell(why, said)
        return 0
    if asked == ["run"]:
        return 0 if run(json.loads(env["MACHINE"])) else 1
    if asked == ["report"]:
        passed, words = report([json.loads(at.read_text(encoding="utf-8")) for at in sorted(Path("pieces").glob("*/piece.json"))], json.loads(env["NEEDS"]), env, Path("summary.json"))
        ci_passed.tell(words)
        return 0 if passed else 1
    sys.exit(__doc__)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
