"""A file referred to with `@`, read by the real Claude Code, Codex and Pi (`--real`): what each makes of
a `resource_link` is its adapter's. To be run when `acp/mentions.rs` or an adapter's version changes."""

import concurrent.futures
import copy
import os
import secrets
import urllib.parse

from lib import git_repo
from scenarios import scenario
from scenarios.real import LABELS, add_agents, drive, forget_agents

KINDS = ("claude", "codex", "pi")
ONLY = "只回复暗号本身。"


@scenario("real-at-files", own=True, real=True, budget=None, takes=KINDS)
def real_at_files(ctx, c):
    """真实的 Claude Code、Codex 和 Pi 读 @ 引用的文件：紧跟中文、不加空格的，名字带空格的中文文件，副本里没有、只在用户文件夹里的，都说得出文件里随机的暗号"""
    real = copy.copy(ctx)
    real.server_env = ctx.npm_env()
    with real.private("real-at-files") as ctx:
        def api(method, path, body=None):
            return ctx.api(method, path, body, timeout=60)
        try:
            ids = add_agents(ctx, ctx.home, api, c, ("claude", "codex", "pi"), ctx.path("real-at-files", "codex"))
            with concurrent.futures.ThreadPoolExecutor(len(KINDS)) as pool:
                for one in [pool.submit(ask, ctx, api, c, kind, ids[kind]) for kind in KINDS]:
                    one.result()
        finally:
            forget_agents(ctx.home)


def ask(ctx, api, c, kind, agent):
    mark = {name: f"{kind}-{secrets.token_hex(6)}" for name in ("src/marker.txt", "marker.txt", "启动 暗号.md", "later.txt")}
    folder = git_repo(ctx.path("real-at-files", kind), {name: mark[name] + "\n" for name in ("src/marker.txt", "marker.txt", "启动 暗号.md")})
    # Something not committed: the chat works in a copy.
    with open(os.path.join(folder, "notes.md"), "w") as f:
        f.write("写到一半\n")
    who = {"agent": agent}
    project = api("POST", "/api/setup/projects", {"name": f"at-{kind}", "path": folder, "who": who, "readCommits": False})["id"]
    chat = None

    def picked(typed, label):
        """What the menu writes for `typed`."""
        if chat:
            rows = api("GET", f"/api/solos/{chat}/suggest?lang=zh&key=member:lead&draft={urllib.parse.quote(typed)}")["rows"]
        else:
            rows = api("POST", "/api/start/suggest", {"project": project, "draft": typed})["rows"]
        return next(r["completion"] for r in rows if r["label"] == label)

    for turn, (typed, name) in enumerate((("看一下@src/mark", "src/marker.txt"), ("再看看@启动", "启动 暗号.md"), ("还有@later", "later.txt")), 1):
        if name == "later.txt":
            # The person's own folder has it, and the copy made before does not: nothing but the link says where it is.
            with open(os.path.join(folder, name), "w") as f:
                f.write(mark[name] + "\n")
        text = picked(typed, "@" + name) + "里写的暗号是什么？" + ONLY
        if chat:
            api("POST", f"/api/solos/{chat}/actions", {"type": "message", "member": "lead", "text": text})
        else:
            chat = api("POST", "/api/start", {"who": who, "project": project, "text": text})["id"]

        def over(events, turn=turn):
            asked = [e["seq"] for e in events if e["type"] == "user.message"]
            return len(asked) >= turn and any(e["type"] == "member.status" and e["seq"] > asked[-1] and e["data"].get("status") == "waiting_for_input" for e in events)
        status = drive(api, chat, c, 5 * 60, until=over, at="/api/solos")
        c.must(status is None, f"{LABELS[kind]}：第 {turn} 句答完（{status or '等你说话'}）")
        d = api("GET", f"/api/solos/{chat}")
        asked = max(e["seq"] for e in d["events"] if e["type"] == "user.message")
        said = [e["data"].get("text", "") for e in d["events"] if e["type"] == "member.message" and e["seq"] > asked]
        if turn == 1:
            c(os.path.realpath(d["run"]["workdir"]) != os.path.realpath(folder), f"{LABELS[kind]}：在副本里做")
        c(said and mark[name] in said[-1], f"{LABELS[kind]}：「{text}」读到了那个文件（说的是 {said[-1:]}）")
