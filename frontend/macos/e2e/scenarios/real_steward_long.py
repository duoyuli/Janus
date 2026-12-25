"""What the steward still knows of a very long conversation, with a real model (`--real`): a made-up
one (`backend/testdata/steward_long_talk.json`: dates and budgets changed on the way, offers refused, things
only talked of, questions left open, and a line buried here and there in 56 long reports) is said to
the real sidecar, folded two times or more, then asked about.

A proxy on 127.0.0.1 stands between the sidecar and the model the person set for their steward in the
Janus home `--real-from` (~/.janus): it goes by the name of a model with a small window, so the conversation is
long soon; what the steward says while the conversation is told comes from the case, so tokens go only
to the summaries and the questions. The answers differ from run to run; the case is the one a change
of the summary's prompt or of `search_conversation` is checked against."""

import copy
import http.client
import json
import os
import random
import re
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

from lib import ROOT, wait
from scenarios import scenario
from scenarios.real_steward import stream
from scenarios.real_steward_wiki import person_model

CASE = os.path.join(ROOT, "backend", "testdata", "steward_long_talk.json")
# How many of the questions may go wrong: the model's answers differ from run to run.
WRONG_MAX = 2
OFFICIAL = {"anthropic": "https://api.anthropic.com", "openai": "https://api.openai.com/v1", "openai_responses": "https://api.openai.com/v1"}


def report(case, rng, n):
    """The `n`th long report the person hands over, with the line buried in it, if one is."""
    lines, size = [f"帮我看一下这份第 {n} 期的内部周报，用一句话说重点就行："], 0
    while size < 4200:
        a, b = rng.sample(case["people"], 2)
        org, thing = rng.choice(case["orgs"]), rng.choice(case["things"])
        day, many, few = f"{rng.randint(1, 12)} 月 {rng.randint(1, 28)} 日", rng.randint(12, 980), rng.randint(3, 99)
        line = rng.choice([
            f"{day}，{a} 跟 {org} 的 {b} 对了{thing}的进度，完成了 {few}%，剩下 {many} 件要在下周处理，原因是对方的接口人换了两次，交接的材料不全。",
            f"{a} 反馈{thing}里有 {many} 条记录对不上，{b} 复核后认为其中 {few} 条是重复登记，已经让 {org} 重新导出一份，预计 {day}前给到。",
            f"{org} 报的{thing}单价是 {many} 元，比上一季高了 {few}%，{a} 觉得可以再谈，{b} 建议先小批量试一轮，等结果出来再决定要不要换供应方。",
            f"{thing}的复盘会由 {a} 主持，到场 {few} 人，提了 {many} 条意见，多数和排期有关；{b} 会把它们归类后发给 {org}，大家再各自认领。"])
        lines.append(f"{len(lines)}. {line}")
        size += len(line)
    if str(n) in case["buried"]:
        lines[len(lines) // 2] = f"{len(lines) // 2}. {case['buried'][str(n)]}"
    return "\n".join(lines)


def told(case):
    """The conversation, each turn what the person says and what the steward answers; an empty one
    in the case stands for two reports."""
    rng, n = random.Random(1), 0
    for turn in case["talk"]:
        if turn:
            yield turn
            continue
        for _ in range(2):
            n += 1
            yield report(case, rng, n), f"第 {n} 期的重点是进度正常，有几项等合作方补材料。"


class Proxy:
    """The person's model by another name: `answer` set, that is what it says; else the request goes on
    to the model. `folds` counts the summaries asked for, `folding` those under way."""

    NAME = "gpt-4o"  # a window of 128K in pi's catalog

    def __init__(self, model):
        self.answer, self.folds, self.folding, self.failed = None, 0, 0, []
        to = urlsplit(model["baseUrl"] or OFFICIAL[model["api"]])
        proxy = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                # It thinks at the person's level, whatever the catalog says of the name.
                listed = {"id": proxy.NAME, "reasoning": True, "supported_reasoning_levels": [{"effort": e} for e in ("none", model["thinking"])]}
                out = json.dumps({"data": [listed]}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(out)))
                self.end_headers()
                self.wfile.write(out)

            def do_POST(self):
                raw = self.rfile.read(int(self.headers["Content-Length"]))
                fold = "<conversation>" in raw.decode()
                if not fold and proxy.answer is not None:
                    stream(self, self.path.split("?")[0], proxy.answer)
                    return
                proxy.folds += fold
                proxy.folding += fold
                try:
                    self.pass_on(raw)
                except OSError:
                    pass  # given up by the sidecar, which says so itself when it matters
                finally:
                    proxy.folding -= fold

            def pass_on(self, raw):
                body = dict(json.loads(raw), model=model["model"])
                kind = http.client.HTTPSConnection if to.scheme == "https" else http.client.HTTPConnection
                con = kind(to.netloc, timeout=600)
                try:
                    keep = {k: v for k, v in self.headers.items() if k.lower() in ("x-api-key", "authorization", "anthropic-version", "anthropic-beta")}
                    con.request("POST", to.path.rstrip("/") + self.path, json.dumps(body).encode(), {**keep, "Content-Type": "application/json"})
                    r = con.getresponse()
                    if r.status != 200:
                        proxy.failed.append(r.status)
                    self.send_response(r.status)
                    self.send_header("Content-Type", r.getheader("Content-Type") or "application/json")
                    self.end_headers()
                    while line := r.readline():
                        self.wfile.write(line)
                finally:
                    con.close()

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()


@scenario("real-steward-long", own=True, real=True, budget=None, takes=("steward",), app=False)
def real_steward_long(ctx, c):
    """管家用真实模型记住一段很长的对话（backend/testdata/steward_long_talk.json）：约定、改口、否决、随口讨论、等用户回答的问题和埋在长周报里的细节，折叠几次之后逐条提问，最多答错两题；对话里没有一次折叠让用户等"""
    with open(CASE) as f:
        case = json.load(f)
    model = person_model(ctx.real_from)
    proxy = Proxy(model)
    real = copy.copy(ctx)
    real.server_env = {k: v for k, v in ctx.server_env.items() if k != "npm_config_registry"}
    with real.private("real-steward-long", JANUS_STEWARD_FOLD_AFTER_MS="200") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", dict(model, baseUrl=proxy.url, model=proxy.NAME))
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            say = lambda text: ctx.api("POST", "/api/steward/messages", {"text": text}, timeout=900)
            proxy.answer = "好的。"
            say("在吗")  # installs the sidecar from npm
            wait(lambda: "模型列表" in ctx.api("GET", "/api/steward?lang=zh")["setup"]["thinkingNote"], "读到模型的思考级别", timeout=60)

            slowest = 0
            for person, steward in told(case):
                proxy.answer, begun = steward, time.time()
                say(person)
                slowest = max(slowest, time.time() - begun)
                # The person reads the answer; a fold that begins meanwhile is let end.
                time.sleep(0.6)
                if proxy.folding:
                    wait(lambda: not proxy.folding, "趁空闲写完摘要", timeout=300)
            c.must(not proxy.failed, f"模型没有报错（{proxy.failed}）")
            c(proxy.folds >= 2 and slowest < 3, f"对话折叠了 {proxy.folds} 次，都在用户没说话时；最慢的一句等了 {slowest:.1f} 秒")

            proxy.answer, wrong = None, []
            for q in case["questions"]:
                say(q["ask"])
                text = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]["text"]
                if not all(re.search(p, text) for p in q["all"]) or any(re.search(p, text) for p in q["none"]):
                    wrong.append(f"[{q['kind']}] {q['ask']} → {text[:200]}")
            asked = len(case["questions"])
            c(len(wrong) <= WRONG_MAX, f"{asked} 题答对 {asked - len(wrong)} 题" + "".join(f"\n    错：{w}" for w in wrong))
        finally:
            proxy.httpd.shutdown()
            # The key copied from the person's home goes, --keep or not.
            key = os.path.join(ctx.home, "data", "secrets", "steward", "key.json")
            if os.path.exists(key):
                os.remove(key)
