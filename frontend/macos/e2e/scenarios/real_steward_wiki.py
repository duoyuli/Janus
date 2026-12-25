"""Who the steward makes a wiki page for, with a real model (`--real`): a made-up week of system
notifications (`backend/testdata/steward_wiki_people.json`) is collected and looked over by the
real sidecar and the model the person set for their steward in the Janus home `--real-from`
(~/.janus). A private chat of one day, a text and a mail sent to the person get a page; a person
only mentioned in a group, one talking every day in a group, verification texts, a service
account, a mass mailing and CI notices do not, though most came on several days; and what was
set aside takes fewer lines of log.md than there are of them. The model's answers differ from run to
run; the case is the one a change of the look's rule is checked against."""

import copy
import json
import os
import re
import sqlite3
from urllib.parse import quote

from lib import ROOT, Failure, wait
from scenarios import scenario
from scenarios.steward import notification_db, same_view, shot

CASE = os.path.join(ROOT, "backend", "testdata", "steward_wiki_people.json")


def person_model(home):
    """The steward's model settings and key in the Janus home `home`, as the settings route takes
    them; a Failure saying why when it has none."""
    db = os.path.join(home, "data", "janus.db")
    key = os.path.join(home, "data", "secrets", "steward", "key.json")
    if not (os.path.exists(db) and os.path.exists(key)):
        raise Failure(f"{home} 里没有配好管家的模型，用 --real-from 指定一个在「设置 › 管家」里选好模型、填了 Key 的 Janus home")
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        row = con.execute("SELECT data FROM configs WHERE kind = 'steward'").fetchone()
    finally:
        con.close()
    s = json.loads(row[0]) if row else {}
    if not s.get("model"):
        raise Failure(f"{home} 的管家没有选模型")
    with open(key) as f:
        return {"api": s["api"], "baseUrl": s.get("baseUrl", ""), "model": s["model"], "thinking": s.get("thinking", "high"),
                "key": json.load(f)["key"], "briefAt": ""}


def page_names(wiki):
    """Each page of the wiki folder `wiki` but the journal and the person's own, by its name, with
    its other names (`aliases`)."""
    names = {}
    for top, dirs, files in os.walk(wiki):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d != "日记"]
        for f in files:
            if not f.endswith(".md") or top == wiki:
                continue
            with open(os.path.join(top, f)) as fh:
                head = fh.read().split("\n---", 1)[0]
            m = re.search(r"^aliases:\s*\[(.*)\]", head, re.M)
            names[f[:-3]] = [a.strip(" \"'") for a in m.group(1).split(",")] if m else []
    return names


@scenario("real-steward-wiki", own=True, real=True, budget=None, takes=("steward",))
def real_steward_wiki(ctx, c):
    """管家用真实模型归纳一周的系统通知（backend/testdata/steward_wiki_people.json）：一天的私聊、别人发给用户的短信和邮件建了页；只在群里被提到的人、天天在群里说话的人、验证码短信、服务号、群发邮件和 CI 通知没建，跳过的整类在 log.md 里合成几行；应用的 Wiki 列表和打开的一页与服务端一致"""
    with open(CASE) as f:
        case = json.load(f)
    model = person_model(ctx.real_from)
    # A server of its own that installs the sidecar from npm, as the person's would, and a home
    # directory of its own: the shared one's Notification Center belongs to the steward scenario.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    real.host_home = ctx.path("real-steward-wiki", "host")
    with real.private("real-steward-wiki") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", model)
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            tried = ctx.api("POST", "/api/steward/test", {}, timeout=900)
            c(bool(tried.get("reply")), f"装好 sidecar，用户的模型回答了一句（{model['model']}，{tried.get('took')}）")

            usernoted = os.path.join(ctx.host_home, "Library", "Group Containers", "group.com.apple.usernoted", "db2", "db")
            notification_db(usernoted, [dict(n, ago=n["hoursAgo"] * 3600) for n in case["notifications"]])
            note = ctx.api("POST", "/api/steward/sources", {"kind": "notifications"})
            ctx.api("PUT", f"/api/steward/sources/{note['id']}", {"apps": case["apps"]})
            ctx.api("POST", "/api/steward/collect", timeout=60)
            count = next(s for s in ctx.api("GET", "/api/steward?lang=zh")["sources"] if s["id"] == note["id"])["count"]
            c.must(count == len(case["notifications"]), f"一周的系统通知都收进来了（{count} 条）")

            ctx.api("POST", "/api/steward/organize")
            wiki = ctx.api("GET", "/api/steward?lang=zh")["wiki"]["path"]
            log_md = os.path.join(wiki, "log.md")

            def done():
                v = ctx.api("GET", "/api/steward?lang=zh")
                if v["failure"]:
                    raise Failure(f"归纳出错：{json.dumps(v['failure'], ensure_ascii=False)}")
                return v if os.path.exists(log_md) and not v["wiki"]["status"]["busy"] else None
            wait(done, "用真实模型归纳完", timeout=1800, every=2)

            names = page_names(wiki)
            named = lambda who: [p for p, aka in names.items() if who in p or any(who in a for a in aka)]
            for who in case["pages"]:
                c(named(who), f"「{who}」直接发给用户的消息建了页（{named(who)}）")
            for who in case["noPages"]:
                c(not named(who), f"「{who}」不算往来，没有建页（{named(who)}）")
            with open(log_md) as f:
                logged = f.read()
            skipped = [line for line in logged.splitlines() if line.startswith("- 没建")]
            c(len(skipped) < len(case["noPages"]),
              f"跳过的整类合成了几行，不是一个名字一行（{len(skipped)} 行）：" + " / ".join(skipped))
            if ctx.app:
                st = same_view(ctx, "应用的 Wiki 列表和服务端一致", lambda s: s["wiki"]["groups"], "open steward", "steward-tab wiki")
                rows = [p["name"] for g in st["steward"]["wiki"]["groups"] for p in g["top"]]
                made = {row for who in case["pages"] for n in named(who) for row in rows if row.rpartition("/")[2] == n}
                c(len(made) == len({n for who in case["pages"] for n in named(who)}), f"应用的 Wiki 列表和服务端一致，列着给这些人建的每一页（{sorted(made)}）")
                for name in sorted(made)[:1]:
                    served = ctx.api("GET", f"/api/steward/wiki/page?name={quote(name)}&lang=zh")
                    ctx.app.until(lambda s: s["stewardWikiName"] == name and s["stewardWikiPage"] == served, f"应用打开的「{name}」和服务端一致",
                                  "open steward", "steward-tab wiki", f"steward-wiki-open {name}", show=lambda s: s["stewardWikiPage"])
                    c(any(sec["items"] for sec in served["sections"]), f"应用：打开「{name}」，内容和服务端一致，记着几条")
                    shot(ctx, c, "real-steward-wiki", "应用：这一页画出来了（real-steward-wiki.png）")
        finally:
            # The key copied from the person's home goes, --keep or not.
            key = os.path.join(ctx.home, "data", "secrets", "steward", "key.json")
            if os.path.exists(key):
                os.remove(key)
