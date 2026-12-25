"""Smoke test with the real Codex and Claude Code (`--real`): network, tokens, and minutes.

A Janus home of its own on a free port of 127.0.0.1. The agents are a copy of the person's working setup:
the Codex and Claude Code agents of their Janus home (`--real-from`, ~/.janus) with the same
settings, so 「复制本机配置」 copies from the same source directories again, and secrets the API never
returns are copied file to file. Nothing in that home is changed. Janus installs the real ACP
runtimes from npm, a lead on the agent the person's own lead uses and Claude Code collaborators take a small goal on a copy of
examples/calc, and the result is checked by running its tests.
"""

import contextlib
import json
import os
import shutil
import sqlite3
import subprocess
import time

from lib import Failure, ROOT, Server, free_addr, git_repo, home_db, http, wait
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


@scenario("real", own=True, real=True, budget=None, app=False)
def real(ctx, c):
    """真实 Agent 冒烟：负责人用你本机负责人的 Agent（Codex 或 Claude Code），带 Claude Code 协作者，在 examples/calc 的副本上完成一个小目标并通过测试；默认的最高权限在 /goal 里真的生效（不进沙箱、不弹审批）"""
    with real_team(ctx, c, "real") as (api, repo, lead, label, ids):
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
        c(done, f"协作者完成了任务：{sorted(done)}")
        c(not any(e["type"] == "lead.edited" for e in events), "负责人派出子任务后没有自己改文件")
        # A wait held longer than the agent gives an MCP call comes back as its error, not the
        # board (LESSONS.md L-44): every one of the lead's waits returns.
        waits = [e["data"] for e in events if e["type"] == "tool.completed" and e["actor"] == "lead" and e["data"].get("tool") == "janus.wait"]
        failed = [(w.get("status"), (w.get("output") or "")[:80]) for w in waits if w.get("status") != "completed"]
        c(not failed, f"{label} 负责人的 janus.wait 都正常返回，没有被 Agent 判超时（{len(waits)} 次，失败的：{failed}）")
        # The lead runs its goal through its agent's /goal in the default highest mode (Codex's Full
        # access, whose /goal turns take the thread's settings; Claude Code's Bypass permissions):
        # it writes outside the working directory unasked.
        asked = [e["data"].get("command", "")[:60] for e in events if e["type"] == "approval.requested" and e["actor"] == "lead"]
        c(os.path.exists(mark) and not asked,
          f"{label} 负责人在默认的最高权限下跑 /goal：项目目录外的标记写成了（{os.path.exists(mark)}），没有弹审批（{asked}）")
        # A real lead may still try a library tool after delegating (the goal names one): Janus
        # does not block it, it puts it in front of the lead.
        lead_tools = [e["data"]["tool"] for e in events if e["type"] == "lead.routed"]
        c(True, f"负责人派出后调用的资源库工具：{lead_tools or '没有调用'}")
        routed = [e for e in events if e["type"] == "mcp.routed" and (e.get("data") or {}).get("tool") == "probe__echo"]
        c(routed and not routed[0]["data"].get("error"), f"真实的 Claude Code 经 janus-tools 调用了资源库工具：{[e.get('subtask') for e in routed]}")
        # Both agents list the skills they loaded as commands (Codex `$<name>`, Claude Code
        # `janus:<name>`). The eleven skills sit hidden under janus-skills, so each agent must show
        # the router and none of them: Codex skips hidden folders when it walks a skill root
        # (HiddenDirectoryPolicy::Skip), Claude Code reads a plugin's skills one level deep.
        by_agent = {}
        for e in events:
            if e["type"] == "session.commands":
                names = [x.get("name", "") for x in (e.get("data") or {}).get("commands", [])]
                by_agent.setdefault(lead if e.get("actor") == "lead" else "claude", set()).update(names)
        # Only the agents that ran a session here are checked: with a Claude Code lead, Codex runs none.
        for agent, router in (("codex", "$janus-skills"), ("claude", "janus:janus-skills")):
            if agent not in by_agent:
                continue
            names = by_agent[agent]
            leaked = sorted(n for n in names if any(n.endswith(s) for s in ROUTED_SKILLS))
            c(router in names and not leaked,
              f"{agent} 只加载了 Skill 路由，没有单独加载被收起的 Skill（有 {router}：{router in names}，单独出现的：{leaked}，共 {len(names)} 个命令）")
        # The skill trigger: some session found calc-test-conventions in the catalog and read it.
        used = [e for e in events if e["type"] == "skill.used"]
        c(any(e["data"]["item"] == conventions["id"] for e in used),
          f"真实 Agent 从 janus-skills 的目录里找到了任务用得上的 Skill 并读了它：{[(e.get('subtask') or e['actor'], e['data']['skill']) for e in used]}")
        worktree = api("GET", f"/api/runs/{run}")["run"]["workdir"]
        c("def mod" in open(os.path.join(worktree, "calc.py")).read(), "任务的 worktree 里 calc.py 有 mod 函数")
        c("def test_mod_" in open(os.path.join(worktree, "test_calc.py")).read(), "新测试照 Skill 的写法命名（test_mod_…）")
        tests = subprocess.run([shutil.which("python3") or "python3", "-m", "unittest", "-q"], cwd=worktree, capture_output=True, text=True)
        c(tests.returncode == 0, f"worktree 里的测试通过：{(tests.stderr or tests.stdout).strip().splitlines()[-1:]}")
        usage = api("GET", f"/api/runs/{run}/usage")
        c(usage["run"]["tokens"]["total"], f"真实 Agent 上报了用量：{usage['run']['tokens']}")
        # What nobody could confirm, or was not done, is the person's to settle before it is merged.
        delivered = [e for e in events if e["type"] == "run.delivered"][-1]["data"]
        left, merged = wrong(delivered["issues"]) + delivered["notDone"], "def mod" in open(os.path.join(repo, "calc.py")).read()
        c(delivered["merge"]["state"] == ("held" if left else "merged") and merged == (not left),
          f"没有没解决的问题时，交付就把结果合并回项目文件夹所在的分支，有的话留给用户决定（还列着 {left}，{delivered['merge']}）")


def wrong(issues):
    """The issues of a delivery that hold its merge: all but the gaps no critique asked to have closed."""
    return [i for i in issues if i["kind"] == "fault" or i.get("required")]


@contextlib.contextmanager
def real_team(ctx, c, name):
    """A service of its own with the person's real agents, checked, and the preset and project
    `calc` on a copy of examples/calc: led on the agent the person's own lead uses, with two
    Claude Code collaborators. Yields (api, the project's folder, the lead's kind, its name, {kind: agent id})."""
    home, addr = ctx.path(name, "home"), free_addr()
    src = os.path.join(ROOT, "examples", "calc")
    files = {n: open(os.path.join(src, n)).read() for n in ("calc.py", "test_calc.py", "README.md", ".gitignore")}
    repo = git_repo(ctx.path(name, "calc"), files)
    # Real agents work in the person's own environment (logins, keychain): the real home folder.
    server = Server(ctx.server_bin, home, os.path.join(ctx.report, f"janus-{name}.log"), addr=addr, env={"JANUS_NODE": ctx.node},
                    host_home=os.path.expanduser("~"))
    server.start()
    api = lambda method, path, body=None: http(addr, method, path, body, timeout=60)  # noqa: E731
    try:
        lead = _lead_kind(ctx.real_from)
        label = LABELS[lead]
        c(True, f"负责人用你本机负责人的 Agent：{label}")
        # Only the agents this run uses are copied and checked: Codex only when it leads.
        ids = _copy_agents(ctx.real_from, home, api, c, kinds=sorted({lead, "claude"}))
        def checked():
            cs = {x["id"]: x for x in api("GET", "/api/setup")["agents"]}
            return cs if all(cs[i].get("phase") in ("ok", "error") for i in ids.values()) else None
        cs = wait(checked, "真实 Agent 的配置检查（含从 npm 安装运行组件）", 600, every=2)
        for i in ids.values():
            c.must(cs[i]["phase"] == "ok", f"{i} 配置检查通过（{cs[i].get('error') or 'ok'}）")
        employees = {r["id"]: r for r in api("GET", "/api/setup")["employees"]}
        api("POST", "/api/setup/employees", dict(employees["zhang-yiming"], agent=ids[lead], lead=True))
        for e in ("qiu-bojun", "lei-jun"):
            api("POST", "/api/setup/employees", dict(employees[e], agent=ids["claude"]))
        # No first consolidation from the commits beside the run: it would take a real agent too.
        api("POST", "/api/setup/presets", {"id": "calc", "name": "calc", "lead": {"employee": "zhang-yiming"},
                                           "seats": [{"employee": "zhang-yiming"}, {"employee": "qiu-bojun"}, {"employee": "lei-jun"}]})
        api("POST", "/api/setup/projects", {"id": "calc", "name": "calc", "path": repo, "who": {"preset": "calc"}, "readCommits": False})
        yield api, repo, lead, label, ids
    finally:
        server.stop()
        # The copied credentials do not outlive the test, even with --keep.
        for d in (("data", "agents"), ("data", "secrets")):
            shutil.rmtree(os.path.join(home, *d), ignore_errors=True)


LABELS = {"codex": "Codex", "claude": "Claude Code"}

# What a check derives or records; everything else is the agent's own settings.
DERIVED = {"agentInfo", "base", "check", "checkStartedAt", "checkedAt", "createdAt", "elapsedMs", "env", "error", "errorLog",
           "importedEnv", "options", "reply", "status", "testStartedAt"}


def _lead_kind(src_home):
    """The kind of agent (codex or claude) the person's own lead runs on: the kind of the lead
    employee's agent in their Janus home. The home is the person's own, at whatever data version
    their Janus left it: before version 92 an agent keeps its kind as `base`, before version 86 an
    employee's record is of kind `role`, and before version 90 an agent is a `connection`, the kind
    of its record and the employee's field alike."""
    db = sqlite3.connect(f"file:{home_db(src_home)}?mode=ro", uri=True)
    try:
        configs = {(k, i): json.loads(d) for k, i, d in db.execute("SELECT kind, id, data FROM configs WHERE kind IN ('employee', 'role', 'agent', 'connection')")}
    finally:
        db.close()
    lead = next((r for (k, _), r in configs.items() if k in ("employee", "role") and r.get("lead")), None)
    bound = (lead or {}).get("agent", (lead or {}).get("connection", ""))
    agent = configs.get(("agent", bound)) or configs.get(("connection", bound)) or {}
    kind = agent.get("kind", agent.get("base"))
    if kind not in ("codex", "claude"):
        raise Failure(f"{src_home} 中找不到负责人用的 Codex 或 Claude Code Agent，先在 Janus 中设好负责人")
    return kind


def person_agents(home, kind):
    """The person's agents of `kind` in the Janus home `home`, the checked ones first. A home from
    before data version 90 keeps them as kind `connection`."""
    db_path = home_db(home)
    if not os.path.exists(db_path):
        raise Failure(f"{home} 中没有 Janus 数据，用 --real-from 指定一个配置好 Codex 和 Claude Code 的 Janus home")
    db = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        agents = [json.loads(d) for (d,) in db.execute("SELECT data FROM configs WHERE kind IN ('agent', 'connection') ORDER BY id")]
    finally:
        db.close()
    mine = sorted((x for x in agents if x.get("kind", x.get("base")) == kind), key=lambda x: x.get("status") != "ok")
    if not mine:
        raise Failure(f"{home} 中没有 {LABELS[kind]} 的 Agent，先在 Janus 中添加并通过配置检查")
    return mine


def agent_secrets(home, id_):
    """Where the Janus home `home` keeps the credentials of agent `id_`, or None: beside the agent's
    folders in one an older release laid out."""
    return next((p for p in (os.path.join(home, "data", "secrets", "agents", id_ + ".json"), os.path.join(home, "agents", id_, "secrets.json"))
                 if os.path.exists(p)), None)


def _copy_agents(src_home, home, api, c, kinds):
    """Copy the person's agents of `kinds` (codex, claude: a checked one of each) into the
    test home and start their checks. Returns {kind: agent id}."""
    ids = {}
    for kind, label in LABELS.items():
        if kind not in kinds:
            continue
        cfg = person_agents(src_home, kind)[0]
        secrets = agent_secrets(src_home, cfg["id"])
        if secrets:
            dest = os.path.join(home, "data", "secrets", "agents")
            os.makedirs(dest, mode=0o700, exist_ok=True)
            shutil.copyfile(secrets, os.path.join(dest, cfg["id"] + ".json"))
            os.chmod(os.path.join(dest, cfg["id"] + ".json"), 0o600)
        # The agent's type goes in as `kind`; a home before data version 92 stores it as `base` and the
        # path of its command as `bin`.
        body = {k: v for k, v in cfg.items() if k not in DERIVED} | {"kind": kind}
        if "bin" in body:
            body["commandPath"] = body.pop("bin")
        env = dict(cfg.get("env") or {})
        if kind == "claude" and cfg.get("auth") == "apikey" and secrets:
            # A source home not yet at data version 13 keeps Claude's key apart from the environment;
            # naming it makes the copied secrets.json provide it, as version 13 does.
            with open(secrets) as f:
                if json.load(f).get("apiKey"):
                    env.setdefault("ANTHROPIC_API_KEY", None)
        body["envText"] = "\n".join(k if v is None else f'{k}="{v}"' for k, v in env.items())
        api("POST", "/api/setup/agents", body)
        api("POST", f"/api/agents/{cfg['id']}/check")
        source = f"，复制自 {cfg.get('source') or '默认目录'}" if cfg.get("auth") == "import" else ""
        c(True, f"拷贝 {label} 的 Agent「{cfg['id']}」（{cfg.get('auth')}{source}）")
        ids[kind] = cfg["id"]
    return ids


def drive(api, run, c, timeout, until=None):
    """Wait for the run to settle, answering what reaches the person the way a cautious person
    would: the recommended or first option, approvals allowed once. Its status then, or None once
    `until`, asked every second with the run's events, says to stop waiting."""
    end, answered = time.time() + timeout, set()
    while time.time() < end:
        d = api("GET", f"/api/runs/{run}")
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
                api("POST", f"/api/runs/{run}/actions", body)
                answered.add(key)
                c(True, f"替用户处理：{e['type']} → {body.get('answer') or body.get('label') or body.get('action')}")
        time.sleep(1 if until else 5)
    raise Failure(f"{timeout // 60} 分钟内 Run 没有结束")
