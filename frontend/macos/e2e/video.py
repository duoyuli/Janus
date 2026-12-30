#!/usr/bin/env python3
"""The demonstration video in docs/assets/demo.

On the screenshots' demonstration data (screenshots.py), the app goes through one run from
start to finish, as the person would: a goal written on the ledger project's start page and handed to
its team, the lead's subtasks, the collaborators at work, the critique, the
lead's question answered on the run page, the delivery, the inbox, and the steward, which drafts what
it is asked for a project's liaison, who has an Agent do it. The app
pictures its own window at each step, in the dark and the light appearance; ImageMagick puts a
caption under each picture and joins them, each held as long as it takes to read, into an
animated GIF per language and appearance, which the README shows (GitHub plays no video kept in
the repository). Recorded again when a page or a step it shows has changed, its captions with it
(`CAPTIONS`); watch each one to the end before committing it.

With `--vm` it is recorded in the tests' virtual machine, as the screenshots are.

Usage: frontend/macos/e2e/video.py [--lang en|zh ...] [--out DIR] [--vm] [--keep]
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from screenshots import BASE, SRGB, TEXTS, Stage, each_language, in_machine, steward_setup  # noqa: E402
import vm  # noqa: E402
from lib import ROOT, SCRATCH, Failure, say, wait  # noqa: E402

# The GIF's width: the window's pictures are taken at twice this.
WIDTH = 1280
CAPTION = 76
LOOKS = {"light": {"ground": "#f5f5f7", "text": "#1d1d1f", "muted": "#86868b"},
         "dark": {"ground": "#1e1e1e", "text": "#f5f5f7", "muted": "#8e8e93"}}
# Hiragino Sans GB ships with every macOS and has both scripts.
FONT = "/System/Library/Fonts/Hiragino Sans GB.ttc"
ICON = os.path.join(ROOT, "docs", "assets", "icon.png")

# The captions, by step; each says what the picture shows, not how Janus is built.
CAPTIONS = {
    "en": {
        "goal": "In a project, say what needs doing and who does it",
        "plan": "The lead breaks it down into subtasks, each with acceptance criteria",
        "work": "Each digital employee works in view: plan, thinking, every edit",
        "critique": "Before it is delivered, another employee looks for what is wrong with it",
        "ask": "Only the decisions that are yours come to you",
        "delivery": "The delivery gives you the conclusion and what changed",
        "inbox": "What every project needs from you, in one inbox",
        "steward": "The Steward keeps track of what you promised",
        "handoff": "Tell it what needs doing, and it writes a draft for the project's liaison",
        "liaison": "The liaison picks who does it, checks the result, then tells you",
        "end": ("One person, a team of agents", "github.com/duoyuli/Janus"),
    },
    "zh": {
        "goal": "在项目里说一件要做的事，交给一支团队",
        "plan": "负责人拆解目标、分派子任务，每个子任务都带验收标准",
        "work": "数字员工各自动手：计划、思考、每一处改动都看得见",
        "critique": "交付之前，另一名数字员工来挑错",
        "ask": "只有需要你拍板的事，才来找你",
        "delivery": "交付给你的是结论和改动",
        "inbox": "各个项目等你处理的事，都在收件箱",
        "steward": "管家记得你答应过什么",
        "handoff": "跟它说一件要做的事，它写好草稿，交给项目的接口人",
        "liaison": "接口人挑人去做，验收过了再告诉你",
        "end": ("一个人，一支 Agent 团队", "github.com/duoyuli/Janus"),
    },
}
STEPS = [k for k in CAPTIONS["zh"] if k != "end"]


def typed(text, steps):
    """`text` as it appears while it is typed, in `steps` growing prefixes."""
    n = len(text)
    return [text[:max(1, round(n * (i + 1) / steps))] for i in range(steps)]


class Reel:
    """The pictures taken so far, in order, each with its step and how long it is held (seconds)."""

    def __init__(self, stage):
        self.s, self.frames = stage, []

    def take(self, step, hold, *commands, settle=1.0):
        name = f"f{len(self.frames):03d}"
        self.s.picture(name, *commands, settle=settle)
        self.frames.append((name, step, hold))

    def typing(self, step, command, text, steps, hold, final):
        """The draft written by `command` (`start-text`, `steward-draft`) as it is typed."""
        for i, part in enumerate(typed(text, steps)):
            self.take(step, final if i == steps - 1 else hold, f"{command} {part}", settle=0.3)


def record(s):
    """Stage the run and picture each step of it; the reel."""
    t = s.t
    s.history()
    s.loops()
    app = s.open_app()
    reel = Reel(s)

    # The goal, written on the ledger's start page and handed to its team.
    reel.take("goal", 1.5, "open start:ledger", 'start-who {"preset":"dev"}', "start-text ")
    reel.typing("goal", "start-text", t["goal"], 7, 0.18, 1.6)
    app.do("press command-return")
    run = wait(lambda: next((r["id"] for r in s.api("GET", "/api/records?project=ledger")["records"]
                             if t["goal"] in json.dumps(r, ensure_ascii=False)), None), "应用交给负责人的任务", 60)
    s.fake.wait_call("goal " + t["goal"], 90)
    say(f"  {s.lang}：goal")

    s.lead(run, "orchestrate", {"subtasks": t["subtasks"]})
    for memory in t["memories"]:
        s.lead(run, "remember", memory)
    time.sleep(2)
    reel.take("plan", 3.0, f"open run:{run}", "page plan")
    say(f"  {s.lang}：plan")

    # T1 at work, thinking and planning before its edits; T2 once it has edited and handed in.
    reel.take("work", 2.5, "page subtask:T1")
    wait(lambda: s.done(run, "T1"), "T1 完成", 120)
    wait(lambda: s.working(run, "T2"), "T2 改了文件", 120)
    time.sleep(2)
    reel.take("work", 2.5, "page subtask:T2")
    say(f"  {s.lang}：work")

    # The critique of T2 holds at work while it is pictured.
    wait(lambda: s.done(run, "T2"), "T2 完成", 180)
    wait(lambda: s.working(run, "C1"), "C1 在挑错", 120)
    time.sleep(2)
    reel.take("critique", 3.0, "page subtask:C1")
    reel.take("critique", 2.0, "page plan")
    s.fake.touch("hold-C1")
    wait(lambda: s.done(run, "C2", "T3"), "T2 改好，T3 完成", 180)
    say(f"  {s.lang}：critique")

    # The lead's question, answered on the run page.
    s.lead(run, "ask_user", t["ask"])

    def card(st):
        return next((c for c in (st.get("run") or {}).get("cards", []) if c["kind"] == "decision"), None)
    key = card(app.until(card, "任务页列出负责人的提问", f"open run:{run}", "page talk"))["key"]
    time.sleep(1)
    reel.take("ask", 2.5)
    reel.take("ask", 1.5, f"card-pick {key} {t['ask']['options'][0]}")
    app.do(f"card-send {key}")
    wait(lambda: any(e["type"] == "question.answered" for e in s.events(run)), "提问的回答到达服务", 30)
    say(f"  {s.lang}：ask")

    s.deliver(run, "main")
    time.sleep(2)
    reel.take("delivery", 3.0, f"open run:{run}", "page talk")
    reel.take("delivery", 3.0, "swipe -360")
    say(f"  {s.lang}：delivery")

    reel.take("inbox", 3.0, "open inbox")
    say(f"  {s.lang}：inbox")

    # The steward: what was said in Claude Code, asked who is waiting; then asked for something to be
    # done, which it drafts for the liaison there.
    steward_setup(s.api, t, s.lines)
    talk = t["steward"]["talk"]
    s.api("POST", "/api/steward/messages", {"text": talk[0][0]}, 120)
    reel.take("steward", 3.5, "reload", "open steward", "steward-tab today", "steward-draft ")
    said = talk[-1][0]
    reel.typing("handoff", "steward-draft", said, 4, 0.18, 1.0)
    s.api("POST", "/api/steward/messages", {"text": said}, 120)
    reel.take("handoff", 3.0, "steward-draft ")
    say(f"  {s.lang}：steward")

    # Sent: the liaison has an Agent do it, looks at what comes back, merges it and says so.
    draft = s.api("GET", "/api/steward")["projects"]["drafts"][0]["id"]
    chat = s.api("POST", f"/api/steward/dispatches/{draft}/send", {})["run"]
    guide = t["steward"]["guide"]
    wait(lambda: s.said(chat, guide["said"]), "接口人把活派出去", 90)
    time.sleep(2)
    reel.take("liaison", 2.0, "reload", f"open solo:{chat}")
    s.taken_back(chat, "handbook", "guide", guide["title"], guide["report"])
    time.sleep(2)
    reel.take("liaison", 3.0)
    say(f"  {s.lang}：liaison")
    return reel.frames


def caption(picture, step, text, look, out):
    """`picture` at the GIF's width, with the step's caption on a band under it."""
    c = LOOKS[look]
    number = f"{STEPS.index(step) + 1} / {len(STEPS)}"
    cmd = ["magick", picture, "-profile", SRGB, "-resize", f"{WIDTH}x", "-background", c["ground"], "-gravity", "south", "-splice", f"0x{CAPTION}",
           "-font", FONT, "-pointsize", "26", "-fill", c["text"], "-annotate", f"+0+{CAPTION // 2 - 17}", text,
           "-gravity", "southwest", "-pointsize", "18", "-fill", c["muted"], "-annotate", f"+28+{CAPTION // 2 - 12}", number,
           "-strip", out]
    done = subprocess.run(cmd, capture_output=True, text=True)
    if done.returncode != 0:
        raise Failure(f"magick 给 {os.path.basename(picture)} 加字幕失败：{done.stderr.strip()[-400:]}")


def end_card(size, lines, look, out):
    """The last picture: the icon, the name, the line under it and where to get it."""
    c = LOOKS[look]
    w, h = size
    cmd = ["magick", "-size", f"{w}x{h}", f"xc:{c['ground']}",
           "(", ICON, "-resize", "160x160", ")", "-gravity", "center", "-geometry", "+0-120", "-composite",
           "-font", FONT, "-fill", c["text"], "-pointsize", "64", "-annotate", "+0+20", "Janus",
           "-pointsize", "30", "-annotate", "+0+92", lines[0],
           "-fill", c["muted"], "-pointsize", "22", "-annotate", "+0+148", lines[1], "-strip", out]
    done = subprocess.run(cmd, capture_output=True, text=True)
    if done.returncode != 0:
        raise Failure(f"magick 画片尾失败：{done.stderr.strip()[-400:]}")


def publish(raw, frames, lang, out):
    """The reel of `lang` in `raw` as `demo-<lang>-<look>.gif` in `out`."""
    for look in LOOKS:
        work = os.path.join(raw, f"gif-{look}")
        os.makedirs(work, exist_ok=True)
        cmd = ["magick"]
        for i, (name, step, hold) in enumerate(frames):
            picture = os.path.join(raw, f"{name}-{look}.png")
            size = subprocess.run(["magick", "identify", "-format", "%w", picture], capture_output=True, text=True).stdout.strip()
            # A capture that came back tiny would be published as a broken frame (screenshots.py).
            if not size.isdigit() or int(size) < 1000:
                raise Failure(f"{name}-{look}.png 只有 {size or '?'} 像素宽，窗口没有截下来；重跑 just video")
            framed = os.path.join(work, f"{i:03d}.png")
            caption(picture, step, CAPTIONS[lang][step], look, framed)
            cmd += ["-delay", str(round(hold * 100)), framed]
        dims = subprocess.run(["magick", "identify", "-format", "%w %h", framed], capture_output=True, text=True).stdout.split()
        last = os.path.join(work, "end.png")
        end_card((int(dims[0]), int(dims[1])), CAPTIONS[lang]["end"], look, last)
        cmd += ["-delay", "400", last]
        # One palette for every frame, so a frame that changes a little stores only what changed.
        gif = os.path.join(out, f"demo-{lang}-{look}.gif")
        cmd += ["-dither", "None", "+map", "-layers", "OptimizePlus", "-loop", "0", gif]
        done = subprocess.run(cmd, capture_output=True, text=True)
        if done.returncode != 0:
            raise Failure(f"magick 合成 {os.path.basename(gif)} 失败：{done.stderr.strip()[-400:]}")
        say(f"  {os.path.basename(gif)}：{os.path.getsize(gif) // 1024} KB")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--lang", action="append", choices=sorted(TEXTS), help="only these languages (repeatable)")
    p.add_argument("--out", default=os.path.join(ROOT, "docs", "assets", "demo"), help="where the GIFs go")
    p.add_argument("--vm", action="store_true", help="in the tests' virtual machine, not on this Mac's screen")
    p.add_argument("--keep", action="store_true", help=f"keep {BASE} (the last language's home, pictures and logs)")
    a = p.parse_args()
    if vm.GUEST in os.environ:
        # `in_machine` takes the pictures out as the app drew them, with what they are pictures of.
        def reel(lang, server_bin, app_bin, node):
            raw = os.path.join(os.environ[SCRATCH], lang)
            with Stage(lang, server_bin, app_bin, node, raw) as s:
                frames = record(s)
            with open(os.path.join(raw, "frames.json"), "w") as f:
                json.dump(frames, f)
        return each_language(a.lang, a.keep, reel)
    if not shutil.which("magick"):
        sys.exit("需要 ImageMagick（brew install imagemagick）：视频用它加字幕、合成 GIF")
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)

    def do(lang, server_bin, app_bin, node):
        raw = os.path.join(BASE, "shots")
        with Stage(lang, server_bin, app_bin, node, raw) as s:
            frames = record(s)
        publish(raw, frames, lang, out)

    def finish(raw, lang):
        with open(os.path.join(raw, "frames.json")) as f:
            publish(raw, json.load(f), lang, out)
    if a.vm:
        try:
            in_machine(os.path.abspath(__file__), a.lang or sorted(TEXTS), finish)
        except Failure as e:
            sys.exit(f"\n✗ {e}")
    else:
        each_language(a.lang, a.keep, do)
    say(f"\n演示视频在 {out}；提交前完整看一遍")


if __name__ == "__main__":
    main()
