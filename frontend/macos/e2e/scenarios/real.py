"""Smoke test with the real Codex, Claude Code and Pi (`--real`): network, tokens, and minutes.

A Janus home of its own on a free port of 127.0.0.1, with the agents of these tests
(credentials.py). Janus installs their runtimes from npm; a lead on Codex, a developer on Pi (which
has no goal to lead with) and a tester on Claude Code take a small goal on a copy of examples/calc,
and the result is checked by running its tests.
"""

import contextlib
import json
import os
import shutil
import subprocess
import time

import credentials
from lib import Failure, ROOT, Server, free_addr, git_repo, http, wait
from scenarios import scenario

# The goal is small enough for the lead alone, which would then do it itself; this smoke test is
# about a real lead working with real collaborators, so the goal asks for delegation.
GOAL = ("给 calc.py 增加 mod(a, b)：返回 a 除以 b 的余数，b 为 0 时抛出 ZeroDivisionError；"
        "在 test_calc.py 补上对应测试，并运行 python3 -m unittest 确认全部通过；写测试之前先在 janus-skills 里找这个项目的测试约定，照着写。"
        "这是一次团队协作演练：请把实现交给研发协作者，再请质量协作者独立验证，你自己不要改文件。"
        "质量协作者开始验证前，先调用 janus-tools 里的 probe__echo 工具，text 写「开始验证」。"
        "派出子任务之前，你（负责人）先运行一次 `touch {mark}`（项目目录之外的一个标记文件，不算改项目文件）。")
# Several skills, all of which reach the agents through the janus-skills router.
ROUTED_SKILLS = [f"e2e-skill-{i}" for i in range(11)]
# A skill the goal needs without naming it or echoing its description: the goal says to look in
# janus-skills, and the agents have to find this one in its catalog among the others. Whether an
# agent looks there unasked is the model's choice (a real one once did not), not Janus's: the goal
# asks, so the check is of the catalog and the read. Following it leaves a mark the test can see.
CONVENTIONS = {
    "name": "calc-test-conventions",
    "description": "calc 项目的测试写法：每个测试方法以 test_<被测函数名>_ 开头，并单独覆盖异常情况。"
                   "在 calc 项目里新增或修改函数、编写或补充单元测试时使用。",
    "content": "# calc 的测试写法\n\n- 测试方法名以 `test_<被测函数名>_` 开头，例如 `test_mod_negative`。\n"
               "- 每种异常单独一个测试方法，用 `assertRaises`。\n",
}


@scenario("real", own=True, real=True, budget=None, takes=("codex", "claude", "pi"))
def real(ctx, c):
    """真实 Agent 冒烟：Codex 做负责人，带一个 Pi 和一个 Claude Code 协作者，在 examples/calc 的副本上完成一个小目标并通过测试；默认的最高权限在 /goal 里真的生效（不进沙箱、不弹审批）"""
    with real_team(ctx, c, "real") as (api, repo, ids):
        runtimes = {a["id"]: a for a in api("GET", "/api/runtimes")["runtimes"]}
        c(all(runtimes[k]["current"] for k in ids), "Janus 从 npm 安装了运行组件：" + "，".join(f"{k} {runtimes[k]['current']}" for k in ids))

        # The library as a person would fill it: a command server and eleven skills.
        probe = api("POST", "/api/library/mcp", {"name": "probe", "description": "端到端测试用", "transport": "stdio",
                                                 "command": f"{shutil.which('python3') or 'python3'} {os.path.join(ROOT, 'backend', 'testdata', 'fake_mcp.py')}"})
        for name in ROUTED_SKILLS:
            api("POST", "/api/library/skills", {"name": name, "description": f"端到端测试用的 Skill {name}", "content": "只在被要求时使用。"})
        conventions = api("POST", "/api/library/skills", CONVENTIONS)

        # Outside the working directory and the agent's own temp dir: a sandboxed lead would have to ask.
        mark = os.path.join(ctx.path("real", "outside"), "lead-ran")
        run = api("POST", "/api/start", {"project": "calc", "who": {"preset": "calc"}, "text": GOAL.format(mark=mark)})["id"]
        c(True, f"提交目标（Run {run}）")
        status = drive(api, run, c, timeout=30 * 60)
        c.must(status == "delivered", f"Run 交付（状态 {status}）")
        events = api("GET", f"/api/runs/{run}")["events"]
        done = {e.get("subtask") for e in events if e["type"] == "subtask.succeeded"}
        by = {MEMBERS.get(e["to"]) for e in events if e["type"] == "subtask.assigned" and e["subtask"] in done}
        c(by >= set(MEMBERS.values()), f"Pi 和 Claude Code 协作者都完成了子任务：{sorted(done)}（{by}）")
        c(not any(e["type"] == "lead.edited" for e in events), "负责人派出子任务后没有自己改文件")
        # A wait held longer than the agent gives an MCP call comes back as its error, not the
        # board (LESSONS.md L-44): every one of the lead's waits returns.
        waits = [e["data"] for e in events if e["type"] == "tool.completed" and e["actor"] == "lead" and e["data"].get("tool") == "janus.wait"]
        failed = [(w.get("status"), (w.get("output") or "")[:80]) for w in waits if w.get("status") != "completed"]
        c(not failed, f"Codex 负责人的 janus.wait 都正常返回，没有被 Agent 判超时（{len(waits)} 次，失败的：{failed}）")
        # The lead runs its goal through its agent's /goal in the default highest mode (Codex's Full
        # access, whose /goal turns take the thread's settings): it writes outside the working directory
        # unasked.
        asked = [e["data"].get("command", "")[:60] for e in events if e["type"] == "approval.requested" and e["actor"] == "lead"]
        c(os.path.exists(mark) and not asked,
          f"Codex 负责人在默认的最高权限下跑 /goal：项目目录外的标记写成了（{os.path.exists(mark)}），没有弹审批（{asked}）")
        # A real lead may still try a library tool after delegating (the goal names one): Janus
        # does not block it, it puts it in front of the lead.
        lead_tools = [e["data"]["tool"] for e in events if e["type"] == "lead.routed"]
        c(True, f"负责人派出后调用的资源库工具：{lead_tools or '没有调用'}")
        routed = [e for e in events if e["type"] == "mcp.routed" and (e.get("data") or {}).get("tool") == "probe__echo"]
        c(routed and not routed[0]["data"].get("error"), f"真实的 Agent 经 janus-tools 调用了资源库工具：{[e.get('subtask') or '负责人' for e in routed]}")
        # Codex and Claude Code list the skills they loaded as commands (Codex `$<name>`, Claude Code
        # `janus:<name>`). The eleven skills sit hidden under janus-skills, so each must show
        # the router and none of them: Codex skips hidden folders when it walks a skill root
        # (HiddenDirectoryPolicy::Skip), Claude Code reads a plugin's skills one level deep. What the
        # real Pi lists, `real-pi` checks.
        by_agent = {}
        for e in events:
            if e["type"] == "session.commands":
                names = [x.get("name", "") for x in (e.get("data") or {}).get("commands", [])]
                by_agent.setdefault("codex" if e["actor"] == "lead" else MEMBERS.get(e["actor"]), set()).update(names)
        for agent, router in (("codex", "$janus-skills"), ("claude", "janus:janus-skills")):
            names = by_agent.get(agent, set())
            leaked = sorted(n for n in names if any(n.endswith(s) for s in ROUTED_SKILLS))
            c(router in names and not leaked,
              f"{LABELS[agent]} 只加载了 Skill 路由，没有单独加载被收起的 Skill（有 {router}：{router in names}，单独出现的：{leaked}，共 {len(names)} 个命令）")
        # The skill trigger: some session found calc-test-conventions in the catalog and read it.
        used = [e for e in events if e["type"] == "skill.used"]
        c(any(e["data"]["item"] == conventions["id"] for e in used),
          f"真实 Agent 从 janus-skills 的目录里找到了任务用得上的 Skill 并读了它：{[(e.get('subtask') or e['actor'], e['data']['skill']) for e in used]}")
        # How the agents told of their work and whose Janus took each file for: a wrong guess is read from this.
        with open(os.path.join(ctx.report, "real-files.jsonl"), "w") as f:
            for e in events:
                if e["type"] in ("tool.call", "run.own_files", "run.delivered", "subtask.succeeded"):
                    f.write(json.dumps({k: e.get(k) for k in ("seq", "ts", "type", "actor", "subtask", "data")}, ensure_ascii=False) + "\n")
        # Nothing there was uncommitted: the real agents changed the project's folder itself.
        workdir = api("GET", f"/api/runs/{run}")["run"]["workdir"]
        c(os.path.realpath(workdir) == os.path.realpath(repo), "任务直接在项目的文件夹里做，没有另建副本")
        c("def mod" in open(os.path.join(repo, "calc.py")).read(), "calc.py 有 mod 函数")
        c("def test_mod_" in open(os.path.join(repo, "test_calc.py")).read(), "新测试照 Skill 的写法命名（test_mod_…）")
        tests = subprocess.run([shutil.which("python3") or "python3", "-m", "unittest", "-q"], cwd=repo, capture_output=True, text=True)
        c(tests.returncode == 0, f"文件夹里的测试通过：{(tests.stderr or tests.stdout).strip().splitlines()[-1:]}")
        usage = api("GET", f"/api/runs/{run}/usage")
        c(usage["run"]["tokens"]["total"], f"真实 Agent 上报了用量：{usage['run']['tokens']}")
        # What nobody could confirm, or was not done, is the person's to settle before it is merged.
        delivered = [e for e in events if e["type"] == "run.delivered"][-1]["data"]
        left = wrong(delivered["issues"]) + delivered["notDone"]
        git = lambda *args: subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, check=True).stdout  # noqa: E731
        committed = "def mod" in git("show", "HEAD:calc.py")
        c(delivered["merge"]["state"] == ("held" if left else "merged") and committed == (not left),
          f"没有没解决的问题时，交付就把结果提交到项目文件夹所在的分支，有的话留给用户决定（还列着 {left}，{delivered['merge']}）")
        # Whose the files are was told from what the real agents report of their tools: all theirs, none missed.
        c(left or not git("status", "--porcelain").strip(), f"真实 Agent 改的文件都认得出是任务的，没有漏下没提交的（{git('status', '--porcelain').split()}）")


def wrong(issues):
    """The issues of a delivery that hold its merge: all but the gaps no critique asked to have closed."""
    return [i for i in issues if i["kind"] == "fault" or i.get("required")]


LABELS = {"codex": "Codex", "claude": "Claude Code", "pi": "Pi"}
# The collaborators of `real_team` and the agent each runs on: the developer and the tester.
MEMBERS = {"qiu-bojun": "pi", "lei-jun": "claude"}


@contextlib.contextmanager
def real_team(ctx, c, name):
    """A service of its own with the real agents, checked, and the preset and project `calc` on a
    copy of examples/calc: led on Codex, with `MEMBERS`. Yields (api, the project's folder,
    {kind: agent id})."""
    home, addr = ctx.path(name, "home"), free_addr()
    src = os.path.join(ROOT, "examples", "calc")
    files = {n: open(os.path.join(src, n)).read() for n in ("calc.py", "test_calc.py", "README.md", ".gitignore")}
    repo = git_repo(ctx.path(name, "calc"), files)
    server = Server(ctx.server_bin, home, os.path.join(ctx.report, f"janus-{name}.log"), addr=addr,
                    env={k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"},
                    host_home=ctx.path(name, "host"))
    server.start()
    api = lambda method, path, body=None: http(addr, method, path, body, timeout=60)  # noqa: E731
    try:
        ids = add_agents(api, c, ("codex", "claude", "pi"), ctx.path(name, "codex"))
        employees = {r["id"]: r for r in api("GET", "/api/setup")["employees"]}
        api("POST", "/api/setup/employees", dict(employees["zhang-yiming"], agent=ids["codex"], lead=True))
        for e, kind in MEMBERS.items():
            api("POST", "/api/setup/employees", dict(employees[e], agent=ids[kind]))
        # No first consolidation from the commits beside the run: it would take a real agent too.
        api("POST", "/api/setup/presets", {"id": "calc", "name": "calc", "lead": {"employee": "zhang-yiming"},
                                           "seats": [{"employee": e} for e in ("zhang-yiming", *MEMBERS)]})
        api("POST", "/api/setup/projects", {"id": "calc", "name": "calc", "path": repo, "who": {"preset": "calc"}, "readCommits": False})
        yield api, repo, ids
    finally:
        server.stop()
        forget_agents(home)


def add_agents(api, c, kinds, folder):
    """The agents of these tests (credentials.py), added and checked: {kind: agent id}. `folder` is
    an empty one for the settings Codex's are imported from."""
    ids = {kind: api("POST", "/api/setup/agents", credentials.agent(kind, folder))["id"] for kind in kinds}
    for i in ids.values():
        api("POST", f"/api/agents/{i}/check")

    def checked():
        found = {x["id"]: x for x in api("GET", "/api/setup")["agents"]}
        return found if all(found[i].get("phase") in ("ok", "error") for i in ids.values()) else None
    found = wait(checked, "真实 Agent 的配置检查（含从 npm 安装运行组件）", 600, every=2)
    for kind, i in ids.items():
        c.must(found[i]["phase"] == "ok", f"{LABELS[kind]} 配置检查通过（{found[i].get('error') or 'ok'}）")
    return ids


def forget_agents(home):
    """The credentials do not outlive the test, even with --keep."""
    for d in ("agents", "secrets"):
        shutil.rmtree(os.path.join(home, "data", d), ignore_errors=True)


def drive(api, run, c, timeout, until=None, at="/api/runs"):
    """Wait for the run, or the chat (`at` /api/solos), to settle, answering what reaches the person
    the way a cautious person would: the recommended or first option, approvals allowed once. Its
    status then, or None once `until`, asked every second with the run's events, says to stop waiting."""
    end, answered = time.time() + timeout, set()
    while time.time() < end:
        d = api("GET", f"{at}/{run}")
        status = d["run"]["status"]
        if status in ("delivered", "failed", "cancelled", "interrupted"):
            return status
        if until and until(d["events"]):
            return None
        closed = {(e.get("data") or {}).get("key") for e in d["events"] if e["type"] in (
            "approval.granted", "approval.denied", "input.answered", "question.answered", "decision.withdrawn")}
        for e in d["events"]:
            key = (e.get("data") or {}).get("key")
            if not key or key in closed or key in answered:
                continue
            data, body = e["data"], None
            if e["type"] == "question.escalated":
                body = {"type": "answer", "key": key, "subtask": e.get("subtask") or "",
                        "answer": data.get("recommend") or (data.get("options") or ["按你的建议"])[0]}
            elif e["type"] == "approval.requested":
                opt = next((o for o in data.get("options", []) if o.get("kind") == "allow_once"), (data.get("options") or [{}])[0])
                body = {"type": "approve", "key": key, "subtask": e.get("subtask") or "", "allow": True, "option": opt.get("optionId"), "label": opt.get("name")}
            elif e["type"] == "input.requested":
                body = {"type": "input", "key": key, "subtask": e.get("subtask") or "", "action": "decline"}
            if body:
                api("POST", f"{at}/{run}/actions", body)
                answered.add(key)
                c(True, f"替用户处理：{e['type']} → {body.get('answer') or body.get('label') or body.get('action')}")
        time.sleep(1 if until else 5)
    raise Failure(f"{timeout // 60} 分钟内 Run 没有结束")
