"""The steward's wiki kept in sync with the person's own Git repository
(docs/domains/20261206-steward_wiki.md#remote): an address tested line by line before it is kept,
the wiki pushed with its history, a change from another device brought in as the person's, the
same line changed on both sides merged by the steward, and the repository left as it is on
disconnecting. The repository is a bare one in the scenario's folder (`JANUS_WIKI_LOCAL_REMOTES`)
and "another device" a clone of it, so nothing leaves this Mac. The server's steward minute is the
short one, so the merge wake comes in seconds."""

import os
import subprocess
from urllib.parse import quote

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import stand_in_sidecar

PAGE = "人/张三"


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


def push_from(clone, email, what):
    git(clone, "add", "-A")
    git(clone, "-c", "user.name=手机", "-c", f"user.email={email}", "-c", "commit.gpgsign=false", "commit", "-qm", what)
    git(clone, "push", "-q", "origin", "main")


@scenario("steward-wiki-sync", own=True, budget=45)
def steward_wiki_sync(ctx, c):
    """管家的 Wiki 同步到自己的 Git 仓库：Wiki 页上写着只在这台 Mac 上、能点「同步到 Git 仓库…」；连不上的地址逐项写明哪一步没过，什么都不存；空仓库测试通过就连上，Wiki 和历史推上去；别的设备推来的改动点「立即同步」后进来，算你写的；同一行两边都改了由管家合并，日志写明选了哪边；仓库的历史被改写时问以哪边为准，重启后还问，选这台 Mac 后覆盖仓库；断开后仓库里的不动；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-wiki-sync", JANUS_WIKI_LOCAL_REMOTES="1", **ctx.short_waits) as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    remote = lambda v: v["wiki"]["remote"]
    # What a timed-out wait compared: the app's sync line and the server's, ahead of the cut state.
    sides = lambda s: {"app": remote(s["steward"]) if s.get("steward") else None, "server": remote(server())}
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-wiki-sync-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    ctx.api("PUT", "/api/steward/wiki/page", {"name": "张三", "kind": "person"})
    page = lambda: ctx.api("GET", f"/api/steward/wiki/page?name={quote(PAGE)}&lang=zh")
    base = page()["text"]
    ctx.api("PUT", "/api/steward/wiki/page", {"name": PAGE, "base": base, "text": "# 张三\n\n产品负责人。\n\n## 是谁\n- 周会在周二 ^i1\n"})
    wiki = os.path.join(ctx.home, "data", "steward", "wiki")

    # Not connected: the line says so, and offers to connect.
    st = app.until(lambda s: s.get("steward") is not None and remote(s["steward"]) == remote(server()), "应用的 Wiki 同步一行和服务端一致",
                   "open steward", "steward-page wiki", show=sides)
    r = remote(st["steward"])
    c(r["connected"] is False and "只在这台 Mac 上" in r["line"] and r["action"] == "同步到 Git 仓库…",
      f"没连接时 Wiki 页写着只在这台 Mac 上，能点「同步到 Git 仓库…」（{r['line']}）")

    # An address that does not answer: the lines say which step failed, and nothing is kept.
    st = app.do("steward-wiki-remote open", f"steward-wiki-remote-url {ctx.path('steward-wiki-sync', 'nowhere.git')}",
                "steward-wiki-remote-test", "shot steward-wiki-remote-failed")
    checks = st["stewardWikiRemote"]["checks"]
    c([x["state"] for x in checks] == ["ok", "failed"] and checks[1]["line"] == "能连上、能读",
      f"连不上的地址：逐项写明，第二项「能连上、能读」没过（{[x['line'] + ':' + x['state'] for x in checks]}）")
    c(remote(server())["connected"] is False and drawn(app.picture("steward-wiki-remote-failed")),
      "没通过时什么都不存；应用：表单下逐项列出测试结果（steward-wiki-remote-failed.png）")

    # An empty repository: every line passes, and the wiki goes up with its history.
    repo = ctx.path("steward-wiki-sync", "wiki.git")
    git(os.path.dirname(repo), "init", "-q", "--bare", "-b", "main", repo)
    st = app.do(f"steward-wiki-remote-url {repo}", "steward-wiki-remote-test")
    c(st["stewardWikiRemote"] is None, "测试都通过后表单收起")
    head = lambda: git(wiki, "rev-parse", "HEAD")
    pushed = lambda: subprocess.run(["git", "--git-dir", repo, "rev-parse", "-q", "--verify", "main"], capture_output=True, text=True).stdout.strip()
    wait(lambda: pushed() == head(), "Wiki 推到了仓库", 30)
    c(int(git(wiki, "rev-list", "--count", "HEAD")) >= 2, "推上去的是 Wiki 和它的历史")
    r = wait(lambda: (lambda x: x if x["tone"] == "green" else None)(remote(server())), "同步状态是已同步", 30)
    c(r["connected"] and repo in r["line"] and "推送" in r["detail"], f"连上后写着已同步到这个仓库和推送的时间（{r['line']} · {r['detail']}）")

    # Another device: a new page comes in on 「立即同步」, as the person's.
    phone = ctx.path("steward-wiki-sync", "phone")
    git(os.path.dirname(phone), "clone", "-q", repo, phone)
    os.makedirs(os.path.join(phone, "项目"), exist_ok=True)
    with open(os.path.join(phone, "项目", "Janus.md"), "w") as f:
        f.write("# Janus\n\n## 现状\n- 在做同步\n")
    push_from(phone, "me@phone.example", "手机上建的页")
    app.do("steward-wiki-sync")
    janus = wait(lambda: os.path.exists(os.path.join(wiki, "项目", "Janus.md")) and ctx.api("GET", f"/api/steward/wiki/page?name={quote('项目/Janus')}&lang=zh"),
                 "手机上建的页同步进来", 30)
    item = janus["sections"][0]["items"][0]
    c(item["text"] == "在做同步" and item["mine"] is True and item["id"], f"手机上建的页进来了，补上了编号，算你写的（{item}）")

    # The same line changed on both sides, both by the person: the steward merges it.
    git(phone, "pull", "-q", "--ff-only")
    with open(os.path.join(phone, "人", "张三.md")) as f:
        theirs = f.read().replace("周会在周二", "周会改到周三，以仓库为准")
    with open(os.path.join(phone, "人", "张三.md"), "w") as f:
        f.write(theirs)
    push_from(phone, "me@phone.example", "手机上改的")
    mine = page()
    ctx.api("PUT", "/api/steward/wiki/page", {"name": PAGE, "base": mine["text"], "text": mine["text"].replace("周会在周二", "周会改到周四")})
    app.do("steward-wiki-sync")
    # Every read while it merges: the page never shows a merge half done.
    seen = []

    def merged_page():
        text = page()["text"]
        seen.append(text)
        return text if "周会改到周三，以仓库为准" in text and "<<<<" not in text else None

    merged = wait(merged_page, "管家合并了冲突", 60)
    c("周四" not in merged, f"管家选了仓库那边（{merged!r}）")
    c(not any("<<<<" in t or ">>>>" in t for t in seen), f"合并期间读了 {len(seen)} 次这一页，一次都没有冲突标记")
    wait(lambda: pushed() == head(), "合并后推到了仓库", 30)
    rows = [x for d in server()["activity"] for x in d["rows"] if "合并了和仓库里的冲突" in x["line"]]
    c(rows and "用仓库里的" in rows[0]["line"], f"操作记录写明管家怎么合并的（{rows[0]['line'] if rows else None}）")
    st = app.until(lambda s: s.get("steward") is not None and remote(s["steward"]) == remote(server()), "应用的同步状态和服务端一致",
                   "open steward", "steward-page wiki", f"steward-wiki-open {PAGE}", show=sides)
    app.do("shot steward-wiki-synced")
    c(remote(st["steward"])["tone"] == "green" and drawn(app.picture("steward-wiki-synced")),
      "应用：Wiki 页上写着已同步，能立即同步、断开（steward-wiki-synced.png）")

    # The repository's history rewritten (the other device amends what it had and force-pushes):
    # the sync asks which side stands and brings nothing in, again after a real restart of the
    # server; answered "this Mac's" in the app, the repository becomes this Mac's wiki.
    git(phone, "pull", "-q", "--ff-only")
    with open(os.path.join(phone, "人", "张三.md"), "a") as f:
        f.write("- 仓库改写历史时加的一行\n")
    git(phone, "add", "-A")
    git(phone, "-c", "user.name=手机", "-c", "user.email=me@phone.example", "-c", "commit.gpgsign=false", "commit", "-q", "--amend", "-m", "改写过的")
    git(phone, "push", "-q", "--force", "origin", "main")
    local = head()
    asked = lambda v: remote(v)["ask"]

    def asking(what):
        """Until the server asks, the app showing what it asks as the server does."""
        wait(lambda: asked(server()), what, 30)
        st = app.until(lambda s: s.get("steward") is not None and asked(s["steward"]) and remote(s["steward"]) == remote(server()),
                       f"应用：{what}", "open steward", "steward-page wiki", show=sides)
        return asked(st["steward"])

    app.do("steward-wiki-sync")
    a = asking("仓库的历史被改写，同步问以哪边为准")
    c("历史被改写" in a["line"] and [x["choice"] for x in a["choices"]] == ["theirs", "ours"]
      and head() == local and "仓库改写历史" not in page()["text"],
      f"仓库的历史被改写：应用和服务端一样问以哪边为准（{a['line']}），没问之前这台 Mac 的 Wiki 不动、仓库的内容没进来")
    ctx.server.stop()
    ctx.server.start()
    a = asking("重启后仍然问以哪边为准")
    c("历史被改写" in a["line"] and head() == local and "仓库改写历史" not in page()["text"],
      "服务重启后还在问，没有不问就合并：这台 Mac 的 HEAD 没变，页上没有仓库那边的内容")
    app.do("steward-wiki-answer ours")
    wait(lambda: pushed() == head() and not asked(server()), "以这台 Mac 为准覆盖仓库", 30)
    st = app.until(lambda s: s.get("steward") is not None and not asked(s["steward"]) and remote(s["steward"]) == remote(server()),
                   "应用里问题没了", "open steward", "steward-page wiki", show=sides)
    c(head() == local and pushed() == local and "仓库改写历史" not in page()["text"],
      "在应用里选「以这台 Mac 为准」：仓库和这台 Mac 一样了，应用和服务端都不再问")

    # Disconnected: syncing stops, and the repository stays as it was.
    at = pushed()
    app.do("steward-wiki-disconnect")
    r = remote(server())
    c(r["connected"] is False and pushed() == at and os.path.exists(os.path.join(wiki, "人", "张三.md")),
      "断开后不再同步，本机和仓库里的 Wiki 都还在")
