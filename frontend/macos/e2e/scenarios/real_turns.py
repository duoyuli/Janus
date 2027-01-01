"""A turn of the real Claude Code and Codex as the app shows it (`--real`): what each reports of an edit, a command and
how it failed differs, and the page must read the same."""

import copy
import json
import os
import time

from app import drawn
from lib import git_repo
from scenarios import scenario
from scenarios.chats import _lead as lead
from scenarios.real import LABELS, add_agents, drive, forget_agents

LEDGER = "".join(f"ENTRY_{n} = {n}\n" for n in range(1, 41)) + "\n\ndef total():\n    return sum(v for k, v in globals().items() if k.startswith('ENTRY_')) - ENTRY_40\n"
# Prints for some seconds, in color as test runners do, and fails.
CHECK = """import sys, time
for n in range(1, 41):
    print(f"\\x1b[32mcase {n} ok\\x1b[0m", flush=True)
    time.sleep(0.2)
print("case 41 FAILED", flush=True)
sys.exit(3)
"""
ASK = "先读 ledger.py 和 notes.md。ledger.py 里 total 少算了最后一笔，改好。然后运行一次 `python3 check.py`，它会失败，不用管，也不要重跑。最后用一句话说结果。"


@scenario("real-turns", own=True, real=True, app=True, budget=None, takes=("claude", "codex"))
def real_turns(ctx, c):
    """真实的 Claude Code 和 Codex 读、改、跑一条会失败的命令：进行中展开，改动带行号，命令留着最后几行，失败写退出码；做完收成一行"""
    real = copy.copy(ctx)
    real.server_env = ctx.npm_env()
    with real.private("real-turns") as ctx:
        def api(method, path, body=None):
            return ctx.api(method, path, body, timeout=60)
        try:
            ids = add_agents(ctx, ctx.home, api, c, ("claude", "codex"), ctx.path("real-turns", "codex"))
            for kind in ids:
                turn(ctx, api, c, kind, ids[kind])
        finally:
            forget_agents(ctx.home)


def turn(ctx, api, c, kind, agent):
    repo = git_repo(ctx.path("real-turns", kind), {"ledger.py": LEDGER, "notes.md": "最后一笔也要算进去。\n", "check.py": CHECK})
    who, name, app = {"agent": agent}, LABELS[kind], ctx.app
    project = api("POST", "/api/setup/projects", {"name": kind, "path": repo, "who": who, "readCommits": False})["id"]
    chat = api("POST", "/api/start", {"who": who, "project": project, "text": ASK})["id"]
    app.do("size 1000x1000", "density summary", "appearance light", f"open solo:{chat}")
    seen, running = [], {}

    def over(events):
        nonlocal running
        st = app.do()
        head = next((r for r in reversed(lead(st)["rows"]) if r["kind"] == "head"), None)
        calls = lead(st)["calls"]
        if head and head["running"]:
            run = next((x for x in calls if "check.py" in x.get("what", "")), None)
            now = (head["open"], head["heading"], len(calls))
            if not seen or seen[-1] != now:
                seen.append(now)
                app.do(f"shot {kind}-turn-{len(seen)}")
            if run and "case 2" in (run["tail"] or "") and not running:
                running = {"open": head["open"], "tail": run["tail"], "cut": run["cut"]}
                app.do(f"shot {kind}-turn-command", "appearance dark", f"shot {kind}-turn-command-dark", "appearance light")
        return any(e["type"] == "member.status" and e["data"].get("status") == "waiting_for_input" and any(x["type"] == "user.message" for x in events) and e["seq"] > next(
            x["seq"] for x in events if x["type"] == "user.message") for e in events)

    status = drive(api, chat, c, 10 * 60, until=over, at="/api/solos")
    c.must(status is None, f"{name}：这一轮答完（{status or '等你说话'}）")
    events = api("GET", f"/api/solos/{chat}")["events"]
    view = api("GET", f"/api/solos/{chat}/view?session=member:lead&events=1&detail=1&lang=zh")
    with open(os.path.join(ctx.report, f"real-turns-{kind}.json"), "w", encoding="utf-8") as f:
        json.dump({"events": [e for e in events if e["type"].startswith(("tool.", "member."))], "view": {k: view[k] for k in ("lines", "diffs")}, "seen": seen, "running": running}, f, ensure_ascii=False, indent=1)
    # Nothing to open until the turn has something in it.
    c(any(n for _, _, n in seen) and all(o is True for o, _, n in seen if n), f"{name}：进行中一直展开（展开、小标题、调用数：{seen}）")
    c(running and "\x1b" not in running["tail"] and "```" not in running["tail"], f"{name}：命令跑着时看得到输出的最后几行（{running}）")
    changed = [x for ds in view["diffs"].values() for d in ds for x in d["lines"] if x["mark"] in "+-" and "return" in x["text"]]
    c(changed and all(x.get("line") == 44 for x in changed), f"{name}：改动带文件里的行号（{changed}）")
    st = app.until(lambda s: not (h := [r for r in lead(s)["rows"] if r["kind"] == "head"][-1])["running"] and h["open"] is False, f"{name}：做完收成一行", f"shot {kind}-over")
    head = [r for r in lead(st)["rows"] if r["kind"] == "head"][-1]
    st = app.until(lambda s: any("check.py" in x.get("what", "") for x in lead(s)["calls"]), f"{name}：点开这一轮", f"fold row:{head['id']} open")
    time.sleep(1)
    app.do(f"shot {kind}-opened", "appearance dark", f"shot {kind}-opened-dark", "appearance light")
    run = next(x for x in lead(st)["calls"] if "check.py" in x.get("what", ""))
    c((run["badge"] or "").endswith(" 3") and run["what"] == run["ran"] == "python3 check.py" and run["tail"].splitlines()[-1] == "case 41 FAILED" and "\x1b" not in run["tail"], f"{name}：失败写着退出码，输出留着最后几行（{run}）")
    c(any(x.get("what") == "ledger.py" for x in lead(st)["calls"]), f"{name}：改动写着文件名（{[x.get('what') for x in lead(st)['calls']]}）")
    c(drawn(app.picture(f"{kind}-over")) and drawn(app.picture(f"{kind}-opened")), f"{name}：做完的样子（{kind}-over.png、{kind}-opened.png）")
