"""What the scripted agent runs in the background, told the way each kind tells it: Claude Code and Codex by AIR's
`asyncTasks`, Grok by notifications of its own, OpenCode in the call alone (as the real ones were seen to on
2027-01-01).

"[bg:<name>]" in a chat's message starts a real command that prints "<name> <n>" ten times a second until
FAKE_DIR/bg-<name> exists (it then ends with the exit code that file holds, 0 for an empty one) or it is stopped, and the turn
goes on. "[bg:<name>:<lines>]" first prints that many lines at once; the one named "bar" colors each and draws it over
another, as a progress bar does. Once it is done every kind but Codex says so in a turn
of its own ("<name> 跑完了"). While FAKE_DIR/own-hold exists that turn stays at work; with FAKE_DIR/own-asks it asks for an approval first,
with FAKE_DIR/own-call it is in a call that never comes back.
"[bg-kid:<name>]" has a subagent start it (as AIR tells of them), which is then at work until the client cancels.
With FAKE_DIR/bg-asks an approval is asked for while the command runs, in no turn at all. With FAKE_DIR/goal-asks
(then removed) a subagent asks for one as the agent starts on a prompt, which does not wait for the answer.
An agent that was not told Janus follows them, or was told to keep from it, logs "background off" and starts none.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

LOOP = """
import os, sys, time
name, go, lines = sys.argv[1], sys.argv[2], int(sys.argv[3])
line = "\\x1b[32m0%\\r{} {}\\x1b[0m" if name == "bar" else "{} {}"
n = 0
for _ in range(lines):
    n += 1
    print(line.format(name, n))
while True:
    n += 1
    print(line.format(name, n), flush=True)
    time.sleep(0.1)
    if os.path.exists(go):
        sys.exit(int(open(go).read().strip() or 0))
"""

ON = False
TASKS = {}
KILLED = set()
# One turn of its own at a time; a prompt meanwhile waits for it.
OWN = threading.Lock()
CANCEL = threading.Event()
ANSWER = {}
KIDS = []


def kind(agent):
    if agent.GROK:
        return "grok"
    if agent.OPENCODE is not None:
        return "opencode"
    return "claude" if os.environ.get("CLAUDE_CONFIG_DIR") else "codex"


def declare(agent, params, res):
    """What the client takes, and what the agent has: it tells of background commands only to a client that said so."""
    global ON
    air = (((params.get("clientCapabilities") or {}).get("_meta") or {}).get("jetbrains") or {}).get("air") or {}
    ON = "asyncTasks" in (air.get("capabilities") or []) and not os.environ.get("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS")
    agent.log("background " + ("on" if ON else "off"))
    its = res.setdefault("_meta", {}).setdefault("jetbrains", {"air": {"version": 1, "capabilities": []}})
    its["air"]["capabilities"].append("asyncTasks")


def update(agent, sid, u, **more):
    agent.send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": u, **more}})


def text(said):
    return [{"type": "content", "content": {"type": "text", "text": said}}]


def start(agent, sid, prompt):
    for name, lines in re.findall(r"\[bg:(\w+)(?::(\d+))?\]", prompt):
        if ON:
            begin(agent, sid, name, int(lines or 0))
    for name in re.findall(r"\[bg-kid:(\w+)\]", prompt):
        kid = f"kid-{name}"
        KIDS.append(kid)
        update(agent, sid, {"sessionUpdate": "subagent_spawned", "subagentSessionId": kid, "name": f"查 {name}", "task": "", "prompt": f"运行 {name}"})
        begin(agent, kid, name, 0)


def begin(agent, sid, name, lines):
    k, call, task = kind(agent), f"call-{name}", f"task-{name}"
    out = tempfile.NamedTemporaryFile(prefix=f"bg-{name}-", suffix=".out", dir=agent.DIR, delete=False)
    p = subprocess.Popen([sys.executable, "-c", LOOP, name, os.path.join(agent.DIR, f"bg-{name}"), str(lines)], stdout=out,
                         stderr=out, stdin=subprocess.DEVNULL, start_new_session=True)
    TASKS[task] = p
    agent.log(f"bg {name} pid {p.pid}")
    command = f"run {name}"
    update(agent, sid, {"sessionUpdate": "tool_call", "toolCallId": call, "title": command, "kind": "execute", "status": "in_progress",
                        "rawInput": {"command": command}})
    done = {"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "completed"}
    if k in ("claude", "codex"):
        update(agent, sid, {"sessionUpdate": "async_task_spawned", "asyncTaskId": task, "name": f"the {name} command",
                            "taskType": "shell", "showInTranscript": False, "canStop": True, "toolCallId": call})
    if k == "codex":
        # It writes before the turn is over too.
        update(agent, sid, {"sessionUpdate": "tool_call_update", "toolCallId": call, "_meta": {"terminal_output_delta": {"data": f"{name} 0\n"}}})
    if k == "claude":
        update(agent, sid, {"sessionUpdate": "async_task_progress", "asyncTaskId": task, "outputFilePath": out.name})
        update(agent, sid, dict(done, content=text("Command running in background with ID: " + task)))
    if k == "grok":
        agent.send({"jsonrpc": "2.0", "method": "_x.ai/task_backgrounded", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "task_backgrounded", "tool_call_id": call, "task_id": task, "command": command, "output_file": out.name}}})
        update(agent, sid, dict(done, content=text("Running in the background")))
    if k == "opencode":
        update(agent, sid, dict(done, content=text(f"Command moved to the background (shell ID: {task}).\nPID: {p.pid}\n"
                                                   f"Output is streaming to: {out.name}"),
                                rawOutput={"metadata": {"status": "running", "shellID": task, "pid": p.pid}}))
    threading.Thread(target=follow, args=(agent, sid, k, name, out.name, p), daemon=True).start()


def follow(agent, sid, k, name, out, p):
    """Tell of the command while it runs, and what became of it."""
    call, task, at = f"call-{name}", f"task-{name}", 0
    if os.path.exists(os.path.join(agent.DIR, "bg-asks")):
        time.sleep(0.3)
        agent.log(f"bg {name} was told {ask(agent, sid)}")
    while p.poll() is None:
        time.sleep(0.1)
        if at == 0 and os.path.getsize(out):
            agent.log(f"bg {name} wrote")
            at = 1 if k != "codex" else 0
        if k == "codex":
            # Its call is still out, and its output comes in pieces.
            with open(out, newline="") as f:
                f.seek(at)
                piece = f.read()
                at = f.tell()
            if piece:
                update(agent, sid, {"sessionUpdate": "tool_call_update", "toolCallId": call,
                                    "_meta": {"terminal_output_delta": {"data": piece}}})
        if k == "grok":
            # As Grok does: the call that is done goes on telling its whole output.
            update(agent, sid, {"sessionUpdate": "tool_call_update", "toolCallId": call, "content": text(open(out, newline="").read())})
    stopped = p.pid in KILLED
    state = "stopped" if stopped else "failed" if p.returncode else "completed"
    TASKS.pop(task, None)
    if k in ("claude", "codex"):
        update(agent, sid, {"sessionUpdate": "async_task_state_update", "asyncTaskId": task, "state": state})
    if k == "codex":
        update(agent, sid, {"sessionUpdate": "tool_call_update", "toolCallId": call, "status": "failed" if p.returncode else "completed",
                            "_meta": {"terminal_output": {"data": f"{name} 0\n" + open(out, newline="").read()}, "terminal_exit": {"exit_code": p.returncode}}})
        return
    if k == "grok":
        agent.send({"jsonrpc": "2.0", "method": "_x.ai/task_completed", "params": {"sessionId": sid, "update": {"task_snapshot": {
            "task_id": task, "output": open(out, newline="").read(), "exit_code": None if stopped else p.returncode, "explicitly_killed": stopped}}}})
    if k != "claude" or not stopped:
        own_turn(agent, sid, k, name)


def ask(agent, sid):
    """What the person picks when asked for leave to push."""
    got = threading.Event()
    ANSWER["own-asks"] = got
    agent.send({"jsonrpc": "2.0", "id": "own-asks", "method": "session/request_permission", "params": {"sessionId": sid,
        "toolCall": {"toolCallId": "own-push", "title": "git push", "kind": "execute", "rawInput": {"command": "git push"}},
        "options": [{"optionId": "a1", "name": "Allow once", "kind": "allow_once"}, {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]}})
    got.wait()
    return ANSWER.pop("said")


def own_turn(agent, sid, k, name):
    """A turn nobody asked for: what the agent says once its command is done."""
    with OWN:
        CANCEL.clear()
        turn = f"task-completed-{name}"
        meta = {"_meta": {"promptId": turn}} if k == "grok" else {}
        if k == "claude":
            update(agent, sid, {"sessionUpdate": "async_task_spawned", "asyncTaskId": turn, "name": "Claude is working", "taskType": "turn"})
        say = lambda said: update(agent, sid, {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": said}}, **meta)
        say(f"{name} 跑完了，")
        if os.path.exists(os.path.join(agent.DIR, "own-asks")):
            agent.log(f"own turn was told {ask(agent, sid)}")
        if os.path.exists(os.path.join(agent.DIR, "own-call")):
            update(agent, sid, {"sessionUpdate": "tool_call", "toolCallId": "own-call", "title": "pytest", "kind": "execute",
                                "status": "in_progress", "rawInput": {"command": "pytest"}}, **meta)
        while os.path.exists(os.path.join(agent.DIR, "own-hold")) and not CANCEL.is_set():
            time.sleep(0.05)
        if CANCEL.is_set():
            agent.log("own turn cancelled")
        else:
            say("我看过结果了。")
        # Its model call, told as it ends; Grok's turn says the sum once more, with what it cost.
        if k == "claude":
            agent.model_call(sid, "fake-model", 400, 20)
        if k == "grok":
            used = agent.GROK_COUNTS
            agent.send({"jsonrpc": "2.0", "method": "_x.ai/session_notification", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "response_completed", "usage": {"input_tokens": used["inputTokens"] - used["cachedReadTokens"],
                    "output_tokens": used["outputTokens"], "cache_read_input_tokens": used["cachedReadTokens"]}}}})
        if k == "claude":
            update(agent, sid, {"sessionUpdate": "async_task_state_update", "asyncTaskId": turn, "state": "failed" if CANCEL.is_set() else "completed"})
        if k == "grok":
            agent.send({"jsonrpc": "2.0", "method": "_x.ai/session_notification", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "turn_completed", "prompt_id": turn, "stop_reason": "end_turn", "usage": agent.GROK_USAGE}}})


def takes(agent, msg):
    """Whether client message `msg` is about a background command or the agent's own turn. A prompt waits here for that
    turn to end, then goes its way."""
    method, mid = msg.get("method"), msg.get("id")
    asks = os.path.join(agent.DIR, "goal-asks")
    if method == "session/prompt" and os.path.exists(asks):
        os.remove(asks)
        sid = msg["params"]["sessionId"]
        threading.Thread(target=lambda: agent.log(f"goal was told {ask(agent, sid)}"), daemon=True).start()
    if method == "session/cancel" and KIDS:
        for kid in KIDS:
            update(agent, msg["params"]["sessionId"], {"sessionUpdate": "subagent_state_update", "subagentSessionId": kid, "state": "cancelled"})
        KIDS.clear()
        return True
    if method == "session/cancel" and OWN.locked():
        CANCEL.set()
        return True
    if method is None and mid in ANSWER:
        ANSWER["said"] = ((msg.get("result") or {}).get("outcome") or {}).get("optionId")
        ANSWER[mid].set()
        return True
    if method in ("_session/async_task/stop", "_x.ai/task/kill"):
        task = msg["params"].get("asyncTaskId") or msg["params"].get("taskId")
        p = TASKS.get(task)
        agent.log(f"bg stop {task}")
        if p:
            kill(p)
        answer = {"stopped": bool(p)} if method.startswith("_session") else {"result": {"outcome": "killed" if p else "not_found"}}
        agent.send({"jsonrpc": "2.0", "id": mid, "result": answer})
        return True
    if method == "_session/steering" and OWN.locked():
        agent.send({"jsonrpc": "2.0", "id": mid, "result": {"outcome": "promptRequired"}})
        return True
    if method == "session/prompt" and OWN.locked():
        agent.log("a prompt waits for its own turn")
        while OWN.locked():
            if agent.STDIN.ready(0.05):
                line = agent.STDIN.readline()
                if not line:
                    end_all()
                    os._exit(0)
                takes(agent, json.loads(line))
    return False


def kill(p):
    KILLED.add(p.pid)
    p.kill()


def end_all():
    """What the agents do as they stop: what they left running ends with them."""
    for p in list(TASKS.values()):
        kill(p)
