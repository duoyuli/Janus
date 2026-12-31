#!/usr/bin/env python3
"""The demonstration's recording in frontend/macos/Sources/JanusState/Tour.

On the screenshots' demonstration data (screenshots.py), with the scripted agent doing the work,
the steward notes a promise made in Claude Code as a follow-up for the ledger project; the person
passes it to a team, the lead breaks it down, the collaborators work and one looks for what is wrong with it, the lead asks one question, the
team delivers and the delivery, once seen, leaves the inbox. At each of these moments the app reads every page the
demonstration shows, and keeps what the server answered (`tour-mark`, `tour-seal`); the recording,
`tour-<lang>.json`, is what the app plays back when someone watches the demonstration, with no
server and no model. Recorded again whenever what the server sends the app changes shape: the
app's tests check the recordings still read (TourTests).

With `--vm` it is recorded in the tests' virtual machine, as the screenshots are.

Usage: frontend/macos/e2e/tour.py [--lang en|zh ...] [--out DIR] [--vm] [--keep]
"""

import argparse
import copy
import json
import os
import shutil
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from screenshots import BASE, TEXTS, Stage, each_language, in_machine, steward_setup  # noqa: E402
import vm  # noqa: E402
from lib import ROOT, SCRATCH, SERVER_BUILT, Failure, say, wait  # noqa: E402

PROJECT = "ledger"
# The server's program in an installed app.
INSTALLED = "/Applications/Janus.app/Contents/MacOS/janus-server"
# What was said in Claude Code, what the person asks the steward, and the follow-up it notes for
# the ledger project: the same work as the ledger's goal in the screenshots.
STEWARD = {
    "en": {
        "said": ["I promised Maria the invoice CSV export by Friday, with tests and API docs"],
        "ask": "Who is waiting on me this week?",
        "follow_up": "Add CSV export for invoices, with tests and API docs (Maria is waiting)",
        "reply": "**Maria** is waiting on the invoice CSV export; you promised it by Friday. "
                 "It is ledger's work, so I noted it for that project: send it from your follow-ups.\n\nBased on: Agent sessions, 1 item",
    },
    "zh": {
        "said": ["我答应王总周五前给发票加上 CSV 导出，测试和接口文档也要补上"],
        "ask": "这周谁在等我？",
        "follow_up": "给发票加上 CSV 导出，补上测试和接口文档（王总在等）",
        "reply": "**王总**在等发票的 CSV 导出，你答应了周五前给他。这是 ledger 的活，我记成了它的跟进，点一下就能派过去。\n\n依据：Agent 会话，1 条",
    },
}


def friday():
    """The coming Friday, as the follow-up's due date."""
    t = time.time()
    while time.localtime(t).tm_wday != 4:
        t += 86400
    return time.strftime("%Y-%m-%d", time.localtime(t))


def steward(s):
    """The steward set up on the stage, with the promise noted as a follow-up for the ledger project;
    the follow-up's row as the steward's page lists it."""
    a = STEWARD[s.lang]
    t = copy.deepcopy(s.t)
    t["steward"]["said"] = a["said"]
    t["steward"]["talk"] = [(a["ask"], [("add_follow_up", {"text": a["follow_up"], "due": friday(), "project": PROJECT})], a["reply"])]
    steward_setup(s.api, t, s.lines)
    s.api("POST", "/api/steward/messages", {"text": a["ask"]}, 120)
    return wait(lambda: next(iter(s.api("GET", f"/api/steward?lang={s.lang}")["followUps"]["open"]), None), "管家记下的跟进", 60)


def frame(app, name, *pages):
    """Frame `name`: everything read afresh, then each of `pages` (lists of commands) shown, and
    the frame closed."""
    app.do(f"tour-mark {name}")
    show(app, *pages)
    seal(app, name)


def show(app, *pages):
    """Each of `pages` (lists of commands) shown, long enough to be read."""
    for commands in pages:
        app.do(*commands)
        time.sleep(1.2)


def seal(app, name):
    """Frame `name` closed."""
    app.do("tour-seal")
    say(f"  {name}")


# The pages every frame reads: the steward's, the inbox and the ledger project's.
AROUND = [["open steward", "steward-tab today"], ["steward-tab followUps"], ["open inbox"], [f"open project:{PROJECT}"]]


def run_pages(run, *tabs):
    """The run's page: the lead's conversation alone, with the acceptance criteria and the subtasks beside
    it, with each of the subtasks `tabs`, and alone again."""
    return [[f"open run:{run}", "page talk"], ["page plan"]] + [["page subtask:" + t] for t in tabs] + [["page talk"]]


def anywhere(path):
    """The recording ships with the app: this machine's paths in it become those of an installed one."""
    with open(path, encoding="utf-8") as f:
        text = f.read()
    text = text.replace(os.environ.get(SERVER_BUILT) or os.path.join(ROOT, "backend", "target", "debug", "janus"), INSTALLED)
    if ROOT in text:
        raise Failure(f"录像里还有这台电脑上的路径：{ROOT}")
    with open(path, "w", encoding="utf-8") as f:
        f.write(text.replace(os.path.expanduser("~"), "/Users/me"))


def record(s, out):
    t = s.t
    s.history()
    row = steward(s)
    app = s.open_app()
    app.do("reload")
    frame(app, "start", *AROUND)

    # The person picks the team in the follow-up's sheet; unpicked it would go to 项目主控, who takes the delivery too.
    run = s.api("POST", f"/api/steward/follow-ups/{row['id']}/send", {"goal": row["goal"], "project": PROJECT, "who": {"preset": "dev"}})["run"]
    s.lead(run, "orchestrate", {"subtasks": t["subtasks"]})
    for memory in t["memories"]:
        s.lead(run, "remember", memory)
    time.sleep(2)
    frame(app, "planned", *run_pages(run), *AROUND)

    # T1 and T2 done, the critique of T2 at work, held there while it is read.
    wait(lambda: s.done(run, "T1", "T2"), "T1 和 T2 完成", 240)
    wait(lambda: s.working(run, "C1"), "C1 在挑错", 120)
    time.sleep(2)
    frame(app, "working", *run_pages(run, "T1", "T2", "T3", "C1"))
    s.fake.touch("hold-C1")
    wait(lambda: s.done(run, "C2", "T3"), "T2 改好，T3 完成", 180)

    # The lead's question, waiting on the person.
    s.lead(run, "ask", t["ask"])

    def card(st):
        return next((c for c in (st.get("run") or {}).get("cards", []) if c["kind"] == "decision"), None)
    key = card(app.until(card, "任务页列出负责人的提问", f"open run:{run}", "page talk"))["key"]
    frame(app, "asking", *run_pages(run, "C1"), ["open inbox"])

    # Answered as the person would, then delivered while the person is not on its page.
    app.do(f"open run:{run}", f"card-pick {key} {t['ask']['options'][0]}", f"card-send {key}")
    wait(lambda: any(e["type"] == "question.answered" for e in s.events(run)), "提问的回答到达服务", 30)
    app.do("open inbox")
    s.deliver(run, "main")
    time.sleep(2)

    # Opening the run's page sees its delivery, which then leaves the inbox: the page is read first,
    # and the delivery is put back in the inbox for this frame, where the person has yet to open it.
    def waiting():
        return next((e["key"] for e in s.api("GET", "/api/inbox")["pending"] if e["key"].startswith(f"{run}/")), None)
    delivered = wait(waiting, "交付进收件箱", 30)
    app.do("tour-mark delivered")
    show(app, *run_pages(run), ["open inbox"])
    wait(lambda: not waiting(), "看过的交付离开收件箱", 30)
    s.api("POST", "/api/inbox/marks", {"key": delivered})
    show(app, *AROUND)
    seal(app, "delivered")
    if not waiting():
        raise Failure("录交付这一帧时，收件箱里没有这次交付")

    frame(app, "seen", *run_pages(run), *AROUND)
    if waiting():
        raise Failure("看过的交付还在收件箱里")

    path = os.path.join(out, f"tour-{s.lang}.json")
    app.do(f"tour-save {path} {row['id']} {run}")
    if not os.path.exists(path):
        raise Failure(f"应用没有写出 {path}")
    anywhere(path)
    size = os.path.getsize(path)
    with open(path) as f:
        frames = [fr["name"] for fr in json.load(f)["frames"]]
    say(f"  tour-{s.lang}.json：{size // 1024} KB，{len(frames)} 帧（{'、'.join(frames)}）")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--lang", action="append", choices=sorted(TEXTS), help="only these languages (repeatable)")
    p.add_argument("--out", default=os.path.join(ROOT, "frontend", "macos", "Sources", "JanusState", "Tour"), help="where the recordings go")
    p.add_argument("--vm", action="store_true", help="in the tests' virtual machine, not on this Mac's screen")
    p.add_argument("--keep", action="store_true", help=f"keep {BASE} (the last language's home and logs)")
    a = p.parse_args()
    if vm.GUEST in os.environ:
        # `in_machine` takes the recordings out.
        def tape(lang, server_bin, app_bin, node):
            raw = os.path.join(os.environ[SCRATCH], lang)
            os.makedirs(raw, exist_ok=True)
            with Stage(lang, server_bin, app_bin, node, os.path.join(BASE, "shots")) as s:
                record(s, raw)
        return each_language(a.lang, a.keep, tape)
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)

    def do(lang, server_bin, app_bin, node):
        with Stage(lang, server_bin, app_bin, node, os.path.join(BASE, "shots")) as s:
            record(s, out)
    if a.vm:
        try:
            in_machine(os.path.abspath(__file__), a.lang or sorted(TEXTS),
                       lambda raw, lang: shutil.copyfile(os.path.join(raw, f"tour-{lang}.json"), os.path.join(out, f"tour-{lang}.json")))
        except Failure as e:
            sys.exit(f"\n✗ {e}")
    else:
        each_language(a.lang, a.keep, do)
    say(f"\n演示的录像在 {out}；提交前在应用里完整看一遍（帮助 › 观看演示）")


if __name__ == "__main__":
    main()
