"""How the scripted agent works in a chat before it answers: one function for each word in the prompt that asks for it
(`fake_acp.py` lists them). `agent` is that script, for what it sends with and how it waits."""

import os
import time


def work(agent, sid):
    """"[work]" in a chat: works the way a real agent does, a few steps of thinking, running a
    command and saying something, with a pause after each, so its thought and its reply go on record
    while the turn goes on. True when cancelled."""
    def upd(u):
        agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})

    for i in range(5):
        for j in range(4):
            upd({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": f"第 {i + 1} 步，想法 {j + 1}：先看看再动手。\n"}})
            if agent.wait_cancel(0.12):
                return True
        call = f"work-{i}"
        upd({"sessionUpdate": "tool_call", "toolCallId": call, "title": f"ls step{i + 1}", "kind": "execute",
             "status": "in_progress", "rawInput": {"command": ["ls", f"step{i + 1}"]}})
        if agent.wait_cancel(0.4):
            return True
        upd({"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "completed", "rawOutput": f"step{i + 1}.txt"})
        for j in range(4):
            agent.say(sid, f"第 {i + 1} 步看过了，第 {j + 1} 句：这一步的结果写在这里，接着做下一步。\n\n")
            if agent.wait_cancel(0.12):
                return True
        # A pause longer than Janus waits before it puts the reply so far on record.
        if agent.wait_cancel(1.4):
            return True
    return False


def run_calls(agent, sid):
    """"[calls]" in a chat: short commands one right after another until FAKE_DIR/chat-go exists, so the record's
    log never stands still for whoever acts on it meanwhile. True when cancelled."""
    go = os.path.join(agent.DIR, "chat-go")
    for i in range(20000):
        if os.path.exists(go):
            os.remove(go)
            return False
        agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "tool_call", "toolCallId": f"calls-{i}", "title": f"ls part{i + 1}", "kind": "execute",
            "status": "completed", "rawInput": {"command": ["ls", f"part{i + 1}"]}, "rawOutput": f"part{i + 1}.txt"}}})
        time.sleep(0.002)
        if agent.STDIN.ready(0) and agent.wait_cancel(0.1):
            return True
    return False


def run_long(agent, sid):
    """"[run-long]" in a chat: runs a command for about 16 s whose output grows by a line every
    0.2 s, some lines long enough to wrap, as a test suite does. True when cancelled."""
    def upd(u):
        agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})

    upd({"sessionUpdate": "tool_call", "toolCallId": "run-long", "title": "just e2e", "kind": "execute",
         "status": "in_progress", "rawInput": {"command": ["just", "e2e"]}})
    out = ""
    for i in range(80):
        out += f"第 {i + 1} 行输出" + "，一行很长的输出会折到下一行去" * (i % 4) + "\n"
        upd({"sessionUpdate": "tool_call_update", "toolCallId": "run-long", "status": "in_progress",
             "content": [{"type": "content", "content": {"type": "text", "text": out}}]})
        if agent.wait_cancel(0.2):
            return True
    upd({"sessionUpdate": "tool_call_update", "toolCallId": "run-long", "status": "completed", "rawOutput": out})
    return False


def operate_computer(agent, sid, how):
    """"[computer:<how>]" in a chat: a call to Codex Computer Use as codex-acp reports it, or its report that the
    server did not start."""
    call = {"title": "mcp__computer-use__startup", "status": "failed"} if how == "down" else {
        "title": "computer-use.list_apps", "status": "completed", "_meta": {"is_mcp_tool_call": True},
        "rawInput": {"server": "computer-use", "tool": "list_apps", "arguments": {}}}
    said = {"works": "Calculator — com.apple.calculator", "down": "MCP server `computer-use` failed to start: it exited",
            "denied": "Computer Use permissions are still pending. The user has not finished granting them."}[how]
    agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {
        **call, "sessionUpdate": "tool_call", "toolCallId": "computer-" + how, "kind": "other",
        "content": [{"type": "content", "content": {"type": "text", "text": said}}]}}})
