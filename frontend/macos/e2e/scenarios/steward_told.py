"""What Janus tells of itself, over the real ways it goes wrong and gets to the person: an account whose sign-in the
server takes back (401), a wiki's sync that waits for the person's word, and all of it to WeChat (the stand-ins of
`connectors`, `steward-wiki-sync` and `wechat`). What waited in WeChat goes in order once the person writes, and not at
all once the conversation is cleared."""

import copy
import json
import os
import re
import sqlite3
import subprocess
import time
import urllib.request

from lib import home_db, wait
from scenarios import scenario
from scenarios.connectors import FAKE, ConnectSheet
from scenarios.steward import ask, call, channel, same_view, shot
from scenarios.steward_wiki_sync import git
from stand_in_ilink import ILink, message
from stand_in_steward import stand_in_sidecar

DAY = 24 * 3600 * 1000


@scenario("steward-told", own=True, budget=120)
def steward_told(ctx, c):
    """管家把 Janus 自身的事告诉用户，对话里和微信里都收到同样的字：GitHub 在服务器那边撤了授权（真实的 401）后说一次，写明去哪里重新登录，重启后不重说，问起来概况照实写着要重新登录；Wiki 的仓库历史被改写时说一次要用户决定；过了 24 小时，任务的提问、自身的问题、升级说明和定期写的草稿都先等着，等着时已经好了的不发，用户再说话时按顺序发出；清空对话后，等着发的一条都不发"""
    ilink = ILink()
    d = ctx.path("steward-told")
    proc = subprocess.Popen([ctx.python, FAKE, os.path.join(d, "servers.log")], stdout=subprocess.PIPE, text=True)
    try:
        http, imap = proc.stdout.readline().split()
        base = f"http://127.0.0.1:{http}"
        with ctx.private("steward-told", JANUS_WECHAT_URL=ilink.url, JANUS_CONNECTORS_URL=base, JANUS_MAIL_URL=f"imap://127.0.0.1:{imap}",
                         JANUS_LOCAL_REMOTES="1", **ctx.short_waits) as ctx:
            run(ctx, c, ilink, base)
    finally:
        proc.kill()
        ilink.server.shutdown()


def bind(ctx, ilink):
    """WeChat connected, as its page does it."""
    ctx.api("POST", "/api/steward/channels/wechat/connect", {})
    ilink.then(statuses=[{"status": "scaned"}, {"status": "confirmed", "bot_token": "bt-e2e-told", "ilink_bot_id": "bot-e2e",
                                                  "baseurl": ilink.url, "ilink_user_id": "me@im.wechat"}])
    wait(lambda: channel(ctx.api("GET", "/api/steward?lang=zh"), "wechat")["state"] == "connected", "微信连上了", 30)


def github(ctx, base):
    """GitHub connected through its sheet's requests; its source's id."""
    quiet = copy.copy(ctx)
    quiet.app = None
    sheet = ConnectSheet(quiet)
    sheet.do("steward-connect github", "steward-connect-next")
    sheet.do("steward-connect-login")
    sheet.until("GitHub 授权回来", lambda s: s["flow"]["signed"] == "done")
    while sheet.do("steward-connect-next") is not None:
        pass
    source = lambda: next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["name"] == "GitHub")  # noqa: E731
    wait(lambda: source()["connector"]["status"]["kind"] == "ok" and source()["connector"]["today"]["line"], "GitHub 收完第一遍", 60)
    return source()["id"]


def collected_long_ago(ctx):
    """The accounts were last collected ten minutes ago: they are not collected twice in a minute."""
    ctx.server.stop()
    with sqlite3.connect(home_db(ctx.home)) as db:
        for id_, data in db.execute("SELECT id, data FROM steward_activity WHERE kind = 'checked'").fetchall():
            data = re.sub(r"\b1\d{12}\b", lambda m: str(int(m.group()) - 600_000), data)
            db.execute("UPDATE steward_activity SET data = ?, at = at - 600000 WHERE id = ?", (data, id_))
    ctx.server.start()


def run(ctx, c, ilink, base):
    stand_in_sidecar(ctx.home, ctx.python)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")  # noqa: E731
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-told-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    bind(ctx, ilink)
    said = [0]

    def write(text):
        """The person writes from the phone, which opens WeChat's 24 hours."""
        said[0] += 1
        n = said[0]
        ilink.then(updates=[{"ret": 0, "get_updates_buf": f"c{n}", "msgs": [message(2000 + n, "me@im.wechat", text, f"ctx-{n}")]}])

    sent = lambda: [m["item_list"][0]["text_item"]["text"] for m in ilink.sent]  # noqa: E731
    trouble = lambda view: [m["text"] for m in view["messages"] if m["kind"] == "trouble"]  # noqa: E731
    told = lambda n, what, timeout=40: wait(lambda: (lambda t: t if len(t) == n else None)(trouble(server())), what, timeout)  # noqa: E731
    text_of = lambda answer: next(m["text"] for m in server()["messages"] if m["id"] == answer["id"])  # noqa: E731
    overview = lambda: text_of(ask(ctx, call("status", {})))  # noqa: E731
    settled = lambda: time.sleep(5)  # noqa: E731  Two of the server's minutes, which are 2 seconds here.
    write("在吗")
    wait(lambda: len(sent()) == 1, "回答发回微信", 60)
    gh = github(ctx, base)
    source = lambda: next(x for x in server()["sources"] if x["id"] == gh)  # noqa: E731

    # The server takes the sign-in back: the next collection is a real 401, and so is the refresh of the token.
    urllib.request.urlopen(urllib.request.Request(base + "/control/revoke", method="POST"), timeout=10).read()
    collected_long_ago(ctx)
    ctx.api("POST", "/api/steward/collect", timeout=60)
    line = told(1, "GitHub 登录失效时说一次")[0]
    c("GitHub" in line and "登录" in line and "信息源" in line, f"写明是 GitHub、去哪里重新登录（{line}）")
    wait(lambda: len(sent()) == 2, "这句话也发到微信", 20)
    c(sent()[1] == line, f"微信里收到同样的字（{sent()[1]}）")
    row = lambda: next((x for x in overview().splitlines() if x.startswith("- 信息源 GitHub · ")), "")  # noqa: E731
    seen = row()
    c("登录" in seen and "正常" not in seen, f"问起来，概况写着要重新登录（{seen}）")
    ctx.server.stop()
    ctx.server.start()
    seen = row()
    c("正常" not in seen, f"刚重启，概况不说它正常（{seen}）")
    collected_long_ago(ctx)  # Another restart, its next collection due.
    wait(lambda: source()["connector"]["status"]["kind"] == "login", "重启后又收了一次，还是 401", 30)
    seen = row()
    c("登录" in seen, f"再收过以后，概况又写着要重新登录（{seen}）")
    settled()
    c(len(trouble(server())) == 1 and len(sent()) == 2, "重启后不重说，微信里也没有第二条")

    # The wiki's repository was rewritten from elsewhere: which side stands is the person's to say.
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "张三", "kind": "person"})
    d = ctx.path("steward-told")
    repo, phone = os.path.join(d, "wiki.git"), os.path.join(d, "phone")
    git(d, "init", "-q", "--bare", "-b", "main", repo)
    ctx.api("POST", "/api/steward/wiki/remote", {"url": repo})
    remote = lambda: server()["wiki"]["remote"]  # noqa: E731
    pushed = lambda: subprocess.run(["git", "--git-dir", repo, "rev-parse", "-q", "--verify", "main"], capture_output=True, text=True).stdout  # noqa: E731
    wait(lambda: remote()["tone"] == "green" and pushed(), "Wiki 推到了仓库", 30)
    git(d, "clone", "-q", repo, phone)
    git(phone, "-c", "user.name=手机", "-c", "user.email=me@phone.example", "-c", "commit.gpgsign=false", "commit", "-q", "--amend", "-m", "改写过的")
    git(phone, "push", "-q", "--force", "origin", "main")
    ctx.api("POST", "/api/steward/wiki/remote/sync")
    line = told(2, "要用户决定以哪边为准时说一次")[1]
    c("Wiki" in line and "决定" in line and "管家 › Wiki" in line, f"写明要用户决定、去哪里（{line}）")
    wait(lambda: len(sent()) == 3, "这句话也发到微信", 20)
    c(sent()[2] == line, "微信里收到同样的字")
    ctx.api("POST", "/api/steward/wiki/remote/answer", {"choice": "ours"})
    wait(lambda: not remote()["ask"] and remote()["tone"] == "green", "决定后同步好了", 30)
    settled()
    c(len(trouble(server())) == 2, "决定了以后不再提")

    # A routine asked for from WeChat: its drafts go there.
    write(call("propose_routine", {"name": "周报", "cron": "0 17 * * 5", "look": "这周的事", "deliver": "一份周报草稿"}))
    wait(lambda: len(sent()) == 4, "定期写周报的提议回到微信", 60)
    n = server()["routines"]["proposals"][0]["n"]
    ctx.api("POST", f"/api/steward/routines/{n}/agree")

    secret = os.path.join(ctx.home, "data", "secrets", "steward", "wechat.json")

    def long_ago():
        """The person's latest WeChat message is more than 24 hours old."""
        with open(secret) as f:
            kept = json.load(f)
        with open(secret, "w") as f:
            json.dump(dict(kept, contextAt=int(time.time() * 1000) - DAY - 3600 * 1000), f)

    t = ctx.team("told", members=("m1",))
    agent = t.member_agent["id"]
    ctx.api("POST", f"/api/agents/{agent}/check")
    card = lambda: next(a for a in ctx.api("GET", "/api/setup?lang=zh")["agents"] if a["id"] == agent)  # noqa: E731
    wait(lambda: card()["phase"] == "ok", "Agent 检查通过", 90)
    chat = ctx.open_chat(t.member("m1"), opened=False)
    expired = os.path.join(t.fake.dir, "signed-out-fake")

    def expires(text, count):
        t.fake.touch("signed-out-fake")
        chat.act("message", member="lead", text=text)
        return told(count, "Agent 登录失效时说一次")[-1]

    def pile(goal, count):
        """One of each kind that may wait for WeChat, all while it takes nothing."""
        long_ago()
        before = len(sent())
        text, err = t.run(goal).lead().call("ask", {"question": goal + "？", "options": ["A", "B"]})
        c.must(not err, f"负责人提问（{text[:40]}）")
        line = expires(goal, count)
        drafts = lambda: [m for m in server()["messages"] if m["kind"] == "routine"]  # noqa: E731
        had = len(drafts())
        ctx.api("POST", f"/api/steward/routines/{n}/run")
        wait(lambda: len(drafts()) == had + 1, "周报写好了草稿", 60)
        # An upgrade from before whole sessions were kept: what it says of that waits as well.
        ctx.server.stop()
        with sqlite3.connect(home_db(ctx.home)) as db:
            db.execute("UPDATE configs SET data = json_set(data, '$.sessionsUntold', json('true')) WHERE kind = 'steward'")
        ctx.server.start()
        ctx.api("POST", "/api/steward/collect", timeout=60)
        wait(lambda: any(m["kind"] == "upgrade" for m in server()["messages"]), "升级后说明会存下整个会话", 40)
        settled()
        c(len(sent()) == before, f"过了 24 小时，四样都没有发（{sent()[before:]}）")
        return line

    ctx.api("POST", "/api/steward/sources", {"kind": "sessions"})
    line = pile("首页要不要改成深色", 3)
    order = [m["kind"] for m in server()["messages"]][-4:]
    c(sorted(order) == ["routine", "team", "trouble", "upgrade"], f"对话里四样各一条（{order}）")
    if ctx.app:
        same_view(ctx, "应用的对话和服务端一致", lambda a: [(m["kind"], m["text"]) for m in a["messages"]], "open steward", "steward-tab")
        shot(ctx, c, "steward-told", "应用：同一天的提问、自身的问题、草稿和升级说明画出来了（steward-told.png）", "open steward")
    before = len(sent())
    write("我回来了")
    wait(lambda: len(sent()) == before + 5, "等着的四样发出，再回答", 60)
    got = sent()[before:]
    c("首页要不要改成深色" in got[0] and got[1] == line and "会话" in got[2] and got[3].startswith("周报 · ") and got[4] == "收到",
      f"微信里依次是提问、自身的问题、升级说明、周报草稿，最后是回答（{[x[:24] for x in got]}）")

    # Put right while it waited, it is no news by the time it could go.
    os.remove(expired)
    chat.act("message", member="lead", text="好了吗")
    wait(lambda: ctx.replied(chat.id, "好了吗"), "重新答上", 60)
    settled()
    long_ago()
    expires("又失效了", 4)
    os.remove(expired)
    chat.act("message", member="lead", text="这次呢")
    wait(lambda: ctx.replied(chat.id, "这次呢"), "又答上了", 60)
    before = len(sent())
    write("还在吗")
    wait(lambda: len(sent()) == before + 1, "回答发回微信", 60)
    settled()
    c(sent()[before:] == ["收到"], f"等着时已经好了的不发，只有回答（{sent()[before:]}）")

    # Cleared, nothing that waited goes.
    pile("页脚要不要去掉", 5)
    ctx.api("DELETE", "/api/steward/messages")
    before = len(sent())
    write("清空以后")
    wait(lambda: len(sent()) == before + 1, "回答发回微信", 60)
    settled()
    c(sent()[before:] == ["收到"], f"清空对话后，等着发的一条都没发，只有回答（{sent()[before:]}）")
    c(trouble(server()) == [], "清空后也不重说")
