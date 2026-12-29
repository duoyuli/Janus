"""The real Pi (`--real`): Janus installs `pi-acp` and Pi from npm, the versions it fixes, and a
collaborator and a chat run on them. The model is a stand-in
on 127.0.0.1 that speaks OpenAI's chat completions, so no tokens are spent; it records every request,
which shows what reached the model: Janus's tools, its system layer, the skill router, and never
the board's address. The lead is the scripted stand-in Codex, which only orchestrates."""

import copy
import json
import os
import shutil
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from app import drawn
from lib import FIXED_RUNTIMES, Fake, Team, git_repo, subtask, wait
from scenarios import scenario

CRITERION = "T1 的结果写清楚"

# What an endpoint refuses with, and what the chat then says. The quota comes last: the Agent is left alone after it.
REFUSED = [
    (401, {"message": "Incorrect API key provided: e2e-gw-key.", "code": "invalid_api_key"}, "凭据失效"),
    (403, {"message": "Forbidden"}, "拒绝了请求"),
    (404, {"message": "The model `x` does not exist", "code": "model_not_found"}, "模型不存在"),
    (500, {"message": "boom"}, "服务商暂时出了问题"),
    (429, {"message": "You exceeded your current quota.", "code": "insufficient_quota"}, "额度用完"),
]


class Model:
    """An OpenAI-compatible model: a session with Janus's submit tool hands in T1 with it, the turn
    after the tool's answer says it is done, anything else is answered with 「收到：<message>」."""

    def __init__(self):
        self.requests = []
        # The model list, as a custom API serves it, and the credential each list request came with.
        self.listed = []
        # What a request for an answer, and one for the list, are refused with: a status and an error.
        self.refuses = None
        model = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                if not self.path.endswith("/models"):
                    self.send_response(404)
                    self.end_headers()
                    return
                model.listed.append(self.headers.get("Authorization"))
                if model.refuses:
                    return self.refuse()
                body = json.dumps({"data": [
                    {"id": "stand-in-a", "context_window": 64000, "max_output_tokens": 4000},
                    {"id": "stand-in-b", "display_name": "Stand-in B"},
                    {"id": "text-embedding-stand-in", "type": "embedding"}]}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def refuse(self):
                status, error = model.refuses
                body = json.dumps({"error": error}).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if model.refuses:
                    return self.refuse()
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
                    args = {"summary": "T1 完成"}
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


@scenario("real-pi", own=True, real=True, budget=None)
def real_pi(ctx, c):
    """真实的 Pi：从 npm 安装 Janus 锁定版本的 pi-acp 和 Pi；配置检查和对话的回复不带启动横幅；自定义 API 从地址拉到模型列表（去掉 embedding，默认模型排第一）并用默认模型回复；协作者的模型请求里有 Janus 的 submit 工具、协作约定和 Skill 路由，没有看板的地址；仓库里的 .pi 扩展不加载；用 submit 交回结果；模型接口报错（Key 不对、额度用完、没有权限、模型不存在、服务出错）时对话写明原因，Key 不外露；应用的设置、协作者的会话和对话里看到的和这些一致"""
    model = Model()
    # A server of its own that installs from npm, as the person's would.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    with real.private("real-pi") as ctx:
        package, version = FIXED_RUNTIMES["pi"]
        # Not the stand-in: the real runtime, installed by the first check.
        shutil.rmtree(os.path.join(ctx.home, "cache", "runtimes", "pi"))
        source = ctx.path("real-pi", "pi-agent")
        with open(os.path.join(source, "models.json"), "w") as f:
            json.dump({"providers": {"stand-in": {"baseUrl": model.url, "api": "openai-completions", "apiKey": "x",
                                                  "models": [{"id": "stand-in", "contextWindow": 100000}]}}}, f)
        with open(os.path.join(source, "settings.json"), "w") as f:
            json.dump({"defaultProvider": "stand-in", "defaultModel": "stand-in", "packages": ["npm:not-copied"]}, f)
        try:
            agent = ctx.api("POST", "/api/setup/agents", {"id": "pi-real", "kind": "pi", "name": "Pi", "auth": "import", "source": source})
            ctx.api("POST", f"/api/agents/{agent['id']}/check")
            checked = wait(lambda: (lambda x: x if x.get("phase") in ("ok", "error") else None)(
                next(x for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] == "pi-real")),
                "Pi 的配置检查（含从 npm 安装）", 600, every=2)
            c.must(checked["phase"] == "ok", f"Pi 的配置检查通过（{checked.get('error') or 'ok'}）")
            reply = checked.get("reply") or ""
            c(reply.startswith("收到："), f"配置检查的试运行回复是模型的回答，不是 pi-acp 的启动信息（{reply[:60]}）")
            runtime = next(a for a in ctx.api("GET", "/api/runtimes")["runtimes"] if a["id"] == "pi")
            installed = os.path.join(ctx.home, "cache", "runtimes", "pi", version)
            c(runtime["current"] == version and os.access(os.path.join(installed, "janus-pi"), os.X_OK)
              and os.path.isdir(os.path.join(installed, "node_modules", package)),
              f"Janus 从 npm 装了锁定的 {version}，启动器写在版本目录里（{runtime['current']}）")
            # A custom API: Pi reads the endpoint's models and answers with the default one.
            gw = ctx.api("POST", "/api/setup/agents", {"id": "pi-gw", "kind": "pi", "name": "Pi 网关", "auth": "apikey",
                                                            "api": "openai-completions", "baseUrl": model.url, "apiKey": "e2e-gw-key",
                                                            "model": "stand-in-b"})
            ctx.api("POST", f"/api/agents/{gw['id']}/check")
            seen = len(model.requests)
            checked = wait(lambda: (lambda x: x if x.get("phase") in ("ok", "error") else None)(
                next(x for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] == "pi-gw")),
                "Pi 自定义 API 的配置检查", 180, every=2)
            c.must(checked["phase"] == "ok", f"Pi 自定义 API 的配置检查通过（{checked.get('error') or 'ok'}）")
            offered = [o.get("value") or o.get("id") for o in (checked.get("options") or {}).get("model", {}).get("options", [])]
            c([o.split("/")[-1] for o in offered] == ["stand-in-b", "stand-in-a"],
              f"模型列表来自地址的 /models：默认模型在前，embedding 去掉（{offered}）")
            c(model.listed and model.listed[-1] == "Bearer e2e-gw-key", f"拉模型列表带的是填写的 API Key（{model.listed}）")
            asked = [b.get("model") for b in model.requests[seen:]]
            c(asked and set(asked) == {"stand-in-b"}, f"试运行用默认模型请求（{asked}）")
            c(checked.get("reply", "").startswith("收到："), f"试运行的回复来自自定义 API（{checked.get('reply', '')[:40]}）")
            pi_env = os.path.join(ctx.home, "data", "agents", "pi-gw")
            leaked = [f for root, _, files in os.walk(pi_env) for f in files
                      if "e2e-gw-key" in open(os.path.join(root, f), errors="ignore").read()]
            c(not leaked, f"Key 不写进 Pi 的配置目录（{leaked}）")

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
            lead_agent = ctx.api("POST", "/api/setup/agents", {"id": "real-pi-lead", "kind": "codex", "name": "lead", "auth": "apikey",
                                                                   "apiKey": "sk-e2e-not-a-key", "envText": f"FAKE_DIR={fake.dir}"})
            lead = ctx.api("POST", "/api/setup/employees", {"id": "real-pi-lead", "name": "负责人", "duty": "负责人", "agent": lead_agent["id"], "lead": True})
            member = ctx.api("POST", "/api/setup/employees", {"id": "real-pi-m1", "name": "Pi 协作者", "duty": "写笔记", "agent": agent["id"]})["id"]
            seat = {"employee": lead["id"]}
            preset = ctx.api("POST", "/api/setup/presets", {"id": "real-pi", "name": "real-pi", "lead": seat, "seats": [seat, {"employee": member}]})
            project = ctx.api("POST", "/api/setup/projects", {"id": "real-pi", "name": "real-pi", "path": repo, "who": {"preset": preset["id"]}, "readCommits": False})
            team = Team(ctx, "real-pi", fake, repo, project, preset, {"m1": member}, lead_agent, agent)
            run = team.run("Pi 交一份结果")
            run.orchestrate(subtask("T1", member, accept=[CRITERION]))
            run.wait_event("subtask.succeeded", subtask="T1", timeout=180)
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
            chat = ctx.open_chat(member, opened=False)
            chat.act("message", member="lead", text="你好")
            said = wait(lambda: chat.has("member.message"), "Pi 对话的回复", 120)
            c(said[0]["text"].strip() == "收到：你好", f"Pi 对话的第一句就是模型的回答（{said[0]['text'][:80]!r}）")
            # pi-acp reads what Pi writes with a reader that also splits lines at U+2028 and U+2029.
            pasted = "第一段\u2028第二段\u2029第三段"
            chat.act("message", member="lead", text=pasted)
            said = wait(lambda: chat.has("member.message")[1:], "Pi 回答带行分隔符的消息", 120)
            c(said[0]["data"].get("text", said[0]["text"]).strip() == f"收到：{pasted}", f"带行分隔符（U+2028、U+2029）的消息 Pi 照常回答，文字没变（{said[0]['text']!r}）")
            # The endpoint refuses, its model list too: the chat says why, whatever pi-acp makes of the turn.
            gw_member = ctx.api("POST", "/api/setup/employees", {"id": "real-pi-gw", "name": "Pi 网关", "duty": "写笔记", "agent": gw["id"]})["id"]
            for status, error, title in REFUSED:
                model.refuses = (status, error)
                chat_failed = ctx.open_chat(gw_member, opened=False)
                chat_failed.act("message", member="lead", text="你好")
                wait(lambda: chat_failed.has("run.failed"), f"接口答 {status} 后对话失败", 60)
                problem = ctx.api("GET", f"{ctx.at(chat_failed.id)}/view")["run"]["problem"]
                c(title in problem["title"], f"接口答 {status}：对话写明「{problem['title']}」")
                kept = json.dumps(chat_failed.events(), ensure_ascii=False)
                c("e2e-gw-key" not in kept and not chat_failed.has("member.message"), f"接口答 {status}：记录里没有 Key，也没有当成回复的话")
            model.refuses = None
            if ctx.app:
                words = lambda r: [x["text"].strip() for x in r["conversations"]["member:lead"]["rows"] if x["kind"] in ("reply", "text")]
                ctx.ui(c, chat.id, lambda r, s: words(r) == ["收到：你好", f"收到：{pasted}"], "真实 Pi 的对话里只有模型的那两句回答，没有启动信息", pages=("talk",))
                ctx.ui(c, run.id, lambda r, s: any(x.get("type") == "result.submitted" for x in r["conversations"]["subtask:T1"]["rows"]),
                       "Pi 协作者的会话里有交回的结果", pages=("subtask:T1",), on=("page subtask:T1",))
                st = ctx.app.until(lambda s: any(a["id"] == "pi" and a["current"] == version for a in s["runtimes"]), "设置里 Pi 的运行组件是装好的版本",
                                   "reload", "open settings:agents", show=lambda s: s["runtimes"])
                c({"pi-real", "pi-gw"} <= {a if isinstance(a, str) else a["id"] for a in st["agents"]}, f"应用：设置里列着这两个 Pi，运行组件是 {version}")
                ctx.app.do("shot real-pi-settings", "close-sheet")
                c(drawn(ctx.app.picture("real-pi-settings")), "应用：设置的 Agent 页画出来了（real-pi-settings.png）")
        finally:
            model.httpd.shutdown()
            # Copied credentials do not outlive the test, even with --keep.
            for d in (("data", "agents"), ("data", "secrets")):
                shutil.rmtree(os.path.join(ctx.home, *d), ignore_errors=True)
