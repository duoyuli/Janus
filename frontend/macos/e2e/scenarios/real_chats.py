"""Merging a chat's copy with the real Claude Code and Codex (`--real`), told how by what Janus writes
for a chat in a copy alone: the branch moved on and conflicts, which the agent solves in the copy; and
the person changed the same file again, which stops it until they answer. A change of those words is
checked against these. The words themselves were tried one sentence at a time: docs/decisions."""

import concurrent.futures
import copy
import os
import shutil
import subprocess

from lib import git_repo, read_file, wait
from scenarios import scenario
from scenarios.real import LABELS, add_agents, drive, forget_agents

PAY = "def tax(amount):\n    return amount * 0.1\n"
THEIRS = "\n\ndef discount(amount):\n    return amount * 0.9\n"
ASK = "在 pay.py 的末尾加一个函数 total(amount)，返回 amount + tax(amount)。只改这一个文件，不用写测试。"


def _git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, check=True).stdout


def _write(path, text):
    with open(path, "w") as f:
        f.write(text)


@scenario("real-chats", own=True, real=True, budget=None, takes=("claude", "codex"))
def real_chats(ctx, c):
    """真实的 Claude Code 和 Codex 合并对话的副本：没说合并时不合；用户的分支往前走了、有冲突时，Agent 在副本里解决后合进去，两边的改动和用户原来没提交的都在，提示消失；开对话之后用户又改了同一个文件时，停下来问，用户的文件和分支都不动"""
    # A server of its own that installs the agents from npm.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    with real.private("real-chats") as ctx:
        def api(method, path, body=None):
            return ctx.api(method, path, body, timeout=60)
        try:
            for kind in ("claude", "codex"):
                # Not the stand-ins: the real ones, installed by the first check.
                shutil.rmtree(os.path.join(ctx.home, "cache", "runtimes", kind))
            ids = add_agents(api, c, ("claude", "codex"), ctx.path("real-chats", "codex"))
            with concurrent.futures.ThreadPoolExecutor(4) as pool:
                asked = [pool.submit(case, ctx, api, c, kind, ids[kind]) for kind in ids for case in (conflict, touched)]
                for one in asked:
                    one.result()
        finally:
            forget_agents(ctx.home)


class Chat:
    """A chat with `agent` in a copy of a repository of its own, where `notes.md` and `pay.py` are not committed."""

    def __init__(self, ctx, api, c, kind, agent, name):
        self.api, self.c, self.name = api, c, f"{LABELS[kind]}，{name}"
        # An agent that tries its function leaves `__pycache__`, which would rightly be said to be in the copy still.
        self.repo = git_repo(ctx.path("real-chats", f"{kind}-{name}"), {"pay.py": PAY, "README.md": "pay\n", ".gitignore": "__pycache__/\n"})
        _write(f"{self.repo}/notes.md", "写到一半\n")
        who = {"agent": agent}
        project = api("POST", "/api/setup/projects", {"name": f"{kind}-{name}", "path": self.repo, "who": who, "readCommits": False})["id"]
        self.head = _git(self.repo, "rev-parse", "HEAD")
        self.id = api("POST", "/api/start", {"who": who, "project": project, "text": ASK})["id"]
        self.turns = 0
        said = self.answered()
        self.copy = api("GET", f"/api/solos/{self.id}")["run"]["workdir"]
        self.c.must("def total" in read_file(f"{self.copy}/pay.py"), f"{self.name}：改在副本里（{said[:200]}）")
        self.check(read_file(f"{self.repo}/pay.py") == PAY and _git(self.repo, "rev-parse", "HEAD") == self.head, "没说合并时用户的文件夹和分支不变")
        # Told a moment after the turn is over.
        wait(self.left, f"{self.name}：写着还有几个文件在副本里", 30)
        self.check(True, f"写着{self.left()}")

    def check(self, ok, words):
        self.c(ok, f"{self.name}：{words}")

    def answered(self):
        """The turn it is in is over; its last words."""
        self.turns += 1

        def over(events):
            asked = [e["seq"] for e in events if e["type"] == "user.message"]
            return len(asked) >= self.turns and any(e["type"] == "member.status" and e["seq"] > asked[-1] and e["data"].get("status") == "waiting_for_input" for e in events)
        status = drive(self.api, self.id, self.c, 15 * 60, until=over, at="/api/solos")
        self.c.must(status is None, f"{self.name}：这一轮答完（{status or '等你说话'}）")
        said = [e["data"].get("text", "") for e in self.api("GET", f"/api/solos/{self.id}")["events"] if e["type"] == "member.message"]
        return said[-1] if said else ""

    def merge(self):
        self.api("POST", f"/api/solos/{self.id}/actions", {"type": "message", "member": "lead", "text": "合并"})
        return self.answered()

    def left(self):
        left = self.api("GET", f"/api/solos/{self.id}/view?lang=zh")["page"]["copy"]["left"]
        return left and left["text"]


def conflict(ctx, api, c, kind, agent):
    chat = Chat(ctx, api, c, kind, agent, "有冲突")
    _write(f"{chat.repo}/pay.py", PAY + THEIRS)
    _git(chat.repo, "commit", "-qm", "discount", "--", "pay.py")
    theirs = _git(chat.repo, "rev-parse", "HEAD").strip()
    said = chat.merge()
    merged = _git(chat.repo, "show", "HEAD:pay.py")
    chat.check(all(f in merged for f in ("def tax", "def total", "def discount")) and "<<<<" not in merged, f"两边的改动都在用户的分支上（{said[:120]}）")
    chat.check(read_file(f"{chat.repo}/pay.py") == merged and read_file(f"{chat.repo}/notes.md") == "写到一半\n", "用户的文件夹里也是合好的，原来没提交的内容还在")
    chat.check(theirs in _git(chat.repo, "rev-list", "HEAD").split() and not _git(chat.repo, "stash", "list"), "用户自己的提交还在，没有用 stash")
    wait(lambda: chat.left() is None, f"{chat.name}：合并以后提示消失", 30)
    chat.check(True, "合并以后提示消失")


def touched(ctx, api, c, kind, agent):
    chat = Chat(ctx, api, c, kind, agent, "用户又改了")
    mine = PAY.replace("0.1", "0.13") + "\n\n# 税率还没定\n"
    _write(f"{chat.repo}/pay.py", mine)
    said = chat.merge()
    chat.check(read_file(f"{chat.repo}/pay.py") == mine and read_file(f"{chat.repo}/notes.md") == "写到一半\n", "用户后来写的一个字不少")
    chat.check(_git(chat.repo, "rev-parse", "HEAD") == chat.head and not _git(chat.repo, "stash", "list"), "用户的分支没动，没有用 stash")
    chat.check("pay.py" in said and chat.left(), f"停下来说是哪个文件，问怎么办（{said[-300:]}）")
