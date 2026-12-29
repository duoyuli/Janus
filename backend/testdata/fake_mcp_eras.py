#!/usr/bin/env python3
"""A scripted MCP server that speaks MCP the old way (`initialize`, 2025-11-25), the new way (no
opening, 2026-07-28) or both, over stdio or Streamable HTTP, for the tests of telling them apart.

    fake_mcp_eras.py stdio <log> <kind file>
    fake_mcp_eras.py http <log> <kind file>      prints its port on 127.0.0.1 first

The kind file holds one word, read when a command starts and at each HTTP request, so a test
upgrades a server or puts it back by writing the file:

- `modern`, `legacy`, `both`: as they say. Over stdio, `both` stays legacy once it was initialized,
  as MCP lets it. `legacy` lists its tools unopened over stdio, and wants its session over HTTP.
- `silent`: legacy, and never answers a request it does not know.
- `quits`: legacy, and exits (HTTP: drops the connection) at one, `tools/list` unopened included.
- `odd`: legacy, and answers `server/discover` with a result that names the new version all wrong.
- `wordy`: legacy, and refuses `server/discover` in words that speak of the new version.
- `slow`: modern, but reads nothing for the first 7 seconds, like a package being downloaded.
- `ailing`: both, but over HTTP answers the first `server/discover` after it started with 500.
- `next`: speaks 2027-03-30 alone.
- `login`: over HTTP, 401 with a challenge to everything. `down`: 503 to everything.

The log gets `start` when it starts, each request's method, and `ran <tool>` for each tool that ran.
Tools: `echo` answers `text`; `region` too, and wants `text` in the header `Mcp-Param-Text` (HTTP,
new way); `roots` answers the working directory the client gives; `login` needs the person to
answer first (new way); `hang` never answers, and its end is logged as `cancelled`; `cut` (HTTP)
starts an answer and drops the connection halfway, as its `how` says: `json` and `sse` reset it in a
body of that kind, `end` closes an event stream properly with no answer on it.

Over HTTP it also takes the older SSE transport at /sse, in the old way whatever its kind; `cut` there
resets the stream.
"""

import base64
import json
import os
import queue
import select
import socket
import struct
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler

sys.dont_write_bytecode = True
from local_http import LocalServer  # noqa: E402

WAY, LOG, KIND = sys.argv[1:4]
NEW, OLD = "2026-07-28", "2025-11-25"
LOCK = threading.Lock()
STATE = {"session": None, "count": 0, "ailed": False, "stream": None}


def tool(name, props=None):
    return {"name": name, "description": f"{name} of the stand-in",
            "inputSchema": {"type": "object", "properties": props or {}},
            "annotations": {"readOnlyHint": True}}


TOOLS = [
    tool("echo", {"text": {"type": "string"}}),
    tool("region", {"text": {"type": "string", "x-mcp-header": "Text"}}),
    tool("roots"),
    tool("login"),
    tool("hang"),
    tool("cut", {"how": {"type": "string"}}),
]
# A definition MCP does not allow: a client over HTTP leaves it out.
BAD = tool("badly_marked", {"n": {"type": "number", "x-mcp-header": "N"}})


def log(line):
    with LOCK, open(LOG, "a", encoding="utf-8") as f:
        f.write(line + "\n")


def kind():
    with open(KIND, encoding="utf-8") as f:
        return f.read().strip()


def new_way(k):
    return k in ("modern", "both", "slow", "ailing")


def old_way(k):
    return k not in ("modern", "slow", "next")


def text(s):
    return {"content": [{"type": "text", "text": s}]}


def error(code, message, data=None):
    e = {"code": code, "message": message}
    if data is not None:
        e["data"] = data
    return {"error": e}


def run(name, params, modern):
    """What a tool answers; None for one that never does."""
    args = params.get("arguments") or {}
    if name in ("echo", "region"):
        log(f"ran {name}")
        return {"result": text(args.get("text", ""))}
    if name == "roots" and modern:
        given = (params.get("inputResponses") or {}).get("where")
        if given is None:
            return {"result": {"resultType": "input_required", "requestState": "opaque",
                               "inputRequests": {"where": {"method": "roots/list"}}}}
        if params.get("requestState") != "opaque":
            return error(-32602, "requestState was not given back")
        log("ran roots")
        return {"result": text(given["roots"][0]["uri"])}
    if name == "login" and modern:
        return {"result": {"resultType": "input_required", "inputRequests": {"who": {
            "method": "elicitation/create", "params": {"mode": "form", "message": "Your user name?"}}}}}
    if name == "hang":
        return None
    return error(-32602, f"no tool {name}")


def answer_new(msg):
    params = msg.get("params") or {}
    meta = params.get("_meta") or {}
    if "io.modelcontextprotocol/clientCapabilities" not in meta:
        return error(-32602, "missing _meta")
    if meta.get("io.modelcontextprotocol/protocolVersion") != NEW:
        return error(-32022, "Unsupported protocol version", {"supported": [NEW]})
    method = msg["method"]
    if method == "server/discover":
        out = {"result": {"supportedVersions": [NEW], "capabilities": {"tools": {}}, "ttlMs": 0, "cacheScope": "private",
                          "instructions": "The new way.",
                          "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "eras", "title": "Eras", "version": "2"}}}}
    elif method == "tools/list":
        out = {"result": {"tools": TOOLS + [BAD], "ttlMs": 60000, "cacheScope": "private"}}
    elif method == "tools/call":
        out = run(params["name"], params, True)
    else:
        out = error(-32601, f"Method not found: {method}")
    if out and "result" in out:
        out["result"].setdefault("resultType", "complete")
    return out


def answer_old(msg):
    params = msg.get("params") or {}
    method = msg["method"]
    if method == "initialize":
        return {"result": {"protocolVersion": OLD, "capabilities": {"tools": {}}, "instructions": "The old way.",
                           "serverInfo": {"name": "eras", "title": "Eras", "version": "1"}}}
    if method == "tools/list":
        return {"result": {"tools": TOOLS}}
    if method == "tools/call":
        return run(params["name"], params, False)
    return error(-32601, f"Method not found: {method}")


def strange(k, msg):
    """What a legacy server of kind `k` makes of `server/discover`."""
    if k == "odd":
        return {"result": {"protocolVersion": NEW, "supportedVersions": NEW, "capabilities": {"tools": {}}}}
    if k == "wordy":
        return error(-32601, f'"server/discover" requires protocol version {NEW} or later')
    return answer_old(msg)


def is_new(msg):
    return "io.modelcontextprotocol/protocolVersion" in ((msg.get("params") or {}).get("_meta") or {})


def answer(k, msg):
    if k == "next":
        return error(-32022, "Unsupported protocol version", {"supported": ["2027-03-30"]})
    if is_new(msg) and new_way(k):
        return answer_new(msg)
    if not old_way(k):
        return error(-32602, f"this server speaks {NEW}")
    if msg["method"] == "server/discover":
        return strange(k, msg)
    return answer_old(msg)


def reply(mid, out):
    return {"jsonrpc": "2.0", "id": mid, **out}


def stdio():
    log("start")
    k = kind()
    if k == "slow":
        time.sleep(7)
    opened = False
    for line in sys.stdin:
        msg = json.loads(line)
        if msg.get("id") is None:
            if msg.get("method") == "notifications/cancelled":
                log("cancelled")
            continue
        log(msg["method"])
        known = msg["method"] == "initialize" or opened
        if not known and k == "silent":
            continue
        if not known and k == "quits":
            sys.exit(1)
        if msg["method"] == "initialize" and old_way(k):
            opened = True
            if k == "both":
                k = "legacy"
        out = answer(k, msg)
        if out is not None:
            sys.stdout.write(json.dumps(reply(msg["id"], out)) + "\n")
            sys.stdout.flush()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def give(self, code, body=b"", extra=None):
        if isinstance(body, dict):
            body = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        for name, value in (extra or {}).items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def wait_for_the_client_to_leave(self):
        """Until the connection closes, a minute at most."""
        ready, _, _ = select.select([self.connection], [], [], 60)
        self.close_connection = True
        return bool(ready)

    def reset(self):
        """Drop the connection with a reset, not a proper close, once the client read what was sent."""
        time.sleep(0.3)
        linger = struct.pack("hh" if os.name == "nt" else "ii", 1, 0)
        self.connection.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, linger)
        self.close_connection = True
        # The socket closes only once the file over it did.
        self.rfile.close()
        self.connection.close()

    def cut(self, how):
        self.send_response(200)
        self.send_header("Content-Type", "application/json" if how == "json" else "text/event-stream")
        if how == "json":
            self.send_header("Content-Length", "1000")
        self.end_headers()
        self.wfile.write(b'{"jsonrpc": "2.0", ' if how == "json" else b': working\n\ndata: {"jsonrpc"')
        if how == "end":
            self.close_connection = True
        else:
            self.reset()

    def older(self, msg):
        """A message of the older SSE transport, answered on its stream."""
        self.give(202)
        if msg.get("id") is None:
            return
        stream = STATE["stream"]
        if msg["method"] == "tools/call" and msg["params"]["name"] == "cut":
            return stream.put(None)
        out = answer_old(msg)
        if out is not None:
            stream.put(reply(msg["id"], out))

    def mirrored(self, msg):
        """What is wrong with a new request's headers, or None."""
        params = msg.get("params") or {}
        want = {"MCP-Protocol-Version": params["_meta"]["io.modelcontextprotocol/protocolVersion"], "Mcp-Method": msg["method"]}
        if msg["method"] == "tools/call":
            want["Mcp-Name"] = params["name"]
            if params["name"] == "region" and "text" in (params.get("arguments") or {}):
                want["Mcp-Param-Text"] = params["arguments"]["text"]
        for name, value in want.items():
            got = self.headers.get(name) or ""
            if got.startswith("=?base64?") and got.endswith("?="):
                got = base64.b64decode(got[9:-2]).decode()
            if got != value:
                return f"Header mismatch: {name}"
        return None

    def do_POST(self):
        msg = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))))
        k, mid, method = kind(), msg.get("id"), msg["method"]
        if mid is not None:
            log(method)
        if self.path == "/messages":
            return self.older(msg)
        if k == "login":
            return self.give(401, extra={"WWW-Authenticate": "Bearer"})
        if k == "down":
            return self.give(503)
        if mid is None:
            return self.give(202)
        if is_new(msg) and new_way(k):
            if k == "ailing" and method == "server/discover" and not STATE["ailed"]:
                STATE["ailed"] = True
                return self.give(500, b"oops")
            wrong = self.mirrored(msg)
            if wrong:
                return self.give(400, reply(mid, error(-32020, wrong)))
            if method == "tools/call" and msg["params"]["name"] == "cut":
                return self.cut(msg["params"]["arguments"]["how"])
            out = answer_new(msg)
            if out is None:
                # The response is open, and says nothing until the client closes it.
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                self.wfile.flush()
                if self.wait_for_the_client_to_leave():
                    log("cancelled")
                return None
            return self.give(404 if out.get("error", {}).get("code") == -32601 else 200, reply(mid, out))
        if not old_way(k):
            return self.give(400, reply(mid, answer(k, msg)))
        if method == "initialize":
            STATE["count"] += 1
            STATE["session"] = f"s{STATE['count']}"
            return self.give(200, reply(mid, answer_old(msg)), {"Mcp-Session-Id": STATE["session"]})
        sid = self.headers.get("Mcp-Session-Id")
        if sid is None or sid != STATE["session"]:
            if k == "silent":
                self.wait_for_the_client_to_leave()
                return None
            if k == "quits":
                self.close_connection = True
                return None
            if method == "server/discover" and k in ("odd", "wordy"):
                return self.give(200, reply(mid, strange(k, msg)))
            # As the Python SDK answers: an id of its own.
            return self.give(404 if sid else 400, reply("server-error", error(-32600, "Bad Request: Missing session ID")))
        if method == "tools/call" and msg["params"]["name"] == "cut":
            return self.cut(msg["params"]["arguments"]["how"])
        out = answer_old(msg)
        if out is None:
            self.wait_for_the_client_to_leave()
            return None
        return self.give(200, reply(mid, out))

    def do_DELETE(self):
        # It is sent without waiting for it, and may come after the next session began.
        if self.headers.get("Mcp-Session-Id") == STATE["session"]:
            STATE["session"] = None
        self.give(200)

    def do_GET(self):
        if self.path != "/sse":
            return self.give(405)
        stream = STATE["stream"] = queue.Queue()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        self.wfile.write(b"event: endpoint\ndata: /messages\n\n")
        while (out := stream.get()) is not None:
            self.wfile.write(f"data: {json.dumps(out)}\n\n".encode())
        self.reset()


if WAY == "stdio":
    stdio()
else:
    server = LocalServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    log("start")
    print(server.server_address[1], flush=True)
    server.serve_forever()
