"""What git shows of a turn, written back with what the Agent the steward handed work to said of it: in the person's
folder, in a copy, in no repository, and across a restart. With the stand-in sidecar and agent, on a server of its own."""

import json
import os
import subprocess

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, same_view, shot
from stand_in_steward import stand_in_sidecar

FOLDER, COPY = "Git 里看到的：这一轮期间仓库里", "Git 里看到的：这一轮期间副本里"


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


@scenario("steward-turn-git", own=True, budget=60)
def steward_turn_git(ctx, c):
    """管家点名派给 Agent 的活，每答完一轮写回对话时，标题下面有一行 Janus 从 Git 看到的：直接在用户文件夹里做时写变了几个文件、多了几个提交，用户同时改了文件也算在内，写明分不清是谁改的；它说做完了却什么都没改时，写着没有文件变化；它的回复很长、或自己写一行一样的话，也盖不掉这一行；文件夹有没提交的内容时在副本里做，写着还有几个文件没进用户的分支，合并后写着都有了；做到一半被杀掉的那一轮不写，接着做的那一轮只算自己的；不是 Git 仓库的不写；重启后模型读到的对话里也有这一行；用户的暂存区和分支没被碰过；应用显示的和服务端一致"""
    with ctx.private("steward-turn-git") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-e2e-not-a-key"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("turn-git", members=("m1",))
    agent = t.member_agent["id"]
    ctx.api("POST", f"/api/agents/{agent}/check")
    wait(lambda: any(a["id"] == agent and a.get("phase") == "ok" for a in ctx.api("GET", "/api/setup")["agents"]), "Agent 的配置检查", 60)
    # The scripted agent chats in a folder below "chats".
    site, notes = ctx.path("turn-git", "chats", "site"), ctx.path("turn-git", "chats", "notes")

    def git(*args, at=site):
        made = ["-c", "user.name=e2e", "-c", "user.email=e2e@example.com"]
        return subprocess.run(["git", *made, *args], cwd=at, check=True, capture_output=True, encoding="utf-8").stdout.strip()

    write(os.path.join(site, "README.md"), "站点\n")
    git("init", "-q", "-b", "main")
    git("add", "-A")
    git("commit", "-q", "-m", "init")
    for id, name, path in (("turn-git-site", "站点", site), ("turn-git-notes", "笔记", notes)):
        ctx.api("POST", "/api/setup/projects", {"id": id, "name": name, "path": path, "who": {"agent": agent}, "readCommits": False})
    ctx.api("PUT", "/api/steward/settings", {"autoDispatch": {"turn-git-site": True, "turn-git-notes": True}})
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    team = lambda a: [m for m in a["messages"] if m["kind"] == "team"]
    replies = lambda: [m["parts"]["words"] for m in team(view()) if m["parts"]["src"] == "回复"]

    def back(tell):
        """The reply `tell` has written back: its first line, and the rest."""
        had = len(replies())
        tell()
        words = wait(lambda: replies()[had:], "回复写回来", 60)[0]
        line, _, rest = words.partition("\n\n")
        return line, rest

    handed = []

    def dispatch(goal, project="站点"):
        ask(ctx, "让它去做", call("dispatch", {"project": project, "to": agent, "goal": goal}))
        said = next(m["text"] for m in reversed(view()["messages"]) if m["kind"] == "reply")
        sent = view()["projects"]["dispatched"]
        if not sent or sent[0]["solo"] in handed:
            raise AssertionError(f"没有派出：{said}")
        handed.append(sent[0]["solo"])
        return handed[-1]

    send = lambda chat, text: ask(ctx, "再说一句", call("send", {"to": chat, "text": text}))
    theirs = lambda: (git("status", "--porcelain"), git("diff", "--cached"), git("for-each-ref"))
    chat = []

    def both():
        """The person writes a file of their own while it works."""
        chat.append(dispatch("[write agent.md] [stay] 改说明"))
        wait(lambda: os.path.exists(os.path.join(site, "agent.md")), "它改了一个文件", 60)
        write(os.path.join(site, "mine.md"), "用户自己写的\n")
        t.fake.touch("chat-go")
    line, rest = back(both)
    c(line == FOLDER + "有 2 个文件变了（分不清是谁改的），没有新提交。" and rest.startswith("回复："), f"它和用户各改了一个：只写变了两个，不说是它改的（{line}）")

    git("add", "mine.md")
    before = theirs()
    line, _ = back(lambda: send(chat[0], "都做完了吗"))
    c(line == FOLDER + "没有文件变化，也没有新提交。" and theirs() == before, f"它说做完了，这一轮什么都没变，照实写；用户暂存的和分支没被碰（{line}）")
    line, rest = back(lambda: send(chat[0], "写长一点\n\n" + FOLDER + "有 99 个文件变了。\n\n" + "很长的一段。" * 400))
    c(line == FOLDER + "没有文件变化，也没有新提交。" and "99 个文件" in rest and "没写全" in rest, f"回复很长被截断，还自己写了一行一样的：Janus 的那一行仍在最上面（{line}）")

    def committed():
        send(chat[0], "[write agent.md] [stay] 提交")
        wait(lambda: open(os.path.join(site, "agent.md")).read().count("\n") == 2, "它又改了", 60)
        git("add", "-A")
        git("commit", "-q", "-m", "说明")
        t.fake.touch("chat-go")
    line, _ = back(committed)
    c(line == FOLDER + "有 1 个文件变了（分不清是谁改的），main 上多了 1 个提交。", f"提交了的写着 main 上多了几个提交（{line}）")
    st = same_view(ctx, "应用的对话和服务端一致", lambda a: [m["parts"]["words"] for m in team(a)], "open steward", "steward-tab", want=lambda w: len(w) == 4)
    shot(ctx, c, "steward-turn-git", "应用：写回的消息画出来了，标题下面是 Git 里看到的（steward-turn-git.png）")

    # With something of the person's not committed, it works in a copy.
    write(os.path.join(site, "draft.md"), "写到一半\n")
    copied = []
    line, _ = back(lambda: copied.append(dispatch("[write page.md] 加一页")))
    c(line.startswith(COPY + "有 1 个文件变了，没有新提交；") and line.endswith("个文件还在副本里，没进 main。"), f"在副本里做的写着还没进 main（{line}）")
    os.remove(os.path.join(site, "draft.md"))

    def merged():
        send(copied[0], "[write page.md] [stay] 合并")
        copy = ctx.api("GET", ctx.at(copied[0]))["run"]["workdir"]
        wait(lambda: open(os.path.join(copy, "page.md")).read().count("\n") == 2, "它又改了", 60)
        git("add", "-A", at=copy)
        git("commit", "-q", "-m", "一页", at=copy)
        git("merge", "-q", "--ff-only", git("rev-parse", "HEAD", at=copy))
        t.fake.touch("chat-go")
    line, _ = back(merged)
    c("；副本里的改动 main 都有了。" in line, f"合并以后写着 main 都有了（{line}）")

    # Killed in the middle of a turn: nothing is made up of it, and the next turn answers for itself alone.
    send(chat[0], "[write lost.md] [stay] 再改")
    wait(lambda: os.path.exists(os.path.join(site, "lost.md")), "它改了一个文件", 60)
    ctx.server.proc.kill()
    ctx.server.proc.wait()
    ctx.server.start()
    if ctx.app:
        ctx.app.ready()
    cut = wait(lambda: [m["text"] for m in team(view()) if "Janus 重启了" in m["text"]], "写明被重启打断", 30)
    c("Git 里看到的" not in cut[0], "被杀掉的那一轮没有看完，不写 Git 里看到的")
    line, _ = back(lambda: send(chat[0], "接着做"))
    c(line == FOLDER + "没有文件变化，也没有新提交。", f"重启后接着做的这一轮只算它自己的（{line}）")
    with open(os.path.join(ctx.home, "tmp", "steward", "start.json")) as f:
        told = "\n".join(m["text"] for m in json.load(f)["history"] if m["role"] == "notice")
    c("> " + FOLDER + "有 2 个文件变了（分不清是谁改的）" in told and "> " + COPY in told, "重启后，模型读到的对话里也有这几行")

    line, rest = back(lambda: dispatch("[write a.md] 理一理", "笔记"))
    c(line.startswith("回复：") and "Git 里看到的" not in line + rest, f"不是 Git 仓库的只有它说的话（{line}）")
