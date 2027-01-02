"""What the steward still knows of a very long conversation, with a real model (`--real`): a made-up
one (`backend/testdata/steward_long_talk.json`: dates and budgets changed on the way, offers refused, things
only talked of, questions left open, and a line buried here and there in 56 long reports) is said to
the real sidecar, folded two times or more, then asked about.

A proxy on 127.0.0.1 stands between the sidecar and the model of these tests
(credentials.py): it goes by the name of a model with a small window, so the conversation is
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

from credentials import steward_model
from lib import ROOT, ask_steward, wait
from scenarios import scenario
from scenarios.real_steward import stream

CASE = os.path.join(ROOT, "backend", "testdata", "steward_long_talk.json")
# How many of the questions may go wrong: the model's answers differ from run to run.
WRONG_MAX = 2


def report(case, rng, n):
    """The `n`th long report the person hands over, with the line buried in it, if one is."""
    lines, size = [f"帮我看一下这份第 {n} 期的内部周报，用一句话说重点就行："], 0
    while size < 4200:
        a, b = rng.sample(case["people"], 2)
        org, thing = rng.choice(case["orgs"]), rng.choice(case["things"])
        day, many, few = f"{rng.randint(1, 12)} 月 {rng.randint(1, 28)} 日", rng.randint(12, 980), rng.randint(3, 99)
        line = rng.choice([
            f"{day}，{a} 跟 {org} 的 {b} 对了{thing}的进度，完成了 {few}%，剩下 {many} 件要在下周处理，原因是对方的联系人换了两次，交接的材料不全。",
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


def gist(lines):
    """What the model answered a request with, from its stream (Anthropic Messages): each block's kind,
    how long its words are or which tool it calls, then why it stopped."""
    blocks, stop = {}, None
    for line in lines:
        if not line.startswith(b"data:") or line[5:].strip() == b"[DONE]":
            continue
        e = json.loads(line[5:])
        if e.get("type") == "content_block_start":
            b = e["content_block"]
            blocks[e["index"]] = [b["type"], b.get("name", ""), len(b.get("text") or b.get("thinking") or "")]
        elif e.get("type") == "content_block_delta":
            blocks[e["index"]][2] += len(e["delta"].get("text") or e["delta"].get("thinking") or "")
        elif e.get("type") == "message_delta":
            stop = e["delta"].get("stop_reason") or stop
        elif e.get("type") == "error":
            stop = f"error {e.get('error')}"
    return " + ".join(f"{kind} {name or f'{size} 字'}" for kind, name, size in blocks.values()) + f"（{stop}）"


class Proxy:
    """The model by another name: `answer` set, that is what it says; else the request goes on
    to the model. `folds` counts the summaries asked for, `folding` those under way, and `asked` is
    when each request came: what it was for, when it was answered, and what with (`gist`). `failed`: what the
    model's server failed with, each time, as it came to the sidecar."""

    NAME = "gpt-4o"  # a window of 128K in pi's catalog

    def __init__(self, model):
        self.answer, self.folds, self.folding, self.failed, self.asked = None, 0, 0, [], []
        to = urlsplit(model["baseUrl"])
        proxy = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                # It thinks at the level of the settings, whatever the catalog says of the name.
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
                entry = ["摘要" if fold else "回答", time.time(), None, ""]
                proxy.asked.append(entry)
                if not fold and proxy.answer is not None:
                    stream(self, self.path.split("?")[0], proxy.answer)
                    entry[2] = time.time()
                    return
                proxy.folds += fold
                proxy.folding += fold
                try:
                    entry[3] = gist(self.pass_on(raw))
                except BrokenPipeError:
                    pass  # given up by the sidecar, which says so itself when it matters
                except (OSError, http.client.HTTPException, ValueError) as e:
                    # The model's server broke off: so does this, and the sidecar asks again.
                    proxy.failed.append(type(e).__name__)
                    self.close_connection = True
                finally:
                    entry[2] = time.time()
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
                    lines = []
                    while line := r.readline():
                        lines.append(line)
                        self.wfile.write(line)
                    return lines
                finally:
                    con.close()

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()


@scenario("real-steward-long", own=True, real=True, budget=None, takes=("steward",))
def real_steward_long(ctx, c):
    """管家用真实模型记住一段很长的对话（backend/testdata/steward_long_talk.json）：约定、改口、否决、随口讨论、等用户回答的问题和埋在长周报里的细节，折叠几次之后逐条提问，最多答错两题；对话里没有一次折叠让用户等"""
    with open(CASE) as f:
        case = json.load(f)
    model = steward_model()
    proxy = Proxy(model)
    real = copy.copy(ctx)
    real.server_env = ctx.npm_env()
    with real.private("real-steward-long", JANUS_STEWARD_FOLD_AFTER_MS="200") as ctx:
        try:
            ctx.api("PUT", "/api/steward/settings", dict(model, baseUrl=proxy.url, model=proxy.NAME))
            ctx.api("POST", "/api/steward/consent", {"agree": True})
            say = lambda text: ask_steward(ctx.api, text, timeout=900)
            proxy.answer = "好的。"
            say("在吗")  # installs the sidecar from npm
            wait(lambda: "模型列表" in ctx.api("GET", "/api/steward?lang=zh")["setup"]["thinkingNote"], "读到模型的思考级别", timeout=60)

            slowest = (0, 0, "")
            for turn, (person, steward) in enumerate(told(case), 1):
                proxy.answer, begun = steward, time.time()
                say(person)
                took = time.time() - begun
                during = [f"{what} {at - begun:+.1f}–{'' if end is None else f'{end - begun:+.1f}'} 秒" for what, at, end, _ in proxy.asked if end is None or end >= begun]
                slowest = max(slowest, (took, turn, "、".join(during)))
                # The person reads the answer; a fold that begins meanwhile is let end.
                time.sleep(0.6)
                if proxy.folding:
                    wait(lambda: not proxy.folding, "趁空闲写完摘要", timeout=300)
            # What passes by itself the steward waits out: every line above was answered all the same.
            stays = [f for f in proxy.failed if isinstance(f, int) and f < 500 and f not in (408, 429)]
            c.must(not stays, f"模型没有报要人处理的错（{stays}）；临时出错 {len(proxy.failed)} 次，都自己接着做完了（{proxy.failed}）")
            c(proxy.folds >= 2 and slowest[0] < 3, f"对话折叠了 {proxy.folds} 次，都在用户没说话时；最慢的是第 {slowest[1]} 句，等了 {slowest[0]:.1f} 秒（这期间的请求：{slowest[2]}）")

            proxy.answer, wrong = None, []
            for q in case["questions"]:
                before = len(proxy.asked)
                say(q["ask"])
                text = ctx.api("GET", "/api/steward?lang=zh")["messages"][-1]["text"]
                if not all(re.search(p, text) for p in q["all"]) or any(re.search(p, text) for p in q["none"]):
                    came = " → ".join(g for *_, g in proxy.asked[before:])
                    wrong.append(f"[{q['kind']}] {q['ask']} → {text[:200]}（模型的返回：{came}）")
            asked = len(case["questions"])
            c(len(wrong) <= WRONG_MAX, f"{asked} 题答对 {asked - len(wrong)} 题；模型前后临时出错 {len(proxy.failed)} 次（{proxy.failed}），每一句都有回答" + "".join(f"\n    错：{w}" for w in wrong))
        finally:
            proxy.httpd.shutdown()
            # The key goes, --keep or not.
            key = os.path.join(ctx.home, "data", "secrets", "steward", "key.json")
            if os.path.exists(key):
                os.remove(key)
