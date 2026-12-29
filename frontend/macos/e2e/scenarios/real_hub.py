"""A real liaison (`--real`), on Claude Code and on Codex, each on a copy of examples/calc. It hands two
pieces of work out from one sentence, checks what comes back and merges it: both add to the ends of the
same two files, so the one merged later has to catch up and resolve a conflict. And it picks who work goes
to by how big it is: an Agent for a small piece, the team for one that takes several people."""

import os
import shutil
import subprocess

from lib import ROOT, Server, free_addr, git_repo, http, wait
from scenarios import scenario
from scenarios.real import LABELS, add_agents, forget_agents

ASK = ("两件事，分别派出去同时做：一件给 calc.py 加 mod(a, b)，返回余数，b 为 0 时抛 ZeroDivisionError；"
       "另一件给 calc.py 加 power(a, b)，返回 a 的 b 次方。各自在 test_calc.py 末尾补上测试。做完核对好就合并，全部合并以后告诉我。")
MINUTES = 25

SMALL = "给 calc.py 加 mod(a, b)，返回余数，b 为 0 时抛 ZeroDivisionError，在 test_calc.py 末尾补上测试。直接派出去做，不用再问我。"
BIG = ("把这个项目做成一个能发布的命令行计算器。先定下表达式的语法和错误规则，后面几部分都照它做；再分头做解析器、求值器、命令行界面（交互模式和历史记录）"
       "和一份用户手册，几部分要对得上；最后找没参与写的人专门挑一遍错，改完再给我。范围就是这些，其余你定，直接派出去做，不用再问我。")


@scenario("real-hub-claude", own=True, real=True, budget=None, takes=("claude",))
def real_hub_claude(ctx, c):
    """真实接口人（Claude Code）：用户一句话派出两件，各在副本里做完、各自送回，接口人核对后合并；两件都加在同两个文件末尾，后合的由做它的人跟上再合；用户没提交的内容还在，合并后的测试通过，没有推送"""
    on(ctx, c, "claude")


@scenario("real-hub-codex", own=True, real=True, budget=None, takes=("codex",))
def real_hub_codex(ctx, c):
    """真实接口人（Codex）：同 real-hub-claude"""
    on(ctx, c, "codex")


@scenario("real-hub-size-claude", own=True, real=True, budget=None, takes=("claude",))
def real_hub_size_claude(ctx, c):
    """真实接口人（Claude Code）按大小选谁做：小活派给 Agent，要几个人分工、专门挑错的大活派给团队，都不派给数字员工"""
    on(ctx, c, "claude", by_size)


@scenario("real-hub-size-codex", own=True, real=True, budget=None, takes=("codex",))
def real_hub_size_codex(ctx, c):
    """真实接口人（Codex）按大小选谁做：同 real-hub-size-claude"""
    on(ctx, c, "codex", by_size)


def on(ctx, c, kind, what=None):
    """A service of its own with the agent `kind`, and `what` (`hand_out`) on it."""
    what = what or hand_out
    name = f"real-hub-{kind}" + ("-size" if what is by_size else "")
    home, addr = ctx.path(name, "home"), free_addr()
    server = Server(ctx.server_bin, home, os.path.join(ctx.report, f"janus-{name}.log"), addr=addr,
                    env={k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}, host_home=ctx.path(name, "host"))
    server.start()
    api = lambda method, path, body=None: http(addr, method, path, body, timeout=60)  # noqa: E731
    try:
        agent = add_agents(api, c, (kind,), ctx.path(name, "settings"))[kind]
        employees = {e["id"]: e for e in api("GET", "/api/setup")["employees"]}
        what(ctx, api, c, employees, kind, agent)
    finally:
        server.stop()
        forget_agents(home)


def team_of(api, employees, kind, agent):
    """接口人 on `agent`, and a team whose people are on it too: their ids."""
    def person(base, label, **more):
        fields = {k: v for k, v in employees[base].items() if k in ("duty", "group", "prompt")}
        return api("POST", "/api/setup/employees", {**fields, "name": f"{label} {kind}", "agent": agent, **more})["id"]

    desk = {k: v for k, v in employees["liaison"].items() if k != "seedUpdates"}
    desk = api("POST", "/api/setup/employees", {**desk, "agent": agent})["id"]
    lead = {"employee": person("zhang-yiming", "负责人", lead=True)}
    seats = [lead, *({"employee": person("qiu-bojun", x)} for x in ("研发一", "研发二"))]
    team = api("POST", "/api/setup/presets", {"id": "crew", "name": "研发小队", "lead": lead, "seats": seats})["id"]
    return desk, team


def calc(ctx, api, name, who):
    """A project of a copy of examples/calc: its repository and its id."""
    src = os.path.join(ROOT, "examples", "calc")
    files = {n: open(os.path.join(src, n)).read() for n in ("calc.py", "test_calc.py", "README.md", ".gitignore")}
    repo = git_repo(ctx.path("real-hub", name), files)
    return repo, api("POST", "/api/setup/projects", {"name": name, "path": repo, "who": who, "readCommits": False})["id"]


def by_size(ctx, api, c, employees, kind, agent):
    """`SMALL` and `BIG`, each to a liaison of its own: who each is handed to. The work is stopped then."""
    name = LABELS[kind]
    desk, team = team_of(api, employees, kind, agent)
    chats = {}
    for size, ask in (("small", SMALL), ("big", BIG)):
        _, pid = calc(ctx, api, f"calc-{size}-{kind}", {"employee": desk})
        chats[size] = api("POST", "/api/start", {"who": {"employee": desk}, "project": pid, "text": ask})["id"]

    def handed(size):
        """Every piece handed out once the turn that did it is over."""
        said = api("GET", f"/api/solos/{chats[size]}")["events"]
        out = [e for e in said if e["type"] == "work.dispatched"]
        over = [e for e in said if e["type"] == "member.status" and e["data"].get("note") == "turn_over" and out and e["ts"] > out[-1]["ts"]]
        return over and [e["data"]["owner"] for e in out]

    for size, want, who in (("small", "solo", "一个 Agent"), ("big", "run", "团队")):
        got = wait(lambda: handed(size), f"{name} 接口人派出{size}", MINUTES * 60, every=3)
        said = [e["text"] for e in api("GET", f"/api/solos/{chats[size]}")["events"] if e["type"] == "work.dispatched"]
        c(got == [want], f"{name}：{'小活' if size == 'small' else '大活'}派给{who}（{said}）")


def hand_out(ctx, api, c, employees, kind, agent):
    """`ASK` of a liaison on `agent`, and what is on the branch in the end."""
    name = LABELS[kind]
    desk, _ = team_of(api, employees, kind, agent)
    repo, pid = calc(ctx, api, f"calc-{kind}", {"employee": desk})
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
    c({e["data"]["owner"] for e in said if e["type"] == "work.dispatched"} == {"solo"}, f"{name}：两件都派给 Agent，没有动用团队")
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
