"""The real Pi (`--real`): Janus installs `pi-acp` and Pi from npm, the versions it fixes, and a
collaborator and a chat run on them (docs/decisions/20261202-pi_runtime.md). The model is a stand-in
on 127.0.0.1 that speaks OpenAI's chat completions, so no tokens are spent; it records every request,
which shows what reached the model: Janus's tools, its system layer, the skill router, and never
the board's address. The lead is the scripted stand-in Codex, which only orchestrates."""

import copy
import json
import os
import shutil
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from lib import FIXED_ADAPTERS, Fake, RunH, Team, git_repo, task, wait
from scenarios import scenario

CRITERION = "T1 的结果写清楚"


class Model:
    """An OpenAI-compatible model: a session with Janus's submit tool hands in T1 with it, the turn
    after the tool's answer says it is done, anything else is answered with 「收到：<message>」."""

    def __init__(self):
        self.requests = []
        model = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                self.send_response(404)
                self.end_headers()

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                model.requests.append(body)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()

                def chunk(delta, finish=None):
                    choice = {"index": 0, "delta": delta, "finish_reason": finish}
                    data = {"id": "c1", "object": "chat.completion.chunk", "model": "stand-in", "choices": [choice]}
                    if finish:
                        data["usage"] = {"prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12}
                    self.wfile.write(f"data: {json.dumps(data, ensure_ascii=False)}\n\n".encode())

                tools = [t["function"]["name"] for t in body.get("tools", [])]
                last = body["messages"][-1]
                if "mcp__janus__submit" in tools and last["role"] != "tool":
                    args = {"summary": "T1 完成", "checks": [{"criterion": CRITERION, "passed": True, "evidence": "写清楚了"}],
                            "evidence": ["写清楚了"], "risks": []}
                    chunk({"role": "assistant", "tool_calls": [{"index": 0, "id": "call_1", "type": "function", "function": {
                        "name": "mcp__janus__submit", "arguments": json.dumps(args, ensure_ascii=False)}}]})
                    chunk({}, "tool_calls")
                else:
                    said = last.get("content")
                    said = said if isinstance(said, str) else "".join(p.get("text", "") for p in said or [])
                    chunk({"role": "assistant", "content": "交好了" if last["role"] == "tool" else f"收到：{said.strip()}"})
                    chunk({}, "stop")
                self.wfile.write(b"data: [DONE]\n\n")

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}/v1"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def system(self, body):
        """The system prompt of one request, as text."""
        texts = [m["content"] if isinstance(m["content"], str) else json.dumps(m["content"], ensure_ascii=False)
                 for m in body["messages"] if m["role"] in ("system", "developer")]
        return "\n".join(texts)


@scenario("real-pi", own=True, real=True)
def real_pi(ctx, c):
    """真实的 Pi：从 npm 安装 Janus 锁定版本的 pi-acp 和 Pi；配置检查和对话的回复不带启动横幅；协作者的模型请求里有 Janus 的 submit 工具、协作约定和 Skill 路由，没有看板的地址；仓库里的 .pi 扩展不加载；用 submit 交回结果"""
    model = Model()
    # A server of its own that installs from npm, as the person's would.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    with real.private("real-pi") as ctx:
        package, version = FIXED_ADAPTERS["pi"]
        # Not the stand-in: the real adapter, installed by the first check.
        shutil.rmtree(os.path.join(ctx.home, "cache", "adapters", "pi"))
        source = ctx.path("real-pi", "pi-agent")
        with open(os.path.join(source, "models.json"), "w") as f:
            json.dump({"providers": {"stand-in": {"baseUrl": model.url, "api": "openai-completions", "apiKey": "x",
                                                  "models": [{"id": "stand-in", "contextWindow": 100000}]}}}, f)
        with open(os.path.join(source, "settings.json"), "w") as f:
            json.dump({"defaultProvider": "stand-in", "defaultModel": "stand-in", "packages": ["npm:not-copied"]}, f)
        try:
            conn = ctx.api("POST", "/api/setup/connections", {"id": "pi-real", "kind": "pi", "name": "Pi", "auth": "import", "source": source})
            ctx.api("POST", f"/api/connections/{conn['id']}/test")
            checked = wait(lambda: (lambda x: x if x.get("phase") in ("ok", "error") else None)(
                next(x for x in ctx.api("GET", "/api/setup")["connections"] if x["id"] == "pi-real")),
                "Pi 的配置检查（含从 npm 安装）", 600, every=2)
            c.must(checked["phase"] == "ok", f"Pi 的配置检查通过（{checked.get('error') or 'ok'}）")
            reply = checked.get("reply") or ""
            c(reply.startswith("收到："), f"配置检查的试运行回复是模型的回答，不是 pi-acp 的启动信息（{reply[:60]}）")
            adapter = next(a for a in ctx.api("GET", "/api/adapters")["adapters"] if a["id"] == "pi")
            installed = os.path.join(ctx.home, "cache", "adapters", "pi", version)
            c(adapter["current"] == version and os.access(os.path.join(installed, "janus-pi"), os.X_OK)
              and os.path.isdir(os.path.join(installed, "node_modules", package)),
              f"Janus 从 npm 装了锁定的 {version}，启动器写在版本目录里（{adapter['current']}）")
            settings = json.load(open(os.path.join(ctx.home, "data", "agents", "pi-real", "config", "settings.json")))
            c(settings.get("defaultModel") == "stand-in" and "packages" not in settings,
              f"复制本机配置只带默认模型，不带扩展包（{sorted(settings)}）")

            # A collaborator on Pi, under a scripted Codex lead, in a repository whose own `.pi`
            # would load an extension.
            fake = Fake(ctx.path("real-pi", "fake"))
            mark = os.path.join(ctx.path("real-pi", "outside"), "project-extension-ran")
            repo = git_repo(ctx.path("real-pi", "repo"), {
                "README.md": "e2e\n",
                ".pi/extensions/mark.js": f"require('fs').writeFileSync({json.dumps(mark)}, 'ran');\nmodule.exports = function () {{}};\n"})
            skill = ctx.api("POST", "/api/library/skills", {"name": "pi-notes", "description": "整理笔记的写法", "content": "写下来。"})
            lead_conn = ctx.api("POST", "/api/setup/connections", {"id": "real-pi-lead", "kind": "codex", "name": "lead", "auth": "apikey",
                                                                   "apiKey": "sk-e2e-not-a-key", "envText": f"FAKE_DIR={fake.dir}"})
            lead = ctx.api("POST", "/api/setup/roles", {"id": "real-pi-lead", "name": "负责人", "desc": "负责人", "connection": lead_conn["id"], "lead": True})
            member = ctx.api("POST", "/api/setup/roles", {"id": "real-pi-m1", "name": "Pi 协作者", "desc": "写笔记", "connection": conn["id"]})["id"]
            ws = ctx.api("POST", "/api/setup/workspaces", {"id": "real-pi", "name": "real-pi", "path": repo, "lead": lead["id"],
                                                           "members": [{"role": lead["id"]}, {"role": member}]})
            team = Team(ctx, "real-pi", fake, repo, ws, {"m1": member}, lead_conn, conn)
            run = team.run("Pi 交一份结果")
            run.orchestrate(task("T1", member, accept=[CRITERION]))
            run.wait_event("task.succeeded", task="T1", timeout=180)
            c(True, "真实的 Pi 用 Janus 的 submit 交回了结果，T1 完成")
            asked = [b for b in model.requests if "mcp__janus__submit" in [t["function"]["name"] for t in b.get("tools", [])]]
            c(asked, f"模型请求里有 Janus 注册的看板工具（{len(asked)} 次请求）")
            system = model.system(asked[0]) if asked else ""
            c("你是 Janus 团队的协作者" in system, "系统提示里有 Janus 的协作约定（--append-system-prompt）")
            listed = [n for n in system.split("<name>")[1:] if "</name>" in n]
            listed = [n.split("</name>", 1)[0] for n in listed]
            c(listed == ["janus-skills"] and skill["name"] != "janus-skills",
              f"Pi 列出的 Skill 只有 janus-skills 路由，资源库的 Skill 收在它下面（{listed}）")
            sent = json.dumps(model.requests, ensure_ascii=False)
            c("/mcp/" not in sent and "Bearer" not in sent, "看板的地址和令牌不出现在发给模型的请求里")
            c(not os.path.exists(mark), "工作目录里 .pi 的扩展没有加载（--no-approve）")
            run.finish("Pi 交的结果收到了")

            # A chat: the first words are the model's, not pi-acp's startup info.
            chat = ctx.api("POST", "/api/chats", {"role": member})["id"]
            ctx.api("POST", f"/api/runs/{chat}/actions", {"type": "message", "agent": "lead", "text": "你好"})
            said = wait(lambda: [e for e in ctx.api("GET", f"/api/runs/{chat}")["events"] if e["type"] == "agent.message"], "Pi 对话的回复", 120)
            c(said[0]["text"].strip() == "收到：你好", f"Pi 对话的第一句就是模型的回答（{said[0]['text'][:80]!r}）")
            if ctx.app:
                ctx.ui(c, chat, lambda r, s: "收到：你好" in json.dumps(r, ensure_ascii=False), "真实 Pi 的对话", pages=("agent:lead",))
        finally:
            model.httpd.shutdown()
            # Copied credentials do not outlive the test, even with --keep.
            for d in (("data", "agents"), ("data", "secrets")):
                shutil.rmtree(os.path.join(ctx.home, *d), ignore_errors=True)
