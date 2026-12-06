"""The steward's real sidecar (`--real`): Janus installs `backend/steward` and the pi SDK from
npm, the versions its lock file fixes, and judges a notification with it (docs/domains/20261206-steward_judging.md#judging).
The model is a stand-in on 127.0.0.1 that speaks OpenAI's chat completions, so no tokens are spent;
it records every request, which shows how many reached the model per attempt: one when the model
fails (the SDK does not retry), two when the first hand-in is wrong and corrected, never more.
A picture sent to the steward then reaches the model as an image part of the person's message,
in Chat Completions and, with the format switched, in OpenAI Responses."""

import base64
import copy
import json
import os
import re
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from lib import wait
from scenarios import scenario
from scenarios.steward import PNG, notification_db

APP = "com.example.e2e-chat"


class Model:
    """An OpenAI-compatible model for judging: the first judging request fails (HTTP 500); after
    that a batch is first handed in with nothing decided, and once the error comes back, with every
    event told in one group. Other wakes (the person's message, the first organize of a new wiki)
    are answered in words and kept apart, in `others`."""

    def __init__(self):
        self.requests = []
        self.others = []
        self.responses = []
        model = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if self.path.endswith("/responses"):
                    # OpenAI Responses: the person's message, answered in words.
                    model.responses.append(body)
                    self.send_response(200)
                    self.send_header("Content-Type", "text/event-stream")
                    self.end_headers()
                    done = {"type": "message", "id": "m1", "role": "assistant", "status": "completed",
                            "content": [{"type": "output_text", "text": "看到了", "annotations": []}]}
                    for e in ({"type": "response.created", "response": {"id": "r1", "status": "in_progress", "output": []}},
                              {"type": "response.output_item.added", "output_index": 0,
                               "item": {"type": "message", "id": "m1", "role": "assistant", "status": "in_progress", "content": []}},
                              {"type": "response.output_text.delta", "output_index": 0, "content_index": 0, "item_id": "m1", "delta": "看到了"},
                              {"type": "response.output_item.done", "output_index": 0, "item": done},
                              {"type": "response.completed", "response": {"id": "r1", "status": "completed", "output": [done],
                                                                          "usage": {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2}}}):
                        self.wfile.write(f"event: {e['type']}\ndata: {json.dumps(e, ensure_ascii=False)}\n\n".encode())
                    return
                judging = any(t.get("function", {}).get("name") == "submit_decisions" for t in body.get("tools", []))
                (model.requests if judging else model.others).append(body)
                if judging and len(model.requests) == 1:
                    self.send_response(500)
                    self.send_header("Content-Type", "application/json")
                    self.end_headers()
                    self.wfile.write(b'{"error": {"message": "stand-in model down"}}')
                    return
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                text = "\n".join(m["content"] if isinstance(m["content"], str) else "".join(p.get("text", "") for p in m["content"] or [])
                                 for m in body["messages"] if m["role"] == "user")
                found = re.search(r"batch[:：]\s*(\S+)", text)
                if not judging or not found:
                    # Not a judgment: the person's message, answered in words.
                    chunk = {"id": "c1", "object": "chat.completion.chunk", "model": "stand-in",
                             "choices": [{"index": 0, "delta": {"role": "assistant", "content": "看到了"}, "finish_reason": "stop"}]}
                    self.wfile.write(f"data: {json.dumps(chunk, ensure_ascii=False)}\n\n".encode())
                    self.wfile.write(b"data: [DONE]\n\n")
                    return
                batch = found.group(1)
                events = re.findall(r'<event id="([^"]+)" evidence="([^"]+)"', text)
                if body["messages"][-1]["role"] == "tool":
                    args = {"batch": batch, "skips": [],
                            "tells": [{"events": [e for e, _ in events], "title": "合同今天要签", "evidence": [events[0][1]], "next": "看一眼"}]}
                else:
                    args = {"batch": batch, "tells": [], "skips": []}
                call = {"index": 0, "id": f"call_{len(model.requests)}", "type": "function",
                        "function": {"name": "submit_decisions", "arguments": json.dumps(args, ensure_ascii=False)}}
                for data in ({"role": "assistant", "tool_calls": [call]}, None):
                    choice = {"index": 0, "delta": data or {}, "finish_reason": None if data else "tool_calls"}
                    chunk = {"id": "c1", "object": "chat.completion.chunk", "model": "stand-in", "choices": [choice]}
                    self.wfile.write(f"data: {json.dumps(chunk, ensure_ascii=False)}\n\n".encode())
                self.wfile.write(b"data: [DONE]\n\n")

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}/v1"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()


@scenario("real-steward", own=True, real=True, budget=None)
def real_steward(ctx, c):
    """管家的真实 sidecar：从 npm 安装锁定版本的 pi SDK，判断一条设成「主动判断」的应用的通知；模型出错的那次尝试只发了一次请求（SDK 不自动重试），重试时先交错、改正后交对，共两次请求，交对后不再请求；判断会话只有 submit_decisions 一个工具"""
    model = Model()
    # A server of its own that installs from npm, as the person's would, with a home folder of its
    # own for Notification Center's database.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    real.host_home = ctx.path("real-steward", "host-home")
    with real.private("real-steward") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": model.url, "model": "stand-in", "key": "sk-e2e-not-a-key",
                                                       "quietFrom": "00:00", "quietTo": "00:00"})
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            usernoted = os.path.join(real.host_home, "Library", "Group Containers", "group.com.apple.usernoted", "db2", "db")
            notification_db(usernoted, [(APP, "王总", "旧的一条，打开主动判断之前收到的")])
            note = ctx.api("POST", "/api/steward/sources", {"kind": "notifications"})
            ctx.api("PUT", f"/api/steward/sources/{note['id']}", {"apps": [{"app": APP, "tier": "judge"}]})
            # Only what is delivered after the app entered its tier is judged, to the millisecond:
            # written at once, the new row can share the millisecond and count as before.
            time.sleep(0.01)
            notification_db(usernoted, [(APP, "王总", "合同今天下班前要签字")], ago=0)
            ctx.api("POST", "/api/steward/collect", timeout=60)
            today = lambda: {t["label"]: t["n"] for t in ctx.api("GET", "/api/steward?lang=zh")["seen"]["today"]}
            # A look of the minute's own that began before the app was put on judge reads past the
            # new row; the next look's rescan of the last 30 minutes keeps it.
            wait(lambda: today()["看了"] >= 1, "新来的那条成了要判断的事", 90)
            c.must(today()["看了"] == 1, f"只有打开主动判断之后来的那条成了要判断的事（{today()}）")
            # The first attempt installs the sidecar from npm and meets the model's error; the
            # next tick, a minute on, tries the same batch again.
            told = wait(lambda: today()["告诉你"] == 1, "真实 sidecar 判断完这件事", 600, every=5)
            c(told, "真实的 sidecar 第二次尝试判断完，告诉了用户")
            asked = model.requests
            tools = [sorted(t["function"]["name"] for t in b.get("tools", [])) for b in asked]
            c(len(asked) == 3, f"模型共收到 3 次请求：出错的那次尝试 1 次（SDK 没有自动重试），重试的那次先交错、改正后交对共 2 次，交对后不再请求（{len(asked)} 次）")
            c(all(t == ["submit_decisions"] for t in tools), f"每次请求只带 submit_decisions 一个工具（{tools}）")
            c(len(asked) == 3 and asked[2]["messages"][-1]["role"] == "tool" and "empty" in json.dumps(asked[2]["messages"][-1], ensure_ascii=False),
              "第二次请求带着 Janus 退回的错误码（交了空的决定）")
            view = ctx.api("GET", "/api/steward?lang=zh")
            tell = next((m for m in view["messages"] if m["kind"] == "tell"), None)
            c(tell is not None and tell["parts"]["title"] == "合同今天要签" and "合同今天下班前要签字" in tell["parts"]["fact"],
              f"对话里一条「主动告诉你」，出处是 Rust 从证据写的（{tell and tell['parts']['fact']}）")
            c("旧的一条" not in json.dumps(asked, ensure_ascii=False) and "sk-e2e-not-a-key" not in json.dumps(asked + model.others, ensure_ascii=False),
              "打开之前收到的那条没交给判断；密钥只在请求头里，不在请求体里")

            # A picture sent to the steward reaches the model through the real pi SDK, as an
            # image part of the person's message.
            png = base64.b64encode(PNG).decode()
            ctx.api("POST", "/api/steward/messages", {"text": "这是什么", "images": [{"data": png, "name": "a.png"}]}, timeout=120)
            last = [m for m in model.others[-1]["messages"] if m["role"] == "user"][-1]
            parts = last["content"] if isinstance(last["content"], list) else []
            urls = [p.get("image_url", {}).get("url", "") for p in parts if p.get("type") == "image_url"]
            c(urls == [f"data:image/png;base64,{png}"], f"图片作为这句话的一部分发给了模型（{[u[:30] for u in urls]}）")

            # The same, in OpenAI Responses: requests go to <address>/responses, the picture an
            # input_image part.
            ctx.api("PUT", "/api/steward/settings", {"api": "openai_responses"})
            ctx.api("POST", "/api/steward/messages", {"text": "这又是什么", "images": [{"data": png, "name": "b.png"}]}, timeout=120)
            c(len(model.responses) == 1, f"换成 OpenAI Responses 后请求发到「地址/responses」（{len(model.responses)} 次）")
            said = [i for i in (model.responses[-1]["input"] if model.responses else []) if i.get("role") == "user"]
            parts = said[-1]["content"] if said and isinstance(said[-1]["content"], list) else []
            urls = [p.get("image_url", "") for p in parts if p.get("type") == "input_image"]
            c(urls == [f"data:image/png;base64,{png}"], f"图片作为 input_image 发给了 Responses 接口（{[u[:30] for u in urls]}）")
            last = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]
            c(last["text"] == "看到了", f"Responses 的回答写进了对话（{last['text']}）")
        finally:
            model.httpd.shutdown()
