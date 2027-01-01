"""An earlier chat with the real Claude Code, Codex and Pi, gone back into after Janus restarts (`--real`): what each
remembers, and what it says of a session that is gone, is its runtime's. To be run when `reopen.rs` or an agent's
version changes."""

import concurrent.futures
import copy
import os
import secrets
import shutil

from lib import wait
from scenarios import scenario
from scenarios.real import LABELS, add_agents, forget_agents

KINDS = ("claude", "codex", "pi")
ASK = "我最开始告诉你的暗号是什么？不要用任何工具，只回复暗号本身。"


@scenario("real-reopened", own=True, real=True, budget=None, takes=KINDS)
def real_reopened(ctx, c):
    """真实的 Claude Code、Codex 和 Pi 重开旧对话：服务重启后回到原来的会话，说得出之前的暗号；会话记录删掉以后换新会话，对话里写明，仍说得出最近对话里的暗号"""
    real = copy.copy(ctx)
    real.server_env = ctx.npm_env()
    with real.private("real-reopened") as ctx:
        def api(method, path, body=None):
            return ctx.api(method, path, body, timeout=60)

        def each(f):
            with concurrent.futures.ThreadPoolExecutor(len(KINDS)) as pool:
                return dict(zip(KINDS, pool.map(f, KINDS)))
        try:
            ids = add_agents(ctx, ctx.home, api, c, ("claude", "codex", "pi"), ctx.path("real-reopened", "codex"))
            word = {kind: f"{kind}-{secrets.token_hex(4)}" for kind in KINDS}
            chats = each(lambda kind: Chat(api, c, LABELS[kind], ids[kind], f"记住暗号：{word[kind]}。只回复「好」。"))
            first = each(lambda kind: chats[kind].session())

            ctx.server.stop()
            ctx.server.start()
            said = each(lambda kind: chats[kind].say(ASK))
            for kind in KINDS:
                c(word[kind] in said[kind] and chats[kind].session() == first[kind] and not chats[kind].replaced(),
                  f"{LABELS[kind]}：服务重启后回到原来的会话，说得出暗号（{said[kind][:60]}）")

            ctx.server.stop()
            for kind in KINDS:
                c(forget(os.path.join(ctx.home, "data", "agents", ids[kind]), first[kind]), f"{LABELS[kind]}：删掉它的会话记录")
            ctx.server.start()
            said = each(lambda kind: chats[kind].say(ASK))
            for kind in KINDS:
                told = [e["text"] for e in chats[kind].replaced()]
                c(word[kind] in said[kind] and chats[kind].session() != first[kind] and len(told) == 1 and "找不到原来的会话了" in told[0],
                  f"{LABELS[kind]}：记录没了，换了新会话并写明，仍说得出暗号（{said[kind][:60]}，{told}）")
        finally:
            forget_agents(ctx.home)


def forget(folder, session):
    """Delete what the agent in `folder` keeps of `session` in files named after it."""
    found = [os.path.join(at, name) for at, dirs, files in os.walk(folder) for name in dirs + files if session in name]
    for path in found:
        if os.path.isdir(path):
            shutil.rmtree(path)
        elif os.path.exists(path):
            os.remove(path)
    return found


class Chat:
    def __init__(self, api, c, name, agent, text):
        self.api, self.c, self.name = api, c, name
        self.id = api("POST", "/api/start", {"who": {"agent": agent}, "text": text})["id"]
        self.turns = 0
        self.answered()

    def events(self, kind):
        return [e for e in self.api("GET", f"/api/solos/{self.id}")["events"] if e["type"] == kind]

    def session(self):
        return [e["data"]["session"] for e in self.events("member.status") if e["data"].get("session")][-1]

    def replaced(self):
        return self.events("session.replaced")

    def say(self, text):
        self.api("POST", f"/api/solos/{self.id}/actions", {"type": "message", "member": "lead", "text": text})
        return self.answered()

    def answered(self):
        """The turn of the message just sent is over; its last words. A chat reads as interrupted after a restart
        until it is open again, so only what came since that message counts."""
        self.turns += 1

        def over():
            events = self.api("GET", f"/api/solos/{self.id}")["events"]
            asked = [e["seq"] for e in events if e["type"] == "user.message"]
            since = [e for e in events if len(asked) >= self.turns and e["seq"] > asked[-1]]
            return next((e for e in since if e["type"] == "run.failed" or e["type"] == "member.status" and e["data"].get("status") == "waiting_for_input"), None)
        end = wait(over, f"{self.name}：第 {self.turns} 句答完", 180, every=1)
        self.c.must(end["type"] != "run.failed", f"{self.name}：第 {self.turns} 句答完（{end['text'][:200]}）")
        return self.events("member.message")[-1]["data"].get("text", "")
