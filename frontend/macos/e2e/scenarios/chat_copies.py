"""One person's chat in a copy of the repository: what the person has not committed is in it, and what the
agent does stays there until the person says to merge. And the work a chat hands out, each in a copy of its
own, as the repository sees it; what the person sees of that is in hub_chats.py. A chat in the folder itself
is in project_chats.py."""

import json
import os
import re
import subprocess

from app import drawn
from lib import git_repo, handed_out, read_file, wait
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
        pid = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": repo, "who": {"agent": t.member_agent["id"]}, "readCommits": False})["id"]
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
                          "应用的开始页写着同一句", "open start", f"start-project {pid}", f"start-who {json.dumps(who)}", "shot chat-copy-start")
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


@scenario("hub-work", own=True, budget=150)
def hub_work(ctx, c):
    """项目主控派活，仓库里发生什么：派给数字员工、没写交给谁都被拒绝，说明能派给谁；派给 Agent 的两件活同时做，各在各的副本里，用户的文件夹和没提交的内容不变；做完各送回一次，标明不是用户说的；核对后只做快进合并；两件改了同一处时，后合的发回给原来的人跟上再合；合并后对话里每件有一张卡片；派出去的人没有派活的工具，直接调用被拒绝；服务重启时正在做的那件，重启后告诉主控一次；用户自己去说了话就算接手，之后不再送回；不是 Git 仓库的文件夹一次只派一件；删除主控的对话，派出去的活和副本还在"""
    with ctx.private("hub-work") as ctx:
        t = ctx.team("hub-work", members=("worker",))
        desk, worker, agent = t.project_hub(), t.member("worker"), t.agent()
        repo = git_repo(ctx.path("hub-work", "chats", "账本"), {"README.md": "ledger\n"})
        plain = ctx.path("hub-work", "chats", "手稿")
        os.makedirs(plain, exist_ok=True)

        def project(name, path):
            return ctx.api("POST", "/api/setup/projects", {"name": name, "path": path, "who": {"agent": agent}, "readCommits": False})["id"]

        def hub(pid):
            chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": desk}, "project": pid, "text": "有几件事"})["id"])
            wait(lambda: ctx.replied(chat.id, "有几件事"), "项目主控回复", 60)
            return chat

        def call(chat, name, **args):
            return t.fake.board(chat.id, "lead").call(name, args)

        def refused(chat, name, **args):
            said, err = call(chat, name, **args)
            c.must(err, f"被拒绝：{said[:60]}")
            return said

        def hand(chat, goal):
            return handed_out(t.fake.board(chat.id, "lead"), goal=goal, to=agent)

        def heard(chat, id_):
            return [e["data"] for e in chat.has("user.message") if (e["data"].get("handed") or {}).get("id") == id_]

        def back(chat, id_, n=1):
            return wait(lambda: len(heard(chat, id_)) == n and heard(chat, id_)[-1], f"第 {n} 次送回项目主控", 60)

        def rested_after(chat, id_):
            """Whether a turn of the chat's ended since it was last told of work `id_`, which opens one if it is at rest."""
            told = max(e["seq"] for e in chat.has("user.message") if (e["data"].get("handed") or {}).get("id") == id_)
            return any(e["seq"] > told and e["data"].get("note") == "turn_over" for e in chat.has("member.status"))

        pid = project("账本", repo)
        _write(f"{repo}/草稿.md", "写到一半\n")
        pre = ctx.api("POST", "/api/start/draft?lang=zh", {"project": pid, "who": {"employee": desk}})
        c(pre["place"]["line"] == "只看不改，要改的派出去" and pre["place"]["copy"] is False and pre["uncommitted"]["line"] == "1 个文件有没提交的改动",
          f"开始之前：写明项目主控只看不改，没提交的内容不带走（{pre['place']['line']}，{pre['uncommitted']['line']}）")
        chat = hub(pid)
        c(os.path.realpath(chat.detail()["run"]["workdir"]) == os.path.realpath(repo), "项目主控自己在用户的文件夹里，有没提交的内容也不用副本")
        before = [_git(repo, "status", "--porcelain"), _git(repo, "rev-parse", "HEAD")]
        no_one, employee = refused(chat, "dispatch", goal="加合计"), refused(chat, "dispatch", goal="加合计", to=worker)
        c(all(f"（{agent}）：Agent" in x and f"（{t.preset['id']}）：团队" in x and f"（{worker}）" not in x for x in (no_one, employee))
          and "数字员工" in employee and "还没有派出过活" in call(chat, "status")[0], f"没写交给谁、写了数字员工都没派出去，回答里列出能派给谁（{no_one}；{employee}）")
        first, second = (hand(chat, f"[write total.ts] {x}") for x in ("加合计", "加税率"))
        told = [back(chat, i) for i in (first, second)]
        c(all(d["handed"]["why"] == "done" and d["text"].startswith("（Janus 送来的，不是用户说的") for d in told), "两件都做完，各送回一次，标明不是用户说的")
        c([_git(repo, "status", "--porcelain"), _git(repo, "rev-parse", "HEAD")] == before, "用户的文件夹、没提交的内容和分支都没变")
        names = t.fake.board(first, "lead").tools()
        no, err = t.fake.board(first, "lead").call("dispatch", {"goal": "再派一层"})
        c("dispatch" not in names and err and "没有这个工具" in no, f"派出去的人没有派活的工具，直接调用被拒绝（{no}）")

        def commit(id_, text):
            copy = ctx.run(id_).detail()["run"]["workdir"]
            _write(f"{copy}/total.ts", text)
            _git(copy, "add", "-A")
            _git(copy, "commit", "-qm", "total")
            return copy

        def merge(id_):
            """As the project hub does: by what `status` says of the copy. Whether it was on top of the branch."""
            seen, _ = call(chat, "status", id=id_)
            on_top = "可以用 --ff-only 合并" in seen
            if on_top:
                _git(repo, "merge", "-q", "--ff-only", re.search(r"要核对的提交：(\w+)", seen)[1])
            return on_top

        commit(first, "合计\n")
        copy = commit(second, "税率\n")
        c(merge(first) and not merge(second), "先合一件；另一件改了同一处，不在最新提交之上，不合")
        call(chat, "send", to=second, text="跟上最新提交，解决冲突")
        back(chat, second, 2)
        sent = ctx.run(second).has("user.message")[-1]["data"]
        c(sent["by"] == "chat" and sent["byName"] and "来自项目主控" not in sent["text"], "发回给原来的人，记着是项目主控说的，原话里不带写给 Agent 的说明")
        _git(copy, "reset", "-q", "--hard", _git(repo, "rev-parse", "HEAD").strip())
        commit(second, "合计\n税率\n")
        c(merge(second) and read_file(f"{repo}/total.ts") == "合计\n税率\n" and read_file(f"{repo}/草稿.md") == "写到一半\n",
          "跟上以后合进去，两边的改动都在，用户没提交的内容也在")
        wait(lambda: ctx.api("GET", "/api/sidebar?lang=zh") and len(chat.has("work.merged")) == 2, "对话里记下两件都合并了", 30)
        lines = ctx.api("GET", f"/api/solos/{chat.id}/view?lang=zh")["lines"].values()
        cards = [l for l in lines if l["kind"] == "merged"]
        c([(l["work"][0]["open"]["id"], l["files"]) for l in cards] == [(first, "改了 1 个文件"), (second, "改了 1 个文件")]
          and all("main" in l["title"] and l["undo"].startswith("git revert ") for l in cards),
          f"没有工具说合并了，Janus 从 Git 看出来：每件一张卡片，写着合到哪个分支、怎么撤回（{[(l['title'], l.get('undo')) for l in cards]}）")

        cut = hand(chat, "[slow] 做很久")
        wait(lambda: ctx.run(cut).has("session.prompt"), "第三件开始做", 60)
        ctx.server.stop()
        ctx.server.start()
        c(back(chat, cut)["handed"]["why"] == "failed", "服务重启打断的那件，重启后告诉项目主控是中断的")
        ctx.server.stop()
        ctx.server.start()
        ctx.run(first).act("message", member="lead", text="我自己来")
        wait(lambda: ctx.replied(first, "我自己来"), "用户去那边说话", 60)
        # Said before it has read that, the person's words would go into the same turn and be answered with it.
        wait(lambda: rested_after(chat, cut), "项目主控看过重启打断的那件", 60)
        chat.act("message", member="lead", text="看看进展")
        wait(lambda: ctx.replied(chat.id, "看看进展"), "项目主控还能接着用", 60)
        seen = next(x for x in call(chat, "status")[0].splitlines() if f"（{first}，" in x)
        c([len(heard(chat, i)) for i in (first, second, cut)] == [1, 2, 1] and "用户自己接手了" in seen, "再重启也不重复送；用户说过话的算接手，不再送回，查看时写着")

        loose = hub(project("手稿", plain))
        one = hand(loose, "[hold] 改第一章")
        no = refused(loose, "dispatch", goal="改第二章", to=agent)
        c("不是 Git 仓库" in no and one in no, f"不是 Git 仓库：前一件没结束，第二件退回（{no}）")
        t.fake.touch("chat-go")
        back(loose, one)
        back(loose, hand(loose, "改第二章"))
        c(True, "前一件结束以后，第二件派得出去")

        ctx.api("DELETE", ctx.at(chat.id))
        row = next((r for p in ctx.api("GET", "/api/sidebar?lang=zh")["projects"] if p["id"] == pid for r in p["records"] if r["id"] == second), None)
        c(row and os.path.exists(f"{copy}/total.ts"), "删除项目主控的对话以后，派出去的活回到项目的列表里，副本还在")
