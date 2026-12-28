"""Signing Agents in to their makers' accounts from the app.
Every sign-in is the stand-in's (backend/testdata/fake_login.py): no browser opens, no maker's program or
service is reached, and macOS's program for the keychain is a stand-in too, first on the server's PATH."""

import os
import re
import sqlite3
import sys

import system
from app import drawn
from lib import FAKE_AGENT, Fake, stand_in_antigravity, wait
from scenarios import scenario

sys.path.append(os.path.dirname(FAKE_AGENT))
from fake_login import SECRETS  # noqa: E402

# kind: (auth, what the app calls the account, the arguments the maker's program gets, where its page begins)
ACCOUNTS = {
    "codex": ("chatgpt", "ChatGPT", "login cli login", "https://auth.openai.com/oauth/authorize?"),
    "claude": ("account", "Claude 账号", "login --cli auth login --claudeai", None),
    "grok": ("account", "Grok 账号", "login login --oauth", "https://auth.x.ai/oauth2/"),
    "antigravity": ("account", "Google 账号", "login login", "https://accounts.google.com/o/oauth2/"),
}
CHANGES = system.here("登录会改变这台 Mac 上 Antigravity 当前的账号，所有 Antigravity Agent 一起变（用 API Key 的除外）。")


@scenario("agent-login", own=True, budget=90)
def agent_login(ctx, c):
    """在应用里登录账号（登录程序都是替身）：Codex、Claude Code 和 Grok 点登录后写明在浏览器里完成、最多等多久，再点不会开第二个；取消、失败和服务中途退出各有说法，都能再试；登录好后自动检查通过，同类的另一个 Agent 仍是没登录；换成别的方式后清掉自己的登录，钥匙串里只动带目录标记的那一项；Antigravity 点登录前写明全机共用，没确认时应用和接口都不开始，确认后同类的一起变；日志、数据库和接口里没有登录程序输出的内容"""
    tools = ctx.path("agent-login", "tools")
    asked = os.path.join(tools, "asked")
    security = os.path.join(tools, "security.py")
    with open(security, "w") as f:
        f.write(f"import sys\nwith open({asked!r}, 'a') as f:\n    f.write(' '.join(sys.argv[1:]) + '\\n')\n")
    system.python_program(os.path.join(tools, system.program("security")), security, ctx.python)
    with ctx.private("agent-login", PATH=os.pathsep.join([tools, os.environ["PATH"]])) as ctx:
        p = Page(ctx, c)
        for kind in ("codex", "claude", "grok"):
            own_account(p, kind)
        restarted(p)
        other_way(p, asked)
        for id_ in list(p.fakes):
            ctx.api("DELETE", f"/api/setup/agents/{id_}")
        shared_account(p)
        kept_nothing(p)


class Page:
    """The Agents on one server and what Settings › Agent says of each."""

    def __init__(self, ctx, c):
        self.ctx, self.c, self.fakes = ctx, c, {}

    def add(self, id_, kind, does="hold"):
        """A signed-out Agent whose sign-in `does` that once started."""
        self.fakes[id_] = fake = Fake(self.ctx.path("agent-login", f"fake-{id_}"))
        fake.touch("login", does)
        self.save(id_, kind, ACCOUNTS[kind][0])
        return fake

    def save(self, id_, kind, auth, **more):
        self.ctx.api("POST", "/api/setup/agents", {"id": id_, "kind": kind, "name": id_, "auth": auth,
                                                   "envText": f"FAKE_DIR={self.fakes[id_].dir}", **more})

    def served(self, id_):
        return next(a for a in self.ctx.api("GET", "/api/setup?lang=zh")["agents"] if a["id"] == id_)

    def starts(self, id_):
        """The arguments of each start of its sign-in."""
        return [x for x in self.fakes[id_].calls().splitlines() if x.startswith("login ")]

    def gone(self, id_, what):
        """The process `id_`'s sign-in kept running while it waited is no more."""
        with open(os.path.join(self.fakes[id_].dir, "login-child")) as f:
            pid = int(f.read())

        wait(lambda: not system.alive(pid), what, 10)
        self.c(True, what)

    def login(self, id_, *does):
        """The person's click, or without an app what it sends."""
        if self.ctx.app:
            self.ctx.app.do(*does, f"agent-login {id_}")
        else:
            self.ctx.api("POST", f"/api/agents/{id_}/login", {"confirmed": True})

    def says(self, id_, what, **said):
        """The server says `said` of `id_` (its phase, and what the page writes), and the app writes the same."""
        def so(phase=None, note=None, ended=None, link=None):
            a = self.served(id_)
            return a if (a["phase"] == phase and (note is None or a.get("phaseNote") == note)
                         and (ended is None or a.get("loginNote") == ended)
                         and (link is None or (a.get("loginLink") or "").startswith(link))) else None
        a = wait(lambda: so(**said), f"{what}（{said}）", 60)
        if self.ctx.app:
            words = {"pill": a["pill"]["text"], "note": a.get("phaseNote"), "ended": a.get("loginNote"), "page": a.get("loginLink"),
                     "menu": a["loginLine"]["menu"], "line": a["loginLine"]["text"]}
            self.ctx.app.until(lambda s: any(x["id"] == id_ and all(x.get(k) == v for k, v in words.items()) for x in s["logins"]),
                               f"应用：{what}", "open settings:agents", show=lambda s: s["logins"])
        self.c(True, f"{what}（{a['pill']['text']}；{a.get('phaseNote') or a.get('loginNote') or a['loginLine']['text']}）")
        return a

    def pictures(self, name, *does):
        if not self.ctx.app:
            return
        for look in ("light", "dark"):
            shot = f"agent-login-{name}-{look}"
            self.ctx.app.do(f"appearance {look}", *does, f"shot {shot}")
            self.c(drawn(self.ctx.app.picture(shot)), f"应用：画出来了（{shot}.png）")
        self.ctx.app.do("appearance system")


def waiting(account):
    return f"在浏览器里登录 {account}，完成后自动检查。最多等 10 分钟。"


def own_account(p, kind):
    """`kind`'s Agents sign in each to an account of its own: cancelled, failed, then done."""
    _, account, args, page = ACCOUNTS[kind]
    one, two = f"{kind}-one", f"{kind}-two"
    fake = p.add(one, kind)
    p.add(two, kind)
    p.says(one, f"{one} 还没有登录", phase="logged_out", note=f"还没有登录 {account}。")

    p.login(one)
    a = p.says(one, f"{one} 登录中，写明在哪里完成、等多久", phase="logging_in", note=waiting(account), link=page)
    p.c(page or a.get("loginLink") is None, f"{one} 登录中只给官方登录页的链接，用不上的不给（{a.get('loginLink')}）")
    p.login(one)
    wait(lambda: p.starts(one), "登录程序启动了", 20)
    p.c(p.starts(one) == [args], f"再点一次不会开第二个登录（{p.starts(one)}）")
    if kind == "claude":
        p.pictures("waiting", "open settings:agents")
    if p.ctx.app:
        p.ctx.app.do(f"agent-login-cancel {one}")
    else:
        p.ctx.api("POST", f"/api/agents/{one}/login/cancel")
    p.says(one, f"{one} 取消后说已取消", phase="logged_out", note=f"已取消登录 {account}，需要时再登录。")
    p.gone(one, "取消后登录程序连同它启动的一起停下")

    fake.touch("login", "fail")
    p.login(one)
    p.says(one, f"{one} 登录失败时写明原因、可以再试", phase="logged_out", note=f"没能登录 {account}：登录程序以退出码 1 结束。可以再试一次。")
    if kind == "claude":
        p.pictures("failed", "open settings:agents")

    fake.touch("login", "ok")
    p.login(one)
    a = p.says(one, f"{one} 登录后自动检查通过", phase="ok")
    p.c(a["loginLine"]["text"] == f"已登录 {account}。" and p.starts(one) == [args] * 3, f"写着已登录（{a['loginLine']['text']}）")
    p.says(two, f"同类的 {two} 不受影响，仍没有登录", phase="logged_out", note=f"还没有登录 {account}。")
    p.c(not p.starts(two), f"{two} 的登录没有开始过")
    if kind == "claude" and p.ctx.app:
        p.pictures("editor", f"agent-edit {one}")
        p.ctx.app.do("close-sheet")


def restarted(p):
    """Janus is killed while an Agent is signing in: its program goes too, and it can be tried again."""
    id_, account = "claude-two", ACCOUNTS["claude"][1]
    p.login(id_)
    p.says(id_, f"{id_} 登录中", phase="logging_in")
    wait(lambda: os.path.exists(os.path.join(p.fakes[id_].dir, "login-child")), "登录程序启动了", 20)
    # KILL: nothing in Janus gets to stop it, as when the app gives up waiting for its server.
    p.ctx.server.proc.kill()
    p.ctx.server.proc.wait()
    p.gone(id_, "服务被强行结束后，登录程序连同它启动的也停下")
    p.ctx.server.start()
    p.says(id_, "重启后写明登录时 Janus 退出了、可以再试", phase="logged_out", note=f"没能登录 {account}：登录时 Janus 退出了。可以再试一次。")
    p.fakes[id_].touch("login", "ok")
    p.login(id_)
    p.says(id_, f"{id_} 再试后登录好了", phase="ok")
    p.says("claude-one", "先登录好的不用再登录", phase="ok")


def other_way(p, asked):
    """An Agent saved to sign in another way leaves none of its account's sign-in behind."""
    p.save("claude-one", "claude", "apikey", envText=f"FAKE_DIR={p.fakes['claude-one'].dir}\nexport ANTHROPIC_AUTH_TOKEN=e2e-token")
    lines = []
    if os.path.exists(asked):
        with open(asked) as f:
            lines = f.read().splitlines()
    # One line for each of its items; no other system has a keychain.
    items = 3 if p.ctx.api("GET", "/api/meta")["system"]["features"]["keychain"] else 0
    own = r"delete-generic-password -s Claude Code-credentials-[0-9a-f]{8}(-overflow-[ab])?"
    p.c(len(lines) == items and all(re.fullmatch(own, x) for x in lines), f"钥匙串里只删这个 Agent 自己的几项，不碰用户自己的（{lines}）")
    p.says("claude-two", "同类的另一个还登录着", phase="ok")
    kept = os.path.join(p.ctx.home, "data", "agents", "grok-one", "config", "auth.json")
    p.c(os.path.exists(kept), "Grok 的登录在这个 Agent 自己的目录里")
    p.save("grok-one", "grok", "apikey", apiKey="e2e-key")
    p.c(not os.path.exists(kept), "Grok 换成 API Key 后，原来的登录不在了")


def shared_account(p):
    """Antigravity's account is the whole Mac's: nothing starts before the person agreed to that."""
    ctx, c = p.ctx, p.c
    # Only now: a server starting with it installed asks Google for a newer one.
    stand_in_antigravity(ctx.home, ctx.python)
    _, account, args, page = ACCOUNTS["antigravity"]
    fake = p.add("ag-one", "antigravity")
    p.add("ag-two", "antigravity")
    p.says("ag-one", "点登录之前就写明会改变全机的账号", phase="logged_out", note=f"还没有登录 {account}。{CHANGES}")
    p.pictures("shared", "open settings:agents")
    if ctx.app:
        p.pictures("shared-editor", "agent-edit new antigravity account")
        ctx.app.do("close-sheet")

    for body in ({}, {"confirmed": False}):
        code, why = ctx.api_error("POST", "/api/agents/ag-one/login", body)
        c(code == 400 and "要用户先确认" in why, f"接口没带确认时拒绝（{code} {why.strip()[:90]}）")
    if ctx.app:
        for look in ("light", "dark"):
            st = ctx.app.do(f"appearance {look}", "answer no", "agent-login ag-one", f"shot-asked agent-login-asks-{look}")
        ctx.app.do("appearance system")
        said = st["asked"]
        c((said["title"], said["text"], said["ok"]) == (f"登录 {account}？", CHANGES, "登录"), f"应用先问，写明会改变什么（{said}）")
    c(not p.starts("ag-one") and p.served("ag-one")["phase"] == "logged_out", "没确认时登录没有开始")

    p.login("ag-one", "answer yes")
    p.says("ag-one", "确认后开始登录", phase="logging_in", note=waiting(account), link=page)
    code, why = ctx.api_error("POST", "/api/agents/ag-two/login", {"confirmed": True})
    c(code == 400 and "「ag-one」正在登录同一个账号" in why, f"同一个账号同时只登录一次（{code} {why.strip()[:80]}）")
    fake.touch("login", "ok")
    p.says("ag-one", "登录后自动检查通过", phase="ok")
    p.says("ag-two", "共用账号的另一个也登录好了，自己检查过", phase="ok")
    c(p.starts("ag-one") == [args] and not p.starts("ag-two"), "一共只登录了一次")
    if ctx.app:
        ctx.app.do("answer no")


def kept_nothing(p):
    """What the sign-in programs printed is in neither the log, the database nor the API."""
    ctx = p.ctx
    said = ctx.api("GET", "/api/setup", raw=True)[1]
    said = said if isinstance(said, str) else said.decode()
    with open(ctx.server.log, errors="replace") as f:
        log = f.read()
    db = sqlite3.connect(f"file:{os.path.join(ctx.home, 'data', 'janus.db')}?mode=ro", uri=True)
    try:
        rows = "\n".join(db.iterdump())
    finally:
        db.close()
    for where, text in (("设置接口", said), ("服务日志", log), ("数据库", rows)):
        p.c(text and not [s for s in SECRETS if s in text], f"{where}里没有登录程序输出的代码、账号和别处的网址")
