"""MCP servers of the new protocol (2026-07-28), the old one, and one of a version Janus does not
speak, added to the library as a person adds them (backend/testdata/fake_mcp_eras.py)."""

import json
import os
import subprocess

from lib import Mcp, ROOT, wait
from scenarios import scenario
from scenarios.steward import shot

FAKE = os.path.join(ROOT, "backend", "testdata", "fake_mcp_eras.py")


@scenario("mcp-eras", own=True, budget=60)
def mcp_eras(ctx, c):
    """只会新版协议（2026-07-28）和只会旧版的 MCP 服务器，用命令和地址添加都显示已准备好、Agent 都调用得到；对方升级后不用动，下一次调用照常成功；只会 Janus 不认识的版本时，中英文都写明要哪个版本，用地址添加的也不只写 HTTP 400"""
    d = ctx.path("mcp-eras")
    servers = []
    with ctx.private("mcp-eras") as ctx:
        try:
            run(ctx, c, d, servers)
        finally:
            for p in servers:
                p.kill()
                p.wait()


def unfold(ctx):
    """Opens the last server and the second, lowest first, so opening one leaves the other in place."""
    ctx.app.do("open settings:general", "open settings:library:mcp")
    ctx.app.do("click-at 640,486", "click-at 640,246")


def run(ctx, c, d, servers):
    ids, said = {}, {}
    file = lambda name, end: os.path.join(d, f"{name}.{end}")  # noqa: E731

    def becomes(name, kind):
        with open(file(name, "kind"), "w") as f:
            f.write(kind)

    def add(name, way, kind):
        becomes(name, kind)
        args = [ctx.python, FAKE, way, file(name, "log"), file(name, "kind")]
        if way == "stdio":
            how = {"transport": "stdio", "command": " ".join(args)}
        else:
            servers.append(subprocess.Popen(args, stdout=subprocess.PIPE, text=True))
            how = {"transport": "http", "url": f"http://127.0.0.1:{servers[-1].stdout.readline().strip()}/mcp"}
        ids[name] = ctx.api("POST", "/api/library/mcp", {"name": name, "description": "", **how})["id"]

    def status(name, lang="zh"):
        item = next(i for i in ctx.api("GET", f"/api/library?lang={lang}")["resources"] if i["id"] == ids[name])
        return item["warmStatus"]["text"] if (item.get("warm") or {}).get("state") in ("ready", "failed") else None

    def era(name):
        folder = os.path.join(ctx.home, "cache", "mcp-tools", ids[name])
        with open(os.path.join(folder, next(f for f in os.listdir(folder) if f.endswith(".json")))) as f:
            return json.load(f).get("era")

    for name, way, kind in (("new-command", "stdio", "modern"), ("new-url", "http", "modern"), ("old-command", "stdio", "legacy"),
                            ("old-url", "http", "legacy"), ("next-command", "stdio", "next"), ("next-url", "http", "next")):
        add(name, way, kind)
    for name in ids:
        said[name] = wait(lambda: status(name), f"{name} 准备完")
    usable = ("new-command", "new-url", "old-command", "old-url")
    c(all(said[n].startswith("已准备好") for n in usable), f"新版和旧版的服务器都准备好了（{ {n: said[n] for n in usable} }）")
    c([era(n) for n in usable] == ["modern", "modern", "legacy", "legacy"], f"Janus 记下各用哪一版（{[era(n) for n in usable]}）")
    for n in ("next-command", "next-url"):
        c("2027-03-30" in said[n] and "2026-07-28" in said[n] and "HTTP" not in said[n], f"{n} 写明服务器要的版本和 Janus 支持的（{said[n]}）")

    # The same words on the page, then in English once prepared again there.
    if ctx.app:
        rows = lambda s: {r["name"]: r["warm"] for r in s["mcp"]["servers"]}  # noqa: E731
        ctx.app.until(lambda s: all(rows(s).get(n) == said[n] for n in ids), "应用：每个服务器的状态和服务端一致",
                      "size 1280x1600", "open settings:library:mcp", show=rows)
        c(True, "应用：每个服务器的状态和服务端一致")
        shot(ctx, c, "library-mcp-eras", "应用：资源库里新版、旧版和版本不合的服务器画出来了（library-mcp-eras.png）")
        unfold(ctx)
        shot(ctx, c, "library-mcp-eras-open", "应用：点开两个服务器，已准备好和启动失败的原因画出来了（library-mcp-eras-open.png）")
        # The link stands in what the click opened, so its answer says the row did open.
        open(file("new-url", "log"), "w").close()
        ctx.app.do("click-at 567,315")
        wait(lambda: "tools/list" in open(file("new-url", "log")).read(), "点「重新准备」后服务器又被问了一次")
        c(True, "应用：点开的服务器里点「重新准备」，服务器又被问了一次")
        wait(lambda: status("new-url"), "new-url 重新准备完")
        shot(ctx, c, "library-mcp-eras-new", "应用：添加 MCP 服务器的表单画出来了（library-mcp-eras-new.png）", "mcp-edit new")
        ctx.app.do("close-sheet", "guide-language en")
        wait(lambda: ctx.api("GET", "/api/language")["language"] == "en", "应用把界面语言告诉服务端")
    else:
        ctx.api("PUT", "/api/language", {"language": "en"})
    for n in ("next-command", "next-url"):
        ctx.api("POST", f"/api/library/mcp/{ids[n]}/warm")
        text = wait(lambda: status(n, "en"), f"{n} 重新准备完")
        c("The server wants MCP version “2027-03-30”" in text, f"换成英文后重新准备，{n} 的原因是英文（{text}）")
    if ctx.app:
        shot(ctx, c, "library-mcp-eras-en", "应用：英文界面的资源库画出来了（library-mcp-eras-en.png）", "open settings:library:mcp")
        unfold(ctx)
        shot(ctx, c, "library-mcp-eras-en-open", "应用：英文界面点开的服务器画出来了（library-mcp-eras-en-open.png）")

    # An agent calls each; then each server's other side comes with nothing changed in the library.
    team = ctx.team("mcp-eras")
    goal = team.run("查资料")
    goal.lead()
    listed = [json.loads(line[4:]) for line in team.fake.calls().splitlines() if line.startswith("mcp ")]
    router = Mcp(next(s["url"] for one in listed for s in one if s["name"] == "janus-mcp-router"))

    def echo(name):
        open(file(name, "log"), "w").close()
        text, err = router.call("call_tool", {"name": f"{name}__echo", "arguments": {"text": f" {name} 发布 "}})
        with open(file(name, "log")) as f:
            return not err and text == f" {name} 发布 ", f.read().splitlines().count("ran echo")
    got = {n: echo(n) for n in usable}
    c(all(g == (True, 1) for g in got.values()), f"四个服务器的工具都调用得到，各执行一次（{got}）")
    becomes("new-url", "legacy")
    becomes("old-url", "modern")
    got = {n: echo(n) for n in ("new-url", "old-url")}
    c(all(g == (True, 1) for g in got.values()) and (era("new-url"), era("old-url")) == ("legacy", "modern"),
      f"对方退回和升级后，对话里的下一次调用照常成功，只执行一次（{got}，记成 {era('new-url')}、{era('old-url')}）")
    goal.finish()
