#!/usr/bin/env python3
"""A stand-in for the steward's sidecar (backend/crates/janus-assets/sidecar/sidecar.mjs) in tests: it speaks the
same lines on stdin and stdout, and does what the prompt says instead of asking a model.

- Each prompt line `call <tool> <json args>` calls that tool and waits for Janus's answer.
- A prompt line `fail <words>` ends with an error; `fail {…}` with one that says the fields given.
- A prompt line `waiting {…}` says it waits for the model's provider (its fields), and `working` that it
  goes on, as the sidecar does.
- A prompt line `compact <words>` says the context was folded into the summary <words>,
  reaching the newest message of the history (none without history), as the sidecar does
  (`compacted`).
- A prompt line `wait <path>` waits until that file exists: a test holds a wake half way.
- A look over what came in (its prompt says 「归纳新收进的内容」) searches for 「值得记下」: an item
  that holds it goes into the wiki's topic page 「看过的新内容」, quoting it, and 「猫」 is let be
  with a reason; nothing found, nothing written. With a folder due (「到期收拾的文件夹「」) it lists
  it, then proposes moving each `.dmg` to the Trash (group 「装过的安装包」) and each `.png` into
  「截图」 (made first when it is not there); a change Janus refuses is left out and the rest
  proposed again; with nothing left, it proposes nothing.
  An item called 「归纳不了」 fails the look instead.
- A routine of the person's (its prompt says 「写一份用户让你定期写的」) with no `call` lines searches
  for the items there are and drafts from the first, or says there is nothing to draft.
- The nightly revisit (its prompt says 「回看 Wiki」) lists the pages: when 「看过的新内容」 is one,
  it rewrites that page's summary; otherwise it changes nothing.
- A merge of the wiki's conflicts (its prompt says 「合并 Wiki 的冲突」) picks for every place
  shown: remote when the repository's side holds 「以仓库为准」, local when this Mac's holds
  「以本机为准」, else both; a place holding 「合并不了」 fails the wake instead.
- A collection of the connected accounts (its system prompt says 「收集他连接的账号」) reads each
  account listed there by its tools, as a model would by what the person wants:
  GitHub's notifications, keeping mentions and asked reviews and leaving the rest (watched
  releases, CI that passed, a bot's version bumps); Notion's recent pages, each fetched, leaving
  empty ones; Gmail's primary and sent conversations, leaving promotions and GitHub's own mail,
  each kept one read; a server of the person's own searched for 「发布」. Anything whose title
  the account's wants name is kept whatever it is; wants holding 「编一条」 first try to keep
  something no tool returned, which Janus refuses; wants holding 「服务商出错」 find the model's provider
  failing with a 502, which is waited out for as long as `patience` says, then told.
- The wake ends with `done`, its text the answers it got, one a line (or `收到` with none).
- With a lines file as its argument (a JSON list of `{"when", "calls", "say"}`), a prompt holding
  some `when` calls that entry's tools (`[name, args]` each) and answers with its `say` instead:
  plausible words for the README's pictures (frontend/macos/e2e/screenshots.py).

The conversation (`"conversation": true` in start) stays: each `prompt` line is a run over its
messages, one after another, with the lines above (`call`, `fail`, `compact`, `wait`, the lines
file); a message put in meanwhile (`steer`) is taken in while the run goes, even while it waits (its
id appended to `steered` in the working directory), and answered with the run's one reply, to
the newest message taken in; `answer <words>` answers the message it stands in at once, before those
put in meanwhile are taken in. `compact` folds what came
before the message into the summary <words>, as the sidecar would; `idle <words>` does so once the
run has ended, nobody asking (a file `folded` in the working directory says it is written). Janus's ask for the daily brief
(「写今天的简报」) searches the newest items and briefs the first; when an item holds a promise
(「答应」), it notes a follow-up. The run ends with `done`.

Asked which thinking levels pi's catalog gives a model (`levels` in place of `start`), it
answers as `thinkingOf` would for a few names and exits.

The start line is written to `start.json` in the working directory, for tests to read; in the
conversation, for each message: the start line with the run's system prompt, tools, `patience` (or that of the message, put in), what Janus says of now (`now`), the message
(`prompt`, `images`), the context before it (`history`), the summary and its process id.
"""
import json
import os
import re
import select
import sys
import time


def send(obj):
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def call(n, name, args):
    send({"type": "tool", "id": f"c{n}", "name": name, "args": args})
    while True:
        msg = json.loads(sys.stdin.readline())
        if msg.get("type") == "result" and msg.get("id") == f"c{n}":
            return msg


def failure(words):
    """The `error` line that `fail <words>` ends with."""
    return {"type": "error", **(json.loads(words) if words.startswith("{") else {"message": words})}


def provider(line):
    """The lines of a wait for the model's provider."""
    if line.startswith("waiting {"):
        send({"type": "waiting", **json.loads(line[8:])})
    if line == "working":
        send({"type": "working"})


def calls_in(prompt):
    return any(line.strip().startswith("call ") for line in prompt.splitlines())


class Lines:
    """Janus's lines, read from the raw input: whether one has come can be asked without waiting."""

    def __init__(self):
        self.buf = b""

    def get(self, timeout=None):
        while b"\n" not in self.buf:
            if timeout is not None and not select.select([0], [], [], timeout)[0]:
                return None
            chunk = os.read(0, 65536)
            if not chunk:
                sys.exit(0)
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)


def converse(start, lines_file):
    reader = Lines()
    context = []
    summary = start.get("summary")
    steered = []
    run = {"open": False}

    def take(msg):
        """A line from Janus: a message put in is taken while a run goes; others are returned."""
        if msg is not None and msg.get("type") == "steer":
            ok = run["open"]
            if ok:
                steered.append({**msg["message"], "patience": msg.get("patience")})
                # For tests to wait on: taken in, it is answered in this run.
                with open("steered", "a") as f:
                    f.write(msg["message"]["id"] + "\n")
            send({"type": "steered", "id": msg["message"]["id"], "ok": ok})
            return None
        return msg

    def read():
        while True:
            msg = take(reader.get())
            if msg is not None:
                return msg

    counter = {"n": 0}

    def ask(line):
        counter["n"] += 1
        cid = f"c{counter['n']}"
        send({**line, "id": cid})
        while True:
            msg = read()
            if msg.get("type") == "result" and msg.get("id") == cid:
                return msg

    while True:
        p = read()
        if p.get("type") != "prompt":
            continue
        run["open"] = True
        context.extend(p.get("before") or [])
        queue = list(p.get("messages") or [])
        answers = []
        heard = None
        failed = None
        idle = None
        while queue and failed is None:
            for m in queue:
                prompt = m["text"]
                with open("start.json", "w") as f:
                    json.dump({**start, "system": p.get("system"), "now": p.get("now"), "tools": p.get("tools"), "prompt": prompt,
                               "patience": m.get("patience") or p.get("patience"),
                               "images": m.get("images") or [], "history": list(context), "summary": summary,
                               "pid": os.getpid()}, f, ensure_ascii=False)
                said_lines, said_early = prompt.splitlines(), None
                entry = next((e for e in lines_file if e["when"] in prompt), None)
                if entry:
                    for name, args in entry.get("calls", []):
                        ask({"type": "tool", "name": name, "args": args})
                    answers.append(entry["say"])
                    said_lines = []
                elif "写今天的简报" in prompt and not calls_in(prompt):
                    r = ask({"type": "tool", "name": "search_items", "args": {}})
                    first = r["text"].splitlines()[0] if r["text"] else ""
                    # A promise among the items becomes a follow-up, as a real brief would note it.
                    if "答应" in r["text"]:
                        ask({"type": "tool", "name": "add_follow_up", "args": {"text": "回复答应过的事"}})
                    answers.append("今日简报：" + first)
                    said_lines = []
                for line in said_lines:
                    line = line.strip()
                    provider(line)
                    if line.startswith("wait "):
                        while not os.path.exists(line[5:]):
                            take(reader.get(0.02))
                    if line.startswith("compact "):
                        summary = line[8:]
                        send({"type": "compacted", "summary": summary, "through": context[-1]["id"] if context else None})
                        context.clear()
                    if line.startswith("idle "):
                        idle = {"type": "compacted", "summary": line[5:], "through": context[-1]["id"] if context else None}
                        folded = len(context)
                    if line.startswith("answer "):
                        # What was put in meanwhile stays to be taken in, and answered on its own.
                        r = ask({"type": "reply", "to": m["id"], "text": line[7:]})
                        said_early = {"id": r["text"], "role": "assistant", "text": line[7:]}
                    if line.startswith("fail "):
                        failed = line[5:]
                        break
                    if line.startswith("call "):
                        _, name, *rest = line.split(" ", 2)
                        r = ask({"type": "tool", "name": name, "args": json.loads(rest[0]) if rest else {}})
                        answers.append(("错误：" if r.get("error") else "") + r["text"])
                context.append({"id": m["id"], "role": "user", "text": prompt})
                if said_early:
                    context.append(said_early)
                heard = m["id"]
                if failed is not None:
                    break
            # What was put in meanwhile is answered in the same run.
            queue = steered[:]
            steered.clear()
        # What comes from here on is for the next run: nothing of this one would answer it.
        run["open"] = False
        if failed is None:
            text = "\n".join(answers) or "收到"
            r = ask({"type": "reply", "to": heard, "text": text})
            context.append({"id": r["text"], "role": "assistant", "text": text})
        if failed is not None:
            send(failure(failed))
        else:
            send({"type": "done"})
            if idle:
                summary = idle["summary"]
                del context[:folded]
                send(idle)
                open("folded", "w").close()


def tidy(prompt, n):
    """The folder part of a look: propose what a model would, leaving out what Janus refuses."""
    source = re.search(r"信息源 id (\S+?)，", prompt).group(1)
    n += 1
    r = call(n, "list_folder", {"source": source})
    names = [line.split(" · ")[0] for line in r["text"].splitlines()]
    changes = [{"op": "trash", "path": f, "group": "装过的安装包"} for f in names if f.endswith(".dmg")]
    shots = [f for f in names if f.endswith(".png")]
    if shots and "截图/" not in names:
        changes.append({"op": "mkdir", "path": "截图", "group": "截图"})
    changes += [{"op": "move", "from": f, "to": "截图/" + f, "group": "截图"} for f in shots]
    # As a model would: a change Janus refuses (named 「…」 in the error) is left out, and the
    # rest proposed again.
    while changes:
        n += 1
        r = call(n, "propose_tidy", {"source": source, "title": "收拾下载", "why": "安装包装过了，截图放一起", "changes": changes})
        named = re.search(r"「(.+?)」", r["text"]) if r.get("error") else None
        if not named:
            break
        changes = [ch for ch in changes if named.group(1) not in (ch.get("path"), ch.get("from"))]
    return n, r["text"] if changes else "没有要收拾的"


def collect(system):
    """A collection: each account in the system prompt read by its tools, kept and left."""
    counter = {"n": 0}

    def use(tag, tool, args=None):
        counter["n"] += 1
        r = call(counter["n"], "use_source_tool", {"source": tag, "tool": tool, "arguments": args or {}})
        if r.get("error"):
            return None
        try:
            return json.loads(r["text"])
        except ValueError:
            return r["text"]

    def keep(tag, **item):
        counter["n"] += 1
        return call(counter["n"], "keep_item", {"source": tag, **item})

    def skip(tag, title, reason, key=None):
        counter["n"] += 1
        call(counter["n"], "skip_item", {"source": tag, "title": title, "reason": reason, **({"key": key} if key else {})})

    said = []
    for block in re.split(r"\n## ", system)[1:]:
        head = re.match(r"(.+?)（source: (\S+?)）", block)
        name, tag = head.group(1), head.group(2)
        wants = re.search(r"想收什么：(.*)", block).group(1)
        tools = re.findall(r"^- (\S+?)：", block, re.M)
        kept = skipped = 0
        if "编一条" in wants:
            r = keep(tag, key="made-up-0001", title="编的", summary="没读到的")
            said.append(("错误：" if r.get("error") else "") + r["text"])

        def judge(title, why_not, **item):
            nonlocal kept, skipped
            if why_not and title not in wants:
                skip(tag, title, why_not, item.get("key"))
                skipped += 1
            else:
                keep(tag, title=title, **item)
                kept += 1

        if "list_notifications" in tools:
            for x in use(tag, "list_notifications") or []:
                title, url = x["subject"]["title"], x["subject"].get("url") or ""
                why_not = {"subscribed": "只是关注的仓库发版", "ci_activity": "CI 通过了，没什么要做的"}.get(x["reason"])
                if title.startswith("Bump "):
                    why_not = "机器人升级依赖"
                judge(title, why_not, key=x["id"], summary=f"{x['reason']}：{title}", link=url, time=x["updated_at"])
        if "notion-list-recent-pages" in tools:
            for p in (use(tag, "notion-list-recent-pages") or {}).get("pages", []):
                page = use(tag, "notion-fetch", {"id": p["id"]}) or {}
                why_not = None if page.get("text") else "空白的模板页"
                judge(p["title"], why_not, key=p["id"], summary=page.get("text") or p["title"], link=p["url"],
                      time=page.get("page_last_edited_at", ""))
        if "search_mail" in tools:
            # Searched first, then the ones worth it read: a conversation found by two searches
            # is looked at once, by what the first found.
            found = {}
            for query in ["category:primary newer_than:7d", "in:sent newer_than:7d", "category:promotions newer_than:7d",
                          "category:updates newer_than:7d"]:
                for t in use(tag, "search_mail", {"query": query}) or []:
                    why_not = ("促销邮件" if "promotions" in query else
                               "GitHub 的通知邮件，GitHub 那边已经收了" if "github.com" in t["from"] else None)
                    found.setdefault(t["key"], (t, why_not))
            for t, why_not in found.values():
                if not why_not or t["subject"] in wants:
                    use(tag, "read_mail", {"key": t["key"]})
                judge(t["subject"], why_not, key=t["key"], summary=t["subject"], link=t["link"], time=t["at"])
        if "kb_search" in tools:
            text = use(tag, "kb_search", {"q": "发布"}) or ""
            found = re.search(r"\S+\.md", text)
            if found:
                judge("发布流程", None, key=found.group(0), summary=text)
        said.append(f"{name}：收进 {kept} 条，跳过 {skipped} 条")
    send({"type": "done", "text": "\n".join(said)})


def first_line():
    """The start line, read a byte at a time: what comes after it is read as each part needs."""
    buf = b""
    while not buf.endswith(b"\n"):
        c = os.read(0, 1)
        if not c:
            sys.exit(0)
        buf += c
    return json.loads(buf)


start = first_line()
if start.get("type") == "levels":
    # As the sidecar's `thinkingOf`: a model named 「不会思考」 takes off only, 「想得深」 cannot
    # stop and goes up to max; any other is one pi does not know, at the levels most servers take.
    model = start.get("model", "")
    known = "不会思考" in model or "想得深" in model
    levels = ["off"] if "不会思考" in model else ["low", "medium", "high", "xhigh", "max"] if "想得深" in model else ["off", "low", "medium", "high"]
    send({"type": "levels", "levels": levels, "known": known})
    sys.exit(0)
if start.get("conversation"):
    lines_file = []
    if len(sys.argv) > 1:
        with open(sys.argv[1]) as f:
            lines_file = json.load(f)
    converse(start, lines_file)
    sys.exit(0)
with open("start.json", "w") as f:
    json.dump(start, f, ensure_ascii=False)
answers = []
n = 0
prompt = start.get("prompt", "")
lines = []
if len(sys.argv) > 1:
    with open(sys.argv[1]) as f:
        lines = json.load(f)
for entry in lines:
    if entry["when"] in prompt:
        for name, args in entry.get("calls", []):
            n += 1
            call(n, name, args)
        send({"type": "done", "text": entry["say"]})
        sys.exit(0)
if "收集他连接的账号" in start.get("system", ""):
    if "服务商出错" in start["system"]:
        down = {"message": "502 <html>", "status": 502, "passing": True, "tries": 1, "reason": "502"}
        if start.get("patience"):
            send({"type": "waiting", **down, "ms": start["patience"]["ms"]})
            time.sleep(start["patience"]["ms"] / 1000)
        send({"type": "error", **down})
        sys.exit(0)
    collect(start["system"])
    sys.exit(0)
if "归纳新收进的内容" in prompt and not calls_in(prompt):
    if "归纳不了" in prompt:
        send({"type": "error", "message": "归纳不了"})
        sys.exit(0)
    said = []
    n += 1
    r = call(n, "search_items", {"words": "值得记下"})
    found = re.search(r"^\[(\S+?)\]", r["text"], re.M)
    if found:
        n += 1
        call(n, "edit_page", {"page": "看过的新内容", "kind": "topic",
                              "add": [{"section": "概述", "text": "有一条值得记下的新内容", "refs": [{"item": found.group(1), "quote": "值得记下"}]}]})
        n += 1
        call(n, "skip_page", {"pages": ["猫"], "why": "只出现过一次"})
    said.append("归纳好了" if found else "没有要记的")
    if "到期收拾的文件夹「" in prompt:
        n, text = tidy(prompt, n)
        said.append(text)
    send({"type": "done", "text": "\n".join(said)})
    sys.exit(0)
if "写一份用户让你定期写的" in prompt and not calls_in(prompt) and "\nfail " not in prompt:
    r = call(1, "search_items", {})
    first = r["text"].splitlines()[0] if r["text"].startswith("[") else ""
    if first:
        call(2, "write_draft", {"text": "草稿：" + first})
    else:
        call(2, "nothing_to_draft", {"why": "没有新的内容"})
    send({"type": "done", "text": "好了"})
    sys.exit(0)
if "合并 Wiki 的冲突" in prompt:
    places = re.findall(r'<conflict page="([^"]+)" n="(\d+)">.*?<local>\n(.*?)</local>\n<remote>\n(.*?)</remote>', prompt, re.S)
    if any("合并不了" in local + remote for _, _, local, remote in places):
        send({"type": "error", "message": "合并不了"})
        sys.exit(0)
    picks = []
    for page, n_, local, remote in places:
        keep = "remote" if "以仓库为准" in remote else "local" if "以本机为准" in local else "both"
        picks.append({"page": page, "n": int(n_), "keep": keep, "why": "看了两边"})
    n += 1
    r = call(n, "resolve_conflicts", {"picks": picks})
    send({"type": "done", "text": r["text"]})
    sys.exit(0)
if "回看 Wiki" in prompt and not calls_in(prompt):
    n += 1
    r = call(n, "wiki_pages", {})
    found = "看过的新内容" in r["text"]
    if found:
        n += 1
        call(n, "edit_page", {"page": "看过的新内容", "summary": "回看时补上的摘要"})
    send({"type": "done", "text": "回看好了" if found else "没有要改的"})
    sys.exit(0)
for line in prompt.splitlines():
    line = line.strip()
    provider(line)
    if line.startswith("wait "):
        while not os.path.exists(line[5:]):
            time.sleep(0.02)
    if line.startswith("compact "):
        history = start.get("history") or []
        send({"type": "compacted", "summary": line[8:], "through": history[-1]["id"] if history else None})
    if line.startswith("fail "):
        send(failure(line[5:]))
        sys.exit(0)
    if line.startswith("call "):
        _, name, *rest = line.split(" ", 2)
        n += 1
        r = call(n, name, json.loads(rest[0]) if rest else {})
        answers.append(("错误：" if r.get("error") else "") + r["text"])
send({"type": "done", "text": "\n".join(answers) or "收到"})
