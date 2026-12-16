#!/usr/bin/env python3
"""A scripted MCP server over stdio for the MCP router tests.

Each start appends "start" to FAKE_MCP_LOG, so a test can tell whether listing tools started it.
Tools: `cwd` answers the directory it runs in; `echo` answers its `text`; `roots` asks the client
`roots/list` and answers the first root's URI, so a test sees the router answer the server's own
requests; `env` answers HOME and the variable `name` (null when unset), so a test sees what
environment it was started in; `grow` adds a tool `extra` and says its tools changed; `quit` answers,
then exits; `spawn` starts a long `sleep` of its own and answers its pid, so a test sees the
server's children stop with it; `hang` never answers, and its cancellation
(`notifications/cancelled`) is appended to FAKE_MCP_CANCELLED as "cancelled <reason>"; `task_only`
can only run as a task (`execution.taskSupport: required`), so the router leaves it out. The list
comes in two pages (`nextCursor`), so a test sees the router read them all. FAKE_MCP_VERSION sets the
protocol version it answers `initialize` with.
"""

import json
import os
import subprocess
import sys

# @project-doc docs/operations/20261031-testing.md#fake_servers
LOG = os.environ.get("FAKE_MCP_LOG")
CANCELLED = os.environ.get("FAKE_MCP_CANCELLED")
if LOG:
    with open(LOG, "a") as f:
        f.write("start\n")

TOOLS = [
    {"name": "cwd", "description": "返回服务器的工作目录", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "echo", "description": "原样返回 text", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}},
    {"name": "roots", "description": "向客户端要 roots/list", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "env", "description": "返回 HOME 和 name 指定的环境变量", "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}}},
    {"name": "grow", "description": "新增工具 extra 并通知客户端", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "quit", "description": "回答后退出", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "spawn", "description": "启动一个子进程并返回它的 pid", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "hang", "description": "一直不回答，直到被取消", "inputSchema": {"type": "object", "properties": {}}},
    {"name": "task_only", "description": "只能以 task 方式调用", "inputSchema": {"type": "object", "properties": {}},
     "execution": {"taskSupport": "required"}},
]
PAGE = 4


def send(msg):
    sys.stdout.write(json.dumps(msg, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def text(s):
    return {"content": [{"type": "text", "text": s}]}


for line in sys.stdin:
    msg = json.loads(line)
    method, mid = msg.get("method"), msg.get("id")
    if mid is None:
        if method == "notifications/cancelled" and CANCELLED:
            with open(CANCELLED, "a") as f:
                f.write(f"cancelled {msg['params'].get('reason', '')}\n")
        continue
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": os.environ.get("FAKE_MCP_VERSION", "2025-06-18"), "capabilities": {"tools": {}},
                                                       "serverInfo": {"name": "fake", "title": "Probe", "version": "1"},
                                                       "instructions": "一个测试用的 MCP 服务器。\n其余的用法说明不交给 Agent。"}})
    elif method == "tools/list":
        if (msg.get("params") or {}).get("cursor") == "page-2":
            send({"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS[PAGE:]}})
        else:
            send({"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS[:PAGE], "nextCursor": "page-2"}})
    elif method == "tools/call":
        name, args = msg["params"]["name"], msg["params"].get("arguments") or {}
        if name == "cwd":
            send({"jsonrpc": "2.0", "id": mid, "result": text(os.getcwd())})
        elif name == "echo":
            send({"jsonrpc": "2.0", "id": mid, "result": text(args.get("text", ""))})
        elif name == "roots":
            send({"jsonrpc": "2.0", "id": "r1", "method": "roots/list", "params": {}})
            reply = json.loads(sys.stdin.readline())
            send({"jsonrpc": "2.0", "id": mid, "result": text(reply["result"]["roots"][0]["uri"])})
        elif name == "grow":
            TOOLS.append({"name": "extra", "description": "后来加的工具", "inputSchema": {"type": "object", "properties": {}}})
            send({"jsonrpc": "2.0", "id": mid, "result": text("grown")})
            send({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"})
        elif name == "quit":
            send({"jsonrpc": "2.0", "id": mid, "result": text("bye")})
            sys.exit(0)
        elif name == "hang":
            pass
        elif name == "spawn":
            child = subprocess.Popen(["sleep", "300"])
            send({"jsonrpc": "2.0", "id": mid, "result": text(str(child.pid))})
        elif name == "env":
            seen = {"HOME": os.environ.get("HOME"), args.get("name", ""): os.environ.get(args.get("name", ""))}
            send({"jsonrpc": "2.0", "id": mid, "result": text(json.dumps(seen))})
        else:
            send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": f"no tool {name}"}})
    else:
        send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": method}})
