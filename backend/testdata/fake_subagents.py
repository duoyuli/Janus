"""The agents the scripted agent hands work to by itself, as Claude Code tells a client of them that takes them as
sessions of their own (`nativeSubagentSessions`, claude-agent-acp 0.120.1): "[kids:<how>]" in a chat. All a subagent did
is kept beside the sessions (FAKE_DIR/kid-<id>), for `_session/read` to replay under another id, as it does.
`agent` is `fake_acp.py`."""

import json
import os
import threading
import time

TASKS = {
    "two": ["查还有哪些列表用了同样的排序", "看看测试怎么跑"],
    "ask": ["推到远端"],
    "fail": ["找一个不存在的文件"],
    "nest": ["分两步查清楚"],
    "loud": ["把日志从头读到尾"],
}


def update(agent, sid, u):
    agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})


class Kid:
    def __init__(self, agent, root, name, parent=None):
        self.agent, self.root, self.name = agent, root, name
        self.id = "kid-" + os.urandom(5).hex()
        self.spawned = {"sessionUpdate": "subagent_spawned", "subagentSessionId": self.id, "name": name, "task": name,
                        "prompt": f"{name}，查完用一句话告诉我。"}
        self.log = open(os.path.join(agent.DIR, self.id), "w")
        self.keep({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": self.spawned["prompt"]}})
        if parent:
            parent.keep(self.spawned)
        update(agent, parent.id if parent else root, self.spawned)
        self.parent = parent

    def keep(self, u):
        self.log.write(json.dumps(u, ensure_ascii=False) + "\n")
        self.log.flush()

    def did(self, u):
        self.keep(u)
        update(self.agent, self.id, u)

    def says(self, text, kind="agent_message_chunk"):
        self.did({"sessionUpdate": kind, "content": {"type": "text", "text": text}})

    def call(self, n, title, tool, given, status="completed", output="", **more):
        self.did({"sessionUpdate": "tool_call", "toolCallId": f"{self.id}-{n}", "title": title, "kind": tool,
                  "status": "in_progress", "rawInput": given, **more})
        if status:
            self.back(n, status, output)

    def back(self, n, status, output=""):
        self.did({"sessionUpdate": "tool_call_update", "toolCallId": f"{self.id}-{n}", "status": status, "rawOutput": output})

    def over(self, state):
        u = {"sessionUpdate": "subagent_state_update", "subagentSessionId": self.id, "state": state}
        if self.parent:
            self.parent.keep(u)
        update(self.agent, self.parent.id if self.parent else self.root, u)


CLOSED = set()


def goes_on(agent, sid):
    """One that is still at it once the turn is over, as OpenCode tells of them: until FAKE_DIR/kids-go is there, or it
    is closed."""
    me = "ses_" + os.urandom(5).hex()

    def say(**more):
        agent.send({"jsonrpc": "2.0", "method": "opencode/session/child_update", "params": {
            "rootSessionId": sid, "childSessionId": me, "parentSessionId": sid, "depth": 1, "title": "慢慢查", **more}})
    say(type="status", status="running")
    say(type="update", update={"sessionUpdate": "tool_call", "toolCallId": f"{me}:c1", "title": "慢慢查: pytest -q", "kind": "execute",
                               "status": "in_progress", "rawInput": {"command": ["pytest", "-q"]}})

    def rest():
        go = os.path.join(agent.DIR, "kids-go")
        while me not in CLOSED and not os.path.exists(go):
            time.sleep(0.05)
        if me not in CLOSED:
            os.remove(go)
            say(type="update", update={"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "慢慢查完了。"}})
        say(type="status", status="interrupted" if me in CLOSED else "completed")
    threading.Thread(target=rest, daemon=True).start()


def run(agent, sid, how):
    """Hand out the work of `how` and see it through: what it does first, then, once FAKE_DIR/kids-go is there, its
    end. True when the turn was cancelled, and they with it."""
    if how == "on":
        goes_on(agent, sid)
        return False
    kids = [Kid(agent, sid, name) for name in TASKS[how]]
    for i, kid in enumerate(kids):
        kid.says(f"先想想{kid.name}。", "agent_thought_chunk")
        name = ["customers.py", "pytest.ini"][i % 2]
        kid.call("read", f"Read {name}", "read", {"path": os.path.join(os.getcwd(), name)}, output="1 line")
    first = kids[0]
    if how == "ask":
        push = {"toolCallId": f"{first.id}-push", "title": "git push origin main", "kind": "execute",
                "rawInput": {"command": ["git", "push", "origin", "main"]}}
        first.did({"sessionUpdate": "tool_call", "status": "pending", **push})
        r = agent.ask_client("session/request_permission", {"sessionId": first.id, "toolCall": push, "options": [
            {"optionId": "a1", "name": "Allow once", "kind": "allow_once"}, {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]})
        allowed = (r or {}).get("outcome", {}).get("optionId") == "a1"
        first.back("push", "completed" if allowed else "failed", "pushed" if allowed else "")
        agent.log(f"kid push {'allowed' if allowed else 'refused'}")
    inner = None
    if how == "nest":
        inner = Kid(agent, sid, "再往里查一层", first)
        inner.says("内层说的话，只在内层里。")
    if how == "loud":
        for i in range(3000):
            first.call(f"n{i}", f"Read part{i}.log", "read", {"path": f"/logs/part{i}.log"}, output="x" * 2000)
    for kid in kids:
        kid.call("wait", "pytest -q", "execute", {"command": ["pytest", "-q"]}, status=None)
    if agent.held("kids-go"):
        for kid in [inner, *kids]:
            if kid:
                kid.over("cancelled")
        return True
    if inner:
        inner.over("completed")
    for kid in kids:
        kid.back("wait", "failed" if how == "fail" else "completed", "3 passed")
        kid.says(f"{kid.name}：查完了，一共 3 处。")
        kid.over("failed" if how == "fail" else "completed")
    return False


def read(agent, params):
    """`_session/read`: what subagent `subagentSessionId` did, those it handed work to among it under ids of their own."""
    path = os.path.join(agent.DIR, params["subagentSessionId"])
    agent.log(f"read {params['subagentSessionId']}")
    if os.path.exists(os.path.join(agent.DIR, "read-fails")) or not os.path.exists(path):
        raise RuntimeError("no such session")
    me = f"{params['sessionId']}:replay-subagent:1"
    with open(path) as f:
        for line in f:
            u = json.loads(line)
            if "subagentSessionId" in u:
                u["subagentSessionId"] = f"{params['sessionId']}:replay-subagent:2"
            update(agent, me, u)
    return {}
