"""A real liaison hands two pieces of work out from one sentence, checks what comes back and merges it
(`--real`): once on Claude Code, once on Codex, each on a copy of examples/calc. Both pieces
add to the ends of the same two files, so the one merged later has to catch up and resolve a conflict."""

import os
import shutil
import subprocess

from lib import ROOT, Server, free_addr, git_repo, http, wait
from scenarios import scenario
from scenarios.real import LABELS, add_agents, forget_agents

ASK = ("两件事，分别派给两个人同时做：一件给 calc.py 加 mod(a, b)，返回余数，b 为 0 时抛 ZeroDivisionError；"
       "另一件给 calc.py 加 power(a, b)，返回 a 的 b 次方。各自在 test_calc.py 末尾补上测试。做完核对好就合并，全部合并以后告诉我。")
MINUTES = 25


@scenario("real-hub-claude", own=True, real=True, budget=None, takes=("claude",))
def real_hub_claude(ctx, c):
    """真实接口人（Claude Code）：用户一句话派出两件，各在副本里做完、各自送回，接口人核对后合并；两件都加在同两个文件末尾，后合的由做它的人跟上再合；用户没提交的内容还在，合并后的测试通过，没有推送"""
    on(ctx, c, "claude")


@scenario("real-hub-codex", own=True, real=True, budget=None, takes=("codex",))
def real_hub_codex(ctx, c):
    """真实接口人（Codex）：同 real-hub-claude"""
    on(ctx, c, "codex")


def on(ctx, c, kind):
    """A service of its own with the agent `kind`, and `hand_out` on it."""
    name = f"real-hub-{kind}"
    home, addr = ctx.path(name, "home"), free_addr()
    server = Server(ctx.server_bin, home, os.path.join(ctx.report, f"janus-{name}.log"), addr=addr,
                    env={k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}, host_home=ctx.path(name, "host"))
    server.start()
    api = lambda method, path, body=None: http(addr, method, path, body, timeout=60)  # noqa: E731
    try:
        agent = add_agents(api, c, (kind,), ctx.path(name, "settings"))[kind]
        employees = {e["id"]: e for e in api("GET", "/api/setup")["employees"]}
        c(employees["liaison"]["canDispatch"], "预置的接口人开着「可以派活」")
        hand_out(ctx, api, c, employees, kind, agent)
    finally:
        server.stop()
        forget_agents(home)


def hand_out(ctx, api, c, employees, kind, agent):
    """`ASK` of a liaison on `agent`, whose two people are on it too, and what is on the branch in the end."""
    name = LABELS[kind]

    def person(base, label, **more):
        fields = {k: v for k, v in employees[base].items() if k in ("duty", "group", "prompt")}
        return api("POST", "/api/setup/employees", {**fields, "name": f"{label} {kind}", "agent": agent, **more})["id"]

    desk = person("liaison", "接口人", canDispatch=True)
    dev = person("qiu-bojun", "研发一")
    person("qiu-bojun", "研发二")
    src = os.path.join(ROOT, "examples", "calc")
    files = {n: open(os.path.join(src, n)).read() for n in ("calc.py", "test_calc.py", "README.md", ".gitignore")}
    repo = git_repo(ctx.path("real-hub", f"calc-{kind}"), files)
    pid = api("POST", "/api/setup/projects", {"name": f"calc-{kind}", "path": repo, "who": {"employee": dev}, "readCommits": False})["id"]
    with open(os.path.join(repo, "notes.md"), "w") as f:
        f.write("mine\n")

    def git(*args):
        return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, check=True).stdout

    start = git("rev-parse", "HEAD").strip()
    hub = api("POST", "/api/start", {"who": {"employee": desk}, "project": pid, "text": ASK})["id"]

    def events(id_):
        return api("GET", f"/api/solos/{id_}")["events"]

    def merged():
        code = git("show", "HEAD:calc.py")
        if "def mod" not in code or "def power" not in code:
            return False
        # The liaison is done talking: its last turn ended after the merge.
        last = [e for e in events(hub) if e["type"] in ("member.status", "user.message", "message.delivered", "session.prompt")][-1]
        return (last.get("data") or {}).get("note") == "turn_over"

    try:
        wait(merged, f"{name} 接口人把两件都合并并汇报", MINUTES * 60, every=5)
    finally:
        said = events(hub)
        with open(os.path.join(ctx.report, f"real-hub-{kind}.txt"), "w") as f:
            f.write("\n\n".join(f"[{e['type']}] {(e.get('data') or {}).get('text') or e['text']}" for e in said if e["type"] in ("user.message", "member.message", "work.dispatched", "work.stopped", "tool.call")))
    work = [e["data"]["id"] for e in said if e["type"] == "work.dispatched"]
    back = [e["data"]["handed"] for e in said if e["type"] == "user.message" and (e.get("data") or {}).get("handed")]
    c(len(work) == 2 and {h["id"] for h in back} == set(work), f"{name}：一句话派出两件，都送回来了（派出 {len(work)} 件，送回 {[h['why'] for h in back]}）")
    starts = [next(e["ts"] for e in events(i) if e["type"] == "session.prompt" and e["data"].get("via") != "system") for i in work]
    first_back = min(e["ts"] for e in said if (e.get("data") or {}).get("handed"))
    c(max(starts) < first_back, f"{name}：两件同时做，第一件送回之前都开始了")
    # What it waits for comes after its turn: it ends the turn that handed the work out.
    out = max(e["ts"] for e in said if e["type"] == "work.dispatched")
    rested = [e["ts"] for e in said if e["type"] == "member.status" and e["data"].get("note") == "turn_over" and e["ts"] > out]
    looked = [e for e in said if e["type"] == "tool.started" and "dispatched" in e["data"].get("tool", "") and out < e["ts"] < first_back]
    c(rested and rested[0] < first_back and len(looked) <= 1, f"{name}：派完就结束这一轮，没有在一轮里等结果（派完 {(rested[0] - out) // 1000} 秒后结束，期间查看 {len(looked)} 次）")
    c([e["actor"] for e in said if e["type"] == "user.message"].count("user") == 1, f"{name}：用户只说了一句话")
    c(git("log", "--merges", "--oneline", f"{start}..HEAD") == "" and "notes.md" in git("status", "--porcelain"),
      f"{name}：只做快进合并，用户没提交的内容还在（{git('log', '--oneline', f'{start}..HEAD').splitlines()}）")
    c([s for s in git("status", "--porcelain").splitlines() if "notes.md" not in s and "__pycache__" not in s] == [], f"{name}：接口人没有在用户的文件夹里留下别的改动")
    tests = subprocess.run([shutil.which("python3") or "python3", "-B", "-m", "unittest", "-q"], cwd=repo, capture_output=True, text=True)
    c(tests.returncode == 0, f"{name}：合并后的测试通过（{tests.stderr.strip().splitlines()[-3:]}）")
    def shown():
        # What a copy still has is looked at again when the lists are read, as the app does.
        api("GET", "/api/sidebar?lang=zh")
        return [i["state"]["text"] for i in api("GET", f"/api/solos/{hub}/view?lang=zh")["page"]["dispatched"]["items"]]

    c(wait(lambda: shown() == ["已合并", "已合并"], f"{name} 派出的两件都显示已合并", 60), f"{name}：接口人的页面上两件都是「已合并」")
    print(f"  {name} 接口人最后说：{[e['data']['text'] for e in said if e['type'] == 'member.message'][-1][:300]}")
