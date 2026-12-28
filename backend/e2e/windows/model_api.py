"""A stand-in model API on 127.0.0.1 for the real agents: it answers OpenAI's Responses and Chat Completions
and Anthropic's Messages, and keeps every request, so a test reads what an agent really sent. Asked first, it has
the agent run `command`; what that printed comes back in the next request, which it ends with `DONE`."""

import gzip
import http.server
import json
import threading

DONE = "STAND-IN-DONE"
MODEL = "stand-in-model"


def sse(events, named=True):
    lines = [(f"event: {e['type']}\n" if named else "") + f"data: {json.dumps(e)}\n\n" for e in events]
    return "".join(lines).encode()


class ModelApi:
    def __init__(self, command):
        self.requests, self.command, self.lock = [], command, threading.Lock()
        api = self

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def answer(self, body, kind="application/json", code=200):
                self.send_response(code)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(body)

            def do_HEAD(self):
                self.answer(b"")

            def do_GET(self):
                if "models" not in self.path:
                    return self.answer(b"{}", code=404)
                model = {"id": MODEL, "object": "model", "type": "model", "display_name": MODEL,
                         "created_at": "2026-01-01T00:00:00Z"}
                self.answer(json.dumps({"object": "list", "data": [model], "has_more": False}).encode())

            def do_POST(self):
                text = self.read_body()
                path = self.path.split("?")[0]
                with api.lock:
                    api.requests.append((path, text))
                try:
                    body = json.loads(text)
                except ValueError:
                    body = {}
                if path.endswith("/responses"):
                    self.answer(api.responses(body), "text/event-stream")
                elif path.endswith("/messages"):
                    self.answer(api.messages(body), "text/event-stream" if body.get("stream") else "application/json")
                elif path.endswith("/chat/completions"):
                    self.answer(api.chat(body), "text/event-stream" if body.get("stream") else "application/json")
                elif path.endswith("/count_tokens"):
                    self.answer(b'{"input_tokens": 10}')
                else:
                    self.answer(b"{}", code=404)

            def read_body(self):
                length = self.headers.get("Content-Length")
                if length is not None:
                    raw = self.rfile.read(int(length))
                else:
                    raw = b""
                    while size := int(self.rfile.readline().strip() or b"0", 16):
                        raw += self.rfile.read(size)
                        self.rfile.readline()
                    self.rfile.readline()
                if self.headers.get("Content-Encoding") == "gzip":
                    raw = gzip.decompress(raw)
                return raw.decode("utf-8", "replace")

        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.httpd.daemon_threads = True
        self.httpd.handle_error = lambda *_: None  # an agent that hangs up
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def close(self):
        self.httpd.shutdown()

    def text(self):
        with self.lock:
            return "\n".join(f"{path} {body}" for path, body in self.requests)

    def responses(self, body):
        items = [i for i in body.get("input") or [] if isinstance(i, dict)] if isinstance(body.get("input"), list) else []
        done = any(str(i.get("type", "")).endswith("call_output") for i in items)
        # Newer models get their tools as an item of the input, some of them in a namespace.
        given = [t for i in items if i.get("type") == "additional_tools" for t in i.get("tools") or []]
        space = next((t["name"] for t in given if t.get("type") == "namespace"
                      and any(x.get("name") == "exec" for x in t.get("tools") or [])), None)
        given = [x for t in given for x in (t.get("tools") or [] if t.get("type") == "namespace" else [t])]
        tools = {t.get("name") for t in (body.get("tools") or []) + given}
        item = {"type": "message", "role": "assistant", "id": "m1", "content": [{"type": "output_text", "text": DONE}]}
        call = {"id": "f1", "call_id": "c1"}
        if done or not tools:
            pass
        elif "shell_command" in tools or "exec_command" in tools:
            name, key = ("shell_command", "command") if "shell_command" in tools else ("exec_command", "cmd")
            item = {"type": "function_call", "name": name, "arguments": json.dumps({key: self.command}), **call}
        elif "exec" in tools:  # a script that calls the shell tool
            js = f"text(JSON.stringify(await tools.exec_command({{cmd: {json.dumps(self.command)}}})));"
            item = {"type": "custom_tool_call", "name": "exec", "input": js, **call, **({"namespace": space} if space else {})}
        usage = {"input_tokens": 1, "input_tokens_details": {"cached_tokens": 0}, "output_tokens": 1,
                 "output_tokens_details": {"reasoning_tokens": 0}, "total_tokens": 2}
        return sse([{"type": "response.created", "response": {"id": "r1"}},
                    {"type": "response.output_item.done", "output_index": 0, "item": item},
                    {"type": "response.completed", "response": {"id": "r1", "usage": usage}}])

    def messages(self, body):
        done = "tool_result" in json.dumps(body.get("messages") or [])
        shell = next((t["name"] for t in body.get("tools") or [] if t.get("name") in ("Bash", "PowerShell")), None)
        usage = {"input_tokens": 1, "output_tokens": 1}
        msg = {"id": "msg_1", "type": "message", "role": "assistant", "model": body.get("model", MODEL), "content": [],
               "stop_reason": None, "stop_sequence": None, "usage": usage}
        if shell and not done:
            block, stop = {"type": "tool_use", "id": "toolu_1", "name": shell, "input": {}}, "tool_use"
            asked = json.dumps({"command": self.command, "description": "probe"})
            delta = {"type": "input_json_delta", "partial_json": asked}
        else:
            block, stop, delta = {"type": "text", "text": ""}, "end_turn", {"type": "text_delta", "text": DONE}
        if not body.get("stream"):
            return json.dumps({**msg, "content": [{"type": "text", "text": DONE}], "stop_reason": "end_turn"}).encode()
        return sse([{"type": "message_start", "message": msg},
                    {"type": "content_block_start", "index": 0, "content_block": block},
                    {"type": "content_block_delta", "index": 0, "delta": delta},
                    {"type": "content_block_stop", "index": 0},
                    {"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": None}, "usage": usage},
                    {"type": "message_stop"}])

    def chat(self, body):
        done = any(m.get("role") == "tool" for m in body.get("messages") or [])
        tools = {t.get("function", {}).get("name") for t in body.get("tools") or []}
        shell = next((t for t in ("bash", "shell") if t in tools), None)
        usage = {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
        base = {"id": "c1", "object": "chat.completion.chunk", "created": 1, "model": body.get("model", MODEL)}
        if shell and not done:
            asked = json.dumps({"command": self.command, "description": "probe"})
            call = {"index": 0, "id": "call_1", "type": "function", "function": {"name": shell, "arguments": asked}}
            delta, stop = {"role": "assistant", "tool_calls": [call]}, "tool_calls"
        else:
            delta, stop = {"role": "assistant", "content": DONE}, "stop"
        if not body.get("stream"):
            message = {"role": "assistant", "content": DONE}
            return json.dumps({**base, "object": "chat.completion", "usage": usage,
                               "choices": [{"index": 0, "message": message, "finish_reason": "stop"}]}).encode()
        chunks = [{**base, "choices": [{"index": 0, "delta": delta, "finish_reason": None}]},
                  {**base, "choices": [{"index": 0, "delta": {}, "finish_reason": stop}], "usage": usage}]
        return sse(chunks, named=False) + b"data: [DONE]\n\n"
