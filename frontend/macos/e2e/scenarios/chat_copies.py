"""One person's chat in a copy of the repository: what the person has not committed is in it, and what the
agent does stays there until the person says to merge. A chat in the folder itself is in project_chats.py."""

import os
import subprocess

from app import drawn
from lib import git_repo, read_file, wait
from scenarios import listed, scenario


def _git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, check=True).stdout


def _write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


@scenario("chat-copies", own=True, budget=120)
def chat_copies(ctx, c):
    """文件夹里有没提交的内容时，一个人的对话在副本里做：开始前写明在哪改、为什么、那些内容也带上；Agent 看得到它们，用户的文件夹、暂存区和分支不变；改了没合并时，输入框上方和侧栏写着还有几个文件没进分支，点开的改动分成「它改的」和「你原来没提交、带进来的」；用户在终端里合并也认得出，提示消失，再改又出现；重启后还在原来的副本里；同一个文件夹里又开的对话直接改；删除没合并的对话，改动先存成补丁"""
    with ctx.private("chat-copies") as ctx:
        t = ctx.team("chat-copies", members=("m1",))
        who = {"employee": t.member("m1")}
        repo = git_repo(ctx.path("chat-copies", "chats", "账本 ledger"), {"README.md": "ledger\n", "pay.ts": "const tax = 1\n"})
        pid = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": repo, "who": who, "readCommits": False})["id"]
        _write(f"{repo}/pay.ts", "const tax = 2\n")
        _git(repo, "add", "pay.ts")
        _write(f"{repo}/笔记/草稿.md", "写到一半\n")
        branch = _git(repo, "branch", "--show-current").strip()

        def theirs():
            return [_git(repo, *a) for a in (["status", "--porcelain"], ["diff", "--cached"], ["for-each-ref"])]

        before = theirs()
        pre = ctx.api("POST", "/api/start/draft?lang=zh", {"project": pid, "who": who})
        c(pre["place"]["copy"] is True and pre["place"]["line"] == "在副本里改，因为有 2 个文件没提交"
          and pre["uncommitted"]["line"] == "这 2 个文件也带上" and pre["uncommitted"]["canCarry"] is False,
          f"开始之前：写明在副本里改、为什么，那些内容也带上（{pre['place']['line']}，{pre['uncommitted']['line']}）")
        text = "[write total.ts] 加一个合计"
        if ctx.app:
            ctx.app.until(lambda s: s["start"]["project"] == pid and s["start"]["place"] == pre["place"]["line"] and s["start"]["uncommitted"] == pre["uncommitted"]["line"],
                          "应用的开始页写着同一句", "open start", f"start-project {pid}", "shot chat-copy-start")
            c(drawn(ctx.app.picture("chat-copy-start")), "应用：开始页画出来了（chat-copy-start.png）")
        chat = ctx.run(ctx.api("POST", "/api/start", {"who": who, "project": pid, "text": text})["id"])
        wait(lambda: ctx.replied(chat.id, text), "Agent 回复并改了文件", 60)
        copy = chat.detail()["run"]["workdir"]
        c(copy != os.path.realpath(repo) and read_file(f"{copy}/pay.ts") == "const tax = 2\n" and read_file(f"{copy}/笔记/草稿.md") == "写到一半\n",
          "对话在副本里做，看得到用户没提交的改动和新文件")
        c(theirs() == before, "用户的文件夹、暂存区和分支都没变")

        def left(n):
            last = wait(lambda: (lambda e: e and e[-1]["data"]["files"] == n and e[-1])(chat.has("chat.changes")), f"还有 {n} 个文件没进分支", 60)
            view = ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")["page"]["copy"]
            row = next(r for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] if p["id"] == pid for r in p["records"] if r["id"] == chat.id)
            words = f"{n} 个文件还在副本里，没进 {branch}" if n else None
            c((view["left"] or {}).get("text") == words and (row["inCopy"] or {}).get("files", 0) == n, f"服务端写着：{words or '都合进去了，不再提示'}")
            if ctx.app:
                ctx.ui(c, chat.id, lambda r, s: r["copy"] == {"note": "在副本里改", "left": words} and listed(s, pid)[chat.id]["inCopy"] == n,
                       f"输入框上方和侧栏写着{words or '没有要合并的'}")
            return last

        left(3)
        if ctx.app:
            for look in ("light", "dark"):
                ctx.app.do(f"appearance {look}", f"open solo:{chat.id}", f"shot chat-copy-{look}")
                st = ctx.app.until(lambda s: s["run"]["changes"], "点开那一行看改动", "click 看改动")
                ctx.app.do(f"shot chat-copy-changes-{look}")
                c([(g["title"], g["files"]) for g in st["run"]["changes"]] == [("它改的 1 个", ["total.ts"]), ("你原来没提交、带进来的 2 个", ["pay.ts", "笔记/草稿.md"])],
                  f"应用：改动分成两组（{st['run']['changes']}）")
                c(drawn(ctx.app.picture(f"chat-copy-{look}")) and drawn(ctx.app.picture(f"chat-copy-changes-{look}")), f"应用：{look} 画出来了（chat-copy-{look}.png）")
            ctx.app.do("appearance system")
        chat.act("message", member="lead", text="先这样")
        wait(lambda: ctx.replied(chat.id, "先这样"), "接着聊", 60)
        c(theirs() == before, "没说合并时，不合并")

        ctx.server.stop()
        ctx.server.start()
        chat.act("message", member="lead", text="[write more.ts] 重启后接着改")
        wait(lambda: ctx.replied(chat.id, "[write more.ts] 重启后接着改"), "重启后接着做", 60)
        c(chat.detail()["run"]["workdir"] == copy and os.path.exists(f"{copy}/more.ts") and os.path.exists(f"{copy}/total.ts") and not os.path.exists(f"{repo}/more.ts"),
          "重启以后，对话还在原来的副本里")
        left(4)

        # Merged as the system layer tells the agent to, here in a terminal: Janus tells from git, not from who did it.
        _git(copy, "add", "-A")
        _git(copy, "commit", "-qm", "total")
        os.remove(f"{repo}/笔记/草稿.md")
        _git(repo, "checkout", "-q", "HEAD", "--", "pay.ts")
        _git(repo, "merge", "-q", "--ff-only", _git(copy, "rev-parse", "HEAD").strip())
        wait(lambda: ctx.api("GET", "/api/sidebar") and chat.has("chat.changes")[-1]["data"]["files"] == 0, "在终端里合并以后，再看侧栏就认出来", 30)
        left(0)
        c(_git(repo, "status", "--porcelain") == "" and read_file(f"{repo}/pay.ts") == "const tax = 2\n" and os.path.exists(f"{repo}/total.ts"), "改动和原来没提交的内容都在用户的分支上")
        chat.act("message", member="lead", text="[write total.ts] 再改一处")
        wait(lambda: ctx.replied(chat.id, "[write total.ts] 再改一处"), "合并以后接着改", 60)
        left(1)

        second = ctx.run(ctx.api("POST", "/api/start", {"who": who, "project": pid, "text": "[write side.ts] 另一件"})["id"])
        wait(lambda: ctx.replied(second.id, "[write side.ts] 另一件"), "另一个对话", 60)
        c(os.path.realpath(second.detail()["run"]["workdir"]) == os.path.realpath(repo) and os.path.exists(f"{repo}/side.ts"), "文件夹干净了，新开的对话直接改")

        patch = os.path.join(ctx.home, "data", "deleted-runs", f"{chat.id}.patch")
        words = ctx.api("GET", f"/api/setup/projects/{pid}/deletion?lang=zh")["warnings"]
        c(any("还没合进你的分支" in w for w in words), f"删项目之前写明有改动没合并（{words}）")
        said = ctx.api("DELETE", ctx.at(chat.id)).get("note")
        c(os.path.exists(patch) and "total.ts" in read_file(patch) and patch in (said or "") and not os.path.exists(copy), f"删除没合并的对话：改动先存成补丁，写明在哪（{said}）")
        c(len(_git(repo, "worktree", "list").splitlines()) == 1 and os.path.exists(f"{repo}/side.ts"), "副本清掉了，用户的文件夹没动")
