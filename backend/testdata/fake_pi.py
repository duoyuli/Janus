#!/usr/bin/env python3
"""A stand-in for the steward's sidecar (backend/steward/sidecar.mjs) in tests: it speaks the
same lines on stdin and stdout, and does what the prompt says instead of asking a model.

- Each prompt line `call <tool> <json args>` calls that tool and waits for Janus's answer.
- A prompt line `fail <words>` ends with an error.
- A prompt line `wait <path>` waits until that file exists: a test holds a wake half way.
- The brief's prompt (it names search_items and calls nothing) searches the newest items and
  briefs the first; when an item holds a promise (「答应」), it notes a follow-up.
- A look over what came in (its prompt says 「整理新内容」) searches for 「值得记下」: an item that
  holds it goes into the wiki's topic page 「看过的新内容」, quoting it, and 「猫」 is let be with a
  reason; nothing found, nothing written.
- The nightly inspection (its prompt says 「巡检 Wiki」) lists the pages: when 「看过的新内容」 is one,
  it rewrites that page's summary; otherwise it changes nothing.
- A merge of the wiki's conflicts (its prompt says 「合并 Wiki 的冲突」) picks for every place
  shown: remote when the repository's side holds 「以仓库为准」, local when this Mac's holds
  「以本机为准」, else both; a place holding 「合并不了」 fails the wake instead.
- A look at a folder to tidy (its prompt says 「整理文件夹「」) lists it, then proposes moving each
  `.dmg` to the Trash (group 「装过的安装包」) and each `.png` into 「截图」 (made first when it is
  not there); a change Janus refuses is left out and the rest proposed again; with nothing left,
  it proposes nothing.
- The wake ends with `done`, its text the answers it got, one a line (or `收到` with none).
- With a lines file as its argument (a JSON list of `{"when", "calls", "say"}`), a prompt holding
  some `when` calls that entry's tools (`[name, args]` each) and answers with its `say` instead:
  plausible words for the README's pictures (frontend/macos/e2e/screenshots.py).

- A judgment (`"admit": true` in start) asks Janus before each model request, then hands in
  decisions with submit_decisions: the events whose words hold 「急」 told in one group, the
  others let be. Words in an event steer it: 「调别的工具」 calls search_items first, 「先交错」
  hands in a wrong answer before the right one, 「一直错」 only wrong ones, 「不交」 none, 「慢」
  waits 20 seconds after its first request is let through.

The start line is written to `start.json` in the working directory, for tests to read.
"""
import json
import os
import re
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


def admit(n):
    send({"type": "admit", "id": f"a{n}"})
    while True:
        msg = json.loads(sys.stdin.readline())
        if msg.get("type") == "admitted" and msg.get("id") == f"a{n}":
            return msg


def judge(start):
    prompt = start["prompt"]
    batch = re.search(r"batch[:：]\s*(\S+)", prompt).group(1)
    events = re.findall(r'<event id="([^"]+)" evidence="([^"]+)"[^>]*>(.*?)</event>', prompt, re.S)
    words = " ".join(e[2] for e in events)
    urgent = [e for e in events if "急" in e[2]]
    right = {
        "batch": batch,
        "tells": [{"events": [e[0] for e in urgent], "title": "有件急事要你看", "evidence": [urgent[0][1]], "next": "看一眼"}] if urgent else [],
        "skips": [{"event": e[0], "why": "low_value"} for e in events if e not in urgent],
    }
    wrong = {"batch": batch, "tells": [], "skips": []}
    plan = [right]
    if "先交错" in words:
        plan = [wrong, right]
    if "一直错" in words:
        plan = [wrong, wrong, wrong]
    if "不交" in words:
        plan = []
    n = 0
    for i, answer in enumerate(plan or [None]):
        r = admit(i + 1)
        if not r.get("ok"):
            send({"type": "error", "message": r.get("reason", "")})
            return
        if i == 0 and "慢" in words:
            time.sleep(20)
        if answer is None:
            break
        if i == 0 and "调别的工具" in words:
            n += 1
            call(n, "search_items", {})
        n += 1
        r = call(n, "submit_decisions", answer)
        if not r.get("error"):
            break
    send({"type": "done", "text": "判断完了"})


start = json.loads(sys.stdin.readline())
with open("start.json", "w") as f:
    json.dump(start, f, ensure_ascii=False)
if start.get("admit"):
    judge(start)
    sys.exit(0)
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
if "整理新内容" in prompt and not any(line.strip().startswith("call ") for line in prompt.splitlines()):
    n += 1
    r = call(n, "search_items", {"words": "值得记下"})
    found = re.search(r"^\[(\S+?)\]", r["text"], re.M)
    if found:
        n += 1
        call(n, "edit_page", {"page": "看过的新内容", "kind": "topic",
                              "add": [{"section": "概述", "text": "有一条值得记下的新内容", "refs": [{"item": found.group(1), "quote": "值得记下"}]}]})
        n += 1
        call(n, "skip_page", {"page": "猫", "why": "只出现过一次"})
    send({"type": "done", "text": "整理好了" if found else "没有要记的"})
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
if "整理文件夹「" in prompt and not any(line.strip().startswith("call ") for line in prompt.splitlines()):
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
    if changes:
        send({"type": "done", "text": r["text"]})
    else:
        send({"type": "done", "text": "没有要整理的"})
    sys.exit(0)
if "巡检 Wiki" in prompt and not any(line.strip().startswith("call ") for line in prompt.splitlines()):
    n += 1
    r = call(n, "wiki_pages", {})
    found = "看过的新内容" in r["text"]
    if found:
        n += 1
        call(n, "edit_page", {"page": "看过的新内容", "summary": "巡检时补上的摘要"})
    send({"type": "done", "text": "巡检好了" if found else "没有要改的"})
    sys.exit(0)
if "search_items" in prompt and not any(line.strip().startswith("call ") for line in prompt.splitlines()):
    n += 1
    r = call(n, "search_items", {})
    first = r["text"].splitlines()[0] if r["text"] else ""
    # A promise among the items becomes a follow-up, as a real brief would note it.
    if "答应" in r["text"]:
        n += 1
        call(n, "add_follow_up", {"text": "回复答应过的事"})
    send({"type": "done", "text": "今日简报：" + first})
    sys.exit(0)
for line in prompt.splitlines():
    line = line.strip()
    if line.startswith("wait "):
        while not os.path.exists(line[5:]):
            time.sleep(0.02)
    if line.startswith("fail "):
        send({"type": "error", "message": line[5:]})
        sys.exit(0)
    if line.startswith("call "):
        _, name, *rest = line.split(" ", 2)
        n += 1
        r = call(n, name, json.loads(rest[0]) if rest else {})
        answers.append(("错误：" if r.get("error") else "") + r["text"])
send({"type": "done", "text": "\n".join(answers) or "收到"})
