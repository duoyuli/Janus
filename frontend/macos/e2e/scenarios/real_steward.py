"""The steward's real sidecar (`--real`): Janus installs `backend/crates/janus-assets/sidecar` and the pi SDK from
npm, the versions its lock file fixes, and answers the person with it.
The model is a stand-in on 127.0.0.1 that speaks OpenAI's chat completions, so no tokens are spent;
it records every request, which shows one request per answer and the conversation's fixed tools.
A message the model says is too long for it is answered once the sidecar folded the older
conversation into a summary the model wrote, which Janus keeps and shows.
A picture sent to the steward then reaches the model as an image part of the person's message,
in Chat Completions and, with the format switched, in OpenAI Responses.
Words with the separators U+2028 and U+2029 in them, as text pasted from WeChat has, reach the model
as they were from each place they can stand, before and after a restart (`real-steward-lines`).
A long conversation is folded once the person is quiet, and a message or a clear that comes meanwhile
gives the fold up (`real-steward-fold`)."""

import base64
import copy
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import quote

from lib import wait
from scenarios import scenario
from scenarios.steward import PNG, same_view, shot

# The conversation's tools with no project turned on, account tool or folder opened to it (`tools::definitions`),
# and the shell, on by default (`agent::shell`).
FRONT = sorted(["search_items", "read_item", "search_conversation", "wiki_pages", "read_page", "wiki_search", "edit_page",
                "add_follow_up", "update_follow_up", "close_follow_up", "propose_routine", "set_routine", "shell",
                # Handing work off: to a temporary chat when no project is on; every project and run seen.
                "overview", "list_projects", "list_people", "run_status", "dispatch", "tell_run", "answer_run", "stop_run",
                "retry_run", "wake_loop"])


def _text(message):
    """A chat completions message's words."""
    said = message.get("content") or ""
    return said if isinstance(said, str) else "".join(p.get("text", "") for p in said)


def stream(handler, path, said, thought=None):
    """Answer a request to `path` with the words `said`, streamed as its API does (Anthropic Messages, OpenAI
    Responses, Chat Completions); with `thought`, a thinking block first (Anthropic Messages alone). It counts no
    tokens, so the sidecar goes by its own estimate of the context."""
    handler.send_response(200)
    handler.send_header("Content-Type", "text/event-stream")
    handler.end_headers()
    if path.endswith("/messages"):
        blocks = [("thinking", {"thinking": "", "signature": ""}, "thinking_delta", thought)] if thought else []
        blocks.append(("text", {"text": ""}, "text_delta", said))
        events = [{"type": "message_start", "message": {"id": "m1", "type": "message", "role": "assistant", "model": "stand-in", "content": [],
                                                        "stop_reason": None, "usage": {"input_tokens": 0, "output_tokens": 0}}}]
        for i, (kind, empty, delta, words) in enumerate(blocks):
            events += [{"type": "content_block_start", "index": i, "content_block": {"type": kind, **empty}},
                       {"type": "content_block_delta", "index": i, "delta": {"type": delta, kind: words}},
                       {"type": "content_block_stop", "index": i}]
        events += [{"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 0}}, {"type": "message_stop"}]
    elif path.endswith("/responses"):
        done = {"type": "message", "id": "m1", "role": "assistant", "status": "completed",
                "content": [{"type": "output_text", "text": said, "annotations": []}]}
        events = [{"type": "response.created", "response": {"id": "r1", "status": "in_progress", "output": []}},
                  {"type": "response.output_item.added", "output_index": 0,
                   "item": {"type": "message", "id": "m1", "role": "assistant", "status": "in_progress", "content": []}},
                  {"type": "response.output_text.delta", "output_index": 0, "content_index": 0, "item_id": "m1", "delta": said},
                  {"type": "response.output_item.done", "output_index": 0, "item": done},
                  {"type": "response.completed", "response": {"id": "r1", "status": "completed", "output": [done],
                                                              "usage": {"input_tokens": 0, "output_tokens": 0, "total_tokens": 0}}}]
    else:
        chat_chunk(handler, {"role": "assistant", "content": said}, "stop")
        return
    for e in events:
        handler.wfile.write(f"event: {e['type']}\ndata: {json.dumps(e, ensure_ascii=False)}\n\n".encode())


def chat_chunk(handler, delta, finish):
    """A Chat Completions stream of one piece."""
    chunk = {"id": "c1", "object": "chat.completion.chunk", "model": "stand-in",
             "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}
    handler.wfile.write(f"data: {json.dumps(chunk, ensure_ascii=False)}\n\ndata: [DONE]\n\n".encode())


class Model:
    """An OpenAI-compatible model that answers every request in words (`others`), writes a summary
    when asked to fold the conversation (`folds`), and says a message is too long until it has.
    A fold waits while `hold` is not set. Told 「读张三的页」, it reads that page of the wiki first."""

    def __init__(self):
        self.others = []
        self.folds = []
        self.responses = []
        self.anthropic = []
        self.hold = threading.Event()
        self.hold.set()
        model = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                # The list of models: levels named for `listed-1` only, as a gateway lists them.
                listed = {"id": "listed-1", "reasoning": True,
                          "supported_reasoning_levels": [{"effort": e} for e in ("none", "low", "high", "xhigh", "ultra")]}
                out = json.dumps({"data": [{"id": "stand-in"}, listed]}).encode()
                self.send_response(200 if self.path.split("?")[0].endswith("/models") else 404)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(out)))
                self.end_headers()
                self.wfile.write(out)

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                path = self.path.split("?")[0]
                if path.endswith("/v1/messages"):
                    # Anthropic Messages, from a model that thinks first: its thinking comes back
                    # as a thinking block, then the answer.
                    model.anthropic.append(body)
                    stream(self, path, "想好了", thought="The user asks; let me think.")
                    return
                if path.endswith("/responses"):
                    # OpenAI Responses: the person's message, answered in words.
                    model.responses.append(body)
                    stream(self, path, "看到了")
                    return
                said = json.dumps(body["messages"], ensure_ascii=False)
                if "<conversation>" in said:
                    # The sidecar folding the conversation: the summary, in words.
                    model.folds.append(body)
                    model.hold.wait(60)
                    try:
                        stream(self, path, "用户发过一张图片")
                    except OSError:
                        pass  # given up meanwhile
                    return
                model.others.append(body)
                if "上下文太长了" in said and "<summary>" not in said:
                    # Too long for the model, as OpenAI says it.
                    self.send_response(400)
                    self.send_header("Content-Type", "application/json")
                    self.end_headers()
                    self.wfile.write(b'{"error": {"message": "This model\'s maximum context length is 128000 tokens. However, your messages resulted in 130000 tokens."}}')
                    return
                if body["messages"][-1]["role"] == "user" and "读张三的页" in _text(body["messages"][-1]):
                    self.send_response(200)
                    self.send_header("Content-Type", "text/event-stream")
                    self.end_headers()
                    call = {"name": "read_page", "arguments": json.dumps({"page": "张三"}, ensure_ascii=False)}
                    chat_chunk(self, {"role": "assistant", "tool_calls": [{"index": 0, "id": "call_1", "type": "function", "function": call}]}, "tool_calls")
                    return
                stream(self, path, "看到了")

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}/v1"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()


@scenario("real-steward", own=True, real=True, budget=None)
def real_steward(ctx, c):
    """管家的真实 sidecar：从 npm 安装锁定版本的 pi SDK，回答用户的第一句话：一次回答只发一次请求，带的是对话固定的那组工具（没打开项目、账号工具和文件夹时不带它们），密钥只在请求头里；发图片时图片作为这句话的一部分发给模型，换成 OpenAI Responses 也一样；模型说太长了时 sidecar 先请它写摘要，Janus 存下并显示；应用的对话（图片、摘要、每句回答）和设置里可选的思考级别与服务端一致"""
    model = Model()
    # A server of its own that installs from npm, as the person's would.
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    with real.private("real-steward") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": model.url, "model": "stand-in", "key": "sk-e2e-not-a-key"})
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            # The first message installs the sidecar from npm, then is answered through it.
            ctx.api("POST", "/api/steward/messages", {"text": "你好"}, timeout=600)
            asked = list(model.others)
            tools = [sorted(t["function"]["name"] for t in b.get("tools", [])) for b in asked]
            c(len(asked) == 1, f"真实的 sidecar 装好后回答了第一句话，模型只收到 1 次请求（{len(asked)} 次）")
            c(tools == [FRONT], f"请求带着对话固定的那组工具（没有项目也有转交的工具，能开对话），没有账号工具、文件夹和收集的工具（{tools}）")
            c("sk-e2e-not-a-key" not in json.dumps(asked, ensure_ascii=False), "密钥只在请求头里，不在请求体里")
            effort = [b.get("reasoning_effort") for b in asked]
            c(ctx.api("GET", "/api/steward?lang=zh")["setup"]["thinking"] == "high" and effort == ["high"],
              f"思考级别默认是高，pi 不认识的模型照它问：请求带着 reasoning_effort（{effort}）")
            last = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]
            c(last["text"] == "看到了", f"回答写进了对话（{last['text']}）")

            # A picture sent to the steward reaches the model through the real pi SDK, as an
            # image part of the person's message.
            png = base64.b64encode(PNG).decode()
            ctx.api("POST", "/api/steward/messages", {"text": "这是什么", "images": [{"data": png, "name": "a.png"}]}, timeout=120)
            last = [m for m in model.others[-1]["messages"] if m["role"] == "user"][-1]
            parts = last["content"] if isinstance(last["content"], list) else []
            urls = [p.get("image_url", {}).get("url", "") for p in parts if p.get("type") == "image_url"]
            c(urls == [f"data:image/png;base64,{png}"], f"图片作为这句话的一部分发给了模型（{[u[:30] for u in urls]}）")

            # Too long for the model: the real sidecar folds the older conversation into a summary
            # the model writes, asks once more with it first, and Janus keeps and shows it.
            ctx.api("POST", "/api/steward/messages", {"text": "上下文太长了"}, timeout=120)
            again = json.dumps(model.others[-1]["messages"], ensure_ascii=False)
            c(len(model.folds) == 1 and "<summary>" in again and "用户发过一张图片" in again,
              f"模型说太长了之后，sidecar 请它写了一次摘要（{len(model.folds)} 次），带着摘要重新问了一次")
            view = ctx.api("GET", "/api/steward?lang=zh")
            row = next((m for m in view["messages"] if m["kind"] == "summary"), None)
            c(row is not None and row["text"] == "用户发过一张图片" and view["messages"][-1]["text"] == "看到了",
              f"Janus 存下了摘要，对话里有摘要那一行，这句也回答了（{row and row['text']}）")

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

            # Anthropic Messages, as a local open model is often reached: asked to think at the
            # level set, its thinking comes back apart and stays out of the answer; at off, it is
            # told not to think.
            root = model.url.removesuffix("/v1")
            ctx.api("PUT", "/api/steward/settings", {"api": "anthropic", "baseUrl": root})
            ctx.api("POST", "/api/steward/messages", {"text": "想一想再说"}, timeout=120)
            asked = model.anthropic[-1] if model.anthropic else {}
            thinks = asked.get("thinking") or {}
            c((thinks.get("type"), thinks.get("budget_tokens")) == ("enabled", 16384) and asked.get("max_tokens") == 8192 + 16384,
              f"Anthropic 接口按「高」请模型先思考，给思考留出 token（{asked.get('thinking')}，max_tokens {asked.get('max_tokens')}）")
            last = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]
            c(last["text"] == "想好了", f"模型的思考没有进回答，回答只有正文（{last['text']}）")
            ctx.api("PUT", "/api/steward/settings", {"thinking": "off"})
            ctx.api("POST", "/api/steward/messages", {"text": "直接说"}, timeout=120)
            asked = model.anthropic[-1] if model.anthropic else {}
            c(len(model.anthropic) == 2 and asked.get("thinking") == {"type": "disabled"},
              f"思考级别改成关后，下一句的请求告诉模型不要思考（{asked.get('thinking')}）")
            code, err = ctx.api_error("PUT", "/api/steward/settings", {"thinking": "ultra"})
            c(code == 400 and ctx.api("GET", "/api/steward?lang=zh")["setup"]["thinking"] == "off",
              f"不认识的级别被拒绝（{code}），设置不变")

            # The levels to pick are the model's own: as the model server's list of models names
            # them, else models.dev, else pi's catalog. The stand-in is named nowhere; gpt-4o is
            # one that cannot think; listed-1 the server lists the levels of.
            def setup_once(done):
                seen = lambda s: s if done(s) else None
                return wait(lambda: seen(ctx.api("GET", "/api/steward?lang=zh")["setup"]), "设置页读到模型的思考级别", timeout=60)
            labels = lambda s: [t["label"] for t in s["thinkings"]]
            setup = setup_once(lambda s: s["thinkings"])
            c(labels(setup) == ["关", "低", "中", "高"] and "多数模型服务支持的级别" in setup["thinkingNote"],
              f"模型列表、models.dev 和 pi 的目录都没写这个模型，可选多数模型服务支持的级别（{labels(setup)}）")
            code, err = ctx.api_error("PUT", "/api/steward/settings", {"thinking": "max"})
            c(code == 400, f"模型不支持的级别存不进去（{code}：{err}）")
            ctx.api("PUT", "/api/steward/settings", {"model": "gpt-4o"})
            setup = setup_once(lambda s: "不会思考" in s["thinkingNote"])
            c(setup["thinkings"] == [] and setup["thinking"] == "off",
              f"gpt-4o 不会思考：没有级别可选（{setup['thinkingNote']}）")
            ctx.api("PUT", "/api/steward/settings", {"model": "listed-1"})
            setup = setup_once(lambda s: "模型列表" in s["thinkingNote"])
            c(labels(setup) == ["关", "低", "高", "很高"], f"模型服务的模型列表写了级别，可选的就是这些，不认识的级别不列（{labels(setup)}）")
            st = same_view(ctx, "应用设置里可选的思考级别和服务端一致", lambda a: (a["setup"]["model"], a["setup"]["thinkings"], a["setup"]["thinkingNote"]),
                           "open settings:steward", want=lambda x: x[0] == "listed-1")
            c(labels(st["steward"]["setup"]) == ["关", "低", "高", "很高"], "应用：「设置 › 管家」列的是模型服务写的那几级")
            shot(ctx, c, "real-steward-settings", "应用：「设置 › 管家」画出来了（real-steward-settings.png）", "open settings:steward")
            if ctx.app:
                ctx.app.do("close-sheet")
            ctx.api("PUT", "/api/steward/settings", {"thinking": "xhigh"})
            ctx.api("POST", "/api/steward/messages", {"text": "再想深一点"}, timeout=120)
            asked = model.anthropic[-1] if model.anthropic else {}
            c(len(model.anthropic) == 3 and (asked.get("thinking") or {}).get("type") == "enabled" and asked.get("max_tokens") == 8192 + 32768,
              f"按模型列表里的「很高」请模型思考（{asked.get('thinking')}，max_tokens {asked.get('max_tokens')}）")
            # The whole conversation as the app has it: what was asked with its pictures, each answer
            # without the model's thinking, and the summary's line.
            st = same_view(ctx, "应用的对话和服务端一致", lambda a: a["messages"], want=lambda ms: ms[-2]["text"] == "再想深一点")
            said = st["steward"]["messages"]
            c([len(m["images"]) for m in said if m["text"] in ("这是什么", "这又是什么")] == [1, 1]
              and [m["text"] for m in said if m["kind"] == "summary"] == ["用户发过一张图片"] and "let me think" not in json.dumps(said),
              "应用：两句话都带着图片，摘要占一行，模型的思考不在对话里")
            shot(ctx, c, "real-steward-chat", "应用：管家的对话画出来了（real-steward-chat.png）", "open steward", "steward-tab")
        finally:
            model.httpd.shutdown()


@scenario("real-steward-lines", own=True, real=True, budget=None)
def real_steward_lines(ctx, c):
    """消息里有行分隔符（U+2028、U+2029，从微信粘贴来的文字常有）时，真实的 sidecar 照常回答：用户的话、系统提示里的 Wiki 摘要、工具读回的页、对话里的旧消息都原样到模型；接着再说一句普通的、重启服务后再说一句，也都有回答；应用的对话和服务端一致"""
    model = Model()
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    with real.private("real-steward-lines") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": model.url, "model": "stand-in", "key": "sk-e2e-not-a-key"})
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            about = "产品\u2028负责\u2029人"
            ctx.api("PUT", "/api/steward/wiki/page", {"name": "张三", "kind": "person"})
            page = ctx.api("GET", f"/api/steward/wiki/page?name={quote('人/张三')}&lang=zh")
            ctx.api("PUT", "/api/steward/wiki/page", {"name": "人/张三", "base": page["text"], "text": f"# 张三\n\n{about}\n"})

            pasted = "读张三的页\u2028第二段\u2029第三段 🙂"

            def answered(text, timeout):
                """`text` said to the steward: what the model was sent last, once it answered."""
                ctx.api("POST", "/api/steward/messages", {"text": text}, timeout=timeout)
                last = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]
                c(last["text"] == "看到了", f"{text!r} 有回答（{last['text']}）")
                return model.others[-1]["messages"]

            def has(messages, role, words):
                return any(words in _text(m) for m in messages if m["role"] == role)

            # The first also installs the sidecar from npm.
            sent = answered(pasted, 600)
            c(has(sent, "user", pasted), "带行分隔符的话原样到了模型")
            c(has(sent, "user", about), "Janus 附上的带行分隔符的 Wiki 摘要原样到了模型")
            c(has(sent, "tool", about), "工具读回的带行分隔符的页原样到了模型")
            sent = answered("再说一句普通的", 60)
            c(has(sent, "user", pasted), "下一句的上下文里有那条旧消息，文字没变")
            ctx.server.stop()
            ctx.server.start()
            sent = answered("重启之后再说一句", 60)
            c(has(sent, "user", pasted), "重启服务后，新的管家进程从对话里读到那条旧消息，文字没变")
            st = same_view(ctx, "重启后应用的对话和服务端一致", lambda a: a["messages"], want=lambda ms: ms[-2]["text"] == "重启之后再说一句")
            c([m["text"] for m in st["steward"]["messages"]] == [pasted, "看到了", "再说一句普通的", "看到了", "重启之后再说一句", "看到了"],
              "应用：三句话都有回答，第一句的文字没变")
            shot(ctx, c, "real-steward-lines", "应用：管家的对话画出来了（real-steward-lines.png）", "open steward", "steward-tab")
        finally:
            model.httpd.shutdown()


@scenario("real-steward-fold", own=True, real=True, budget=None)
def real_steward_fold(ctx, c):
    """管家在用户没说话时提前折叠长对话（真实 sidecar、替身模型）：答完安静一会儿，超过窗口六成就请模型写摘要，下一句用上，应用的对话里多一行摘要；写到一半用户发来消息，马上按完整的原对话回答，不等摘要；写到一半清空对话，旧摘要不会回来"""
    model = Model()
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    # Six tenths of the window of a model pi's catalog knows (128K), a character about a token.
    part = lambda n: f"第 {n} 段" + "长" * 21_000
    with real.private("real-steward-fold", JANUS_STEWARD_FOLD_AFTER_MS="300") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": model.url, "model": "gpt-4o", "thinking": "off", "key": "sk-e2e-not-a-key"})
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            say = lambda text, timeout=60: ctx.api("POST", "/api/steward/messages", {"text": text}, timeout=timeout)
            sent = lambda: json.dumps(model.others[-1]["messages"], ensure_ascii=False)
            summaries = lambda: [m["text"] for m in ctx.api("GET", "/api/steward?lang=zh")["messages"] if m["kind"] == "summary"]
            say("你好", 600)

            def fold_begun():
                """Four long messages, then quiet: the model is asked for a summary."""
                before = len(model.folds)
                model.hold.clear()
                for n in range(4):
                    say(part(n))
                wait(lambda: len(model.folds) > before, "安静之后请模型写摘要", timeout=30)

            fold_begun()
            c(len(model.folds) == 1 and "<summary>" not in sent(), "说长之后安静下来，才请模型写摘要；之前的几句都没等过它")
            # Would hang until its timeout if it waited for the summary: the model holds it.
            say("写到一半来的话", 30)
            c(all(f"第 {n} 段" in sent() for n in range(4)) and "<summary>" not in sent() and not summaries(),
              "摘要写到一半时发的消息照样回答了，用的是完整的原对话，没有留下摘要")
            wait(lambda: len(model.folds) == 2, "这句答完后再写一次", timeout=30)
            model.hold.set()
            # The summary shows once a message uses it: said until it does, each answered meanwhile.
            wait(lambda: say("接着说") and summaries(), "写好的摘要在下一句用上", timeout=30, every=1)
            c(summaries() == ["用户发过一张图片"] and "<summary>" in sent() and "第 0 段" not in sent() and "第 3 段" in sent(),
              "下一句带着摘要问模型，最近的原话还在，较早的不再带")
            same_view(ctx, "应用的对话和服务端一致，有摘要那一行", lambda a: a["messages"], want=lambda ms: any(m["kind"] == "summary" for m in ms))
            shot(ctx, c, "real-steward-fold", "应用：管家的对话画出来了（real-steward-fold.png）", "open steward", "steward-tab")

            ctx.api("DELETE", "/api/steward/messages")
            fold_begun()
            ctx.api("DELETE", "/api/steward/messages")
            model.hold.set()
            say("清空之后的话")
            c("<summary>" not in sent() and "第 0 段" not in sent() and not summaries(), "摘要写到一半时清空对话，之后的回答里没有清空前的话，也没有旧摘要")
            same_view(ctx, "应用里只有清空之后的对话", lambda a: a["messages"], want=lambda ms: [m["text"] for m in ms] == ["清空之后的话", "看到了"])
        finally:
            model.hold.set()
            model.httpd.shutdown()
