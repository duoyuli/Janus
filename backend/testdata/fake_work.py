"""How the scripted agent works in a chat before it answers: one function for each word in the prompt that asks for it
(`fake_acp.py` lists them). `agent` is that script, for what it sends with and how it waits."""

import json
import os
import re
import threading
import time


def works(agent, sid, prompt):
    """The turns of plain work `prompt` asks for. True when cancelled."""
    calls = re.search(r"\[calls(?::(\d+))?\]", prompt)
    return bool("[work]" in prompt and work(agent, sid)
                or calls and run_calls(agent, sid, calls.group(1) and int(calls.group(1)))
                or "[run-long]" in prompt and run_long(agent, sid)
                or "[patch]" in prompt and patch(agent, sid)
                or "[edit-fails]" in prompt and edit_fails(agent, sid))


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


def run_calls(agent, sid, most=None):
    """"[calls]" in a chat: short commands one right after another until FAKE_DIR/chat-go exists, so the record's
    log never stands still for whoever acts on it meanwhile; "[calls:<n>]" stops after that many, still at work. True when cancelled."""
    go = os.path.join(agent.DIR, "chat-go")
    for i in range(20000):
        if os.path.exists(go):
            os.remove(go)
            return False
        if i == most:
            return agent.held("chat-go")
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


LEDGER = [f"fn line_{n}() -> u32 {{ {n} }}" for n in range(1, 121)]


def patch(agent, sid):
    """"[patch]" in a chat: thinks under a heading of its own, reads two files, changes `ledger.rs` at two places,
    writes `report.rs` of 30 lines, then runs a test whose first 40 lines come at once and the rest once
    FAKE_DIR/patch-go exists; the test fails with exit code 101. True when cancelled."""
    def upd(u):
        agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})

    def call(id_, title, kind, **more):
        upd({"sessionUpdate": "tool_call", "toolCallId": id_, "title": title, "kind": kind, "status": "completed", **more})

    here = os.getcwd()
    ledger, report = os.path.join(here, "ledger.rs"), os.path.join(here, "report.rs")
    upd({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "**核对账本的合计**\n\n先看合计是怎么算的，再动手。"}})
    for path in (ledger, report):
        call("read-" + path, "Read " + os.path.basename(path), "read", locations=[{"path": path}], rawInput={"file_path": path})
    agent.say(sid, "合计少算了最后一笔，我来改。\n\n")
    new = LEDGER[:]
    new[40], new[99] = 'fn line_41() -> u32 { "四十一".len() as u32 } // 改过', "fn line_100() -> u32 { 1000 }"
    with open(ledger, "w", encoding="utf-8") as f:
        f.write("\n".join(new) + "\n")
    at = lambda lines, n: "\n".join(lines[n - 3:n + 2])  # noqa: E731
    call("edit-ledger", "Edit ledger.rs", "edit", rawInput={"file_path": ledger}, locations=[{"path": ledger, "line": 39}, {"path": ledger, "line": 98}],
         content=[{"type": "diff", "path": ledger, "oldText": at(LEDGER, n), "newText": at(new, n)} for n in (41, 100)])
    body = "\n".join(f"// 第 {n} 行" for n in range(1, 31))
    with open(report, "w", encoding="utf-8") as f:
        f.write(body)
    call("write-report", "Write report.rs", "edit", rawInput={"file_path": report}, content=[{"type": "diff", "path": report, "oldText": None, "newText": body}])
    test = {"toolCallId": "test-ledger", "title": "cargo test ledger", "kind": "execute", "rawInput": {"command": ["cargo", "test", "ledger"]}}
    upd({"sessionUpdate": "tool_call", "status": "in_progress", **test})
    wrote = lambda text: [{"type": "content", "content": {"type": "text", "text": text}}]  # noqa: E731
    out = "".join(f"test ledger::case_{n} ... ok\n" for n in range(1, 41))
    upd({"sessionUpdate": "tool_call_update", "toolCallId": "test-ledger", "status": "in_progress", "content": wrote(out)})
    if agent.held("patch-go"):
        return True
    out += "test ledger::total ... FAILED\n"
    upd({"sessionUpdate": "tool_call_update", "toolCallId": "test-ledger", "status": "failed", "content": wrote(out), "_meta": {"terminal_exit": {"exit_code": 101}}})
    return False


def edit_fails(agent, sid):
    """"[edit-fails]" in a chat: an edit whose old text is not in the file, reported as Claude Code does, with the change
    it would have made and why it did not."""
    path = os.path.join(os.getcwd(), "ledger.rs")
    call = {"toolCallId": "edit-fails", "title": "Edit ledger.rs", "kind": "edit", "rawInput": {"file_path": path}, "locations": [{"path": path}]}
    change = [{"type": "diff", "path": path, "oldText": "fn total() {}", "newText": "fn total() -> u32 { 0 }"}]
    for update in ({"sessionUpdate": "tool_call", "status": "in_progress", **call, "content": change},
                   {"sessionUpdate": "tool_call_update", "toolCallId": "edit-fails", "status": "failed",
                    "content": [*change, {"type": "content", "content": {"type": "text", "text": "String to replace not found in file."}}]}):
        agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": update}})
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


def ask_two(agent, sid):
    """"[ask-two]" in a chat, "permission-two" on a subtask: as Codex and Antigravity do with two calls of one reply, asks about both at
    once, works on and says so meanwhile, and goes on with each as soon as it is answered. What came of each, by its
    call; None when cancelled."""
    def upd(u):
        agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u}})

    calls = {"two-1": ["git", "push", "origin", "main"], "two-2": ["npm", "publish"]}
    for call, command in calls.items():
        upd({"sessionUpdate": "tool_call", "toolCallId": call, "title": " ".join(command), "kind": "execute",
             "status": "pending", "rawInput": {"command": command}})
    for call, command in calls.items():
        agent.send({"jsonrpc": "2.0", "id": call, "method": "session/request_permission", "params": {
            "sessionId": sid, "toolCall": {"toolCallId": call, "title": " ".join(command), "kind": "execute", "rawInput": {"command": command}},
            "options": [{"optionId": "a1", "name": "Allow once", "kind": "allow_once"},
                        {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]}})
    upd({"sessionUpdate": "tool_call", "toolCallId": "two-3", "title": "ls docs", "kind": "execute",
         "status": "in_progress", "rawInput": {"command": ["ls", "docs"]}})
    agent.snapshot(sid, 61000, 200000)
    agent.say(sid, "两件事等你定，我先看看文档。")
    upd({"sessionUpdate": "tool_call_update", "toolCallId": "two-3", "status": "completed", "rawOutput": "index.md"})
    agent.say(sid, "文档看完了。")
    threading.Thread(target=agent.die_asking, args=(threading.Event(),), daemon=True).start()
    picked = {}
    while len(picked) < len(calls):
        line = agent.STDIN.readline()
        if not line:
            raise SystemExit(0)
        msg = json.loads(line)
        if msg.get("method") == "session/cancel":
            return None
        if msg.get("id") not in calls or "method" in msg:
            continue
        outcome = msg["result"]["outcome"]
        picked[msg["id"]] = outcome.get("optionId") or outcome["outcome"]
        allowed = picked[msg["id"]] == "a1"
        upd({"sessionUpdate": "tool_call_update", "toolCallId": msg["id"], "status": "completed" if allowed else "failed"})
        agent.say(sid, f"{calls[msg['id']][0]} {'做了' if allowed else '不做了'}。")
    return picked


def ask_once(agent, sid):
    """"[ask-once]" in a chat: asks about a command, and when refused ends its turn as Codex does, to be told what to do
    instead. True when refused."""
    push = {"toolCallId": "once-1", "title": "git push", "kind": "execute", "rawInput": {"command": ["git", "push"]}}
    r = agent.ask_client("session/request_permission", {"sessionId": sid, "toolCall": push, "options": [
        {"optionId": "a1", "name": "Yes", "kind": "allow_once"},
        {"optionId": "r1", "name": "No, and tell Codex what to do differently", "kind": "reject_once"}]})
    return r["outcome"].get("optionId") != "a1"
