#!/usr/bin/env python3
"""The demonstration video in docs/assets/demo (docs/operations/20261206-e2e_tests.md#demo_video).

On the screenshots' demonstration data (screenshots.py), the app goes through one run from
start to finish, as the person would: a goal written on the ledger project's start page and handed to
its team, the lead's subtasks, the collaborators at work, the independent verification, the
lead's question answered on the run page, the delivery, the inbox and the steward. The app
pictures its own window at each step, in the dark and the light appearance; ImageMagick puts a
caption under each picture and joins them, each held as long as it takes to read, into an
animated GIF per language and appearance, which the README shows (GitHub plays no video kept in
the repository).

Usage: frontend/macos/e2e/video.py [--lang en|zh ...] [--out DIR] [--keep]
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

from screenshots import BASE, SRGB, TEXTS, Stage, each_language, steward_setup  # noqa: E402
from lib import ROOT, Failure, say, wait  # noqa: E402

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
        "verify": "Another employee verifies the work independently",
        "ask": "Only the decisions that are yours come to you",
        "delivery": "The delivery shows the evidence for every criterion",
        "inbox": "What every project needs from you, in one inbox",
        "steward": "The Steward keeps track of what you promised",
        "end": ("One person, a team of agents", "github.com/duoyuli/Janus"),
    },
    "zh": {
        "goal": "在项目里说一件要做的事，交给一支团队",
        "plan": "负责人拆解目标、分派子任务，每个子任务都带验收标准",
        "work": "数字员工各自动手：计划、思考、每一处改动都看得见",
        "verify": "另一名数字员工独立验证",
        "ask": "只有需要你拍板的事，才来找你",
        "delivery": "交付时，每条验收标准都拿出证据",
        "inbox": "各个项目等你处理的事，都在收件箱",
        "steward": "管家记得你答应过什么",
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
    reel.take("goal", 1.5, "open start:ledger", "start-text ")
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
    reel.take("plan", 3.5, f"open run:{run}", "page workbench", "session-tab", "inspector subtasks")
    say(f"  {s.lang}：plan")

    # T1 at work, thinking and planning before its edits; T2 once it has edited and handed in.
    reel.take("work", 2.5, "session-tab T1")
    wait(lambda: s.done(run, "T1"), "T1 完成", 120)
    wait(lambda: s.working(run, "T2"), "T2 改了文件", 120)
    time.sleep(2)
    reel.take("work", 3.0, "session-tab T2")
    say(f"  {s.lang}：work")

    # T3 and V1 hold at work while V1 is pictured.
    wait(lambda: s.done(run, "T2"), "T2 完成", 180)
    wait(lambda: s.working(run, "T3", "V1"), "T3 和 V1 在干活", 120)
    time.sleep(2)
    reel.take("verify", 3.0, "session-tab V1")
    reel.take("verify", 2.5, "session-tab", "inspector subtasks")
    s.fake.touch("hold-T3")
    s.fake.touch("hold-V1")
    wait(lambda: s.done(run, "T3", "V1"), "T3 和 V1 完成", 120)
    say(f"  {s.lang}：verify")

    # The lead's question, answered on the run page.
    s.lead(run, "ask_user", t["ask"])

    def card(st):
        return next((c for c in (st.get("run") or {}).get("cards", []) if c["kind"] == "decision"), None)
    key = card(app.until(card, "任务页列出负责人的提问", f"open run:{run}", "session-tab"))["key"]
    time.sleep(1)
    reel.take("ask", 2.5)
    reel.take("ask", 1.5, f"card-pick {key} {t['ask']['options'][0]}")
    app.do(f"card-send {key}")
    wait(lambda: any(e["type"] == "question.answered" for e in s.events(run)), "提问的回答到达服务", 30)
    say(f"  {s.lang}：ask")

    s.deliver(run, "main")
    time.sleep(2)
    reel.take("delivery", 3.5, f"open run:{run}", "page workbench", "session-tab", "inspector subtasks", "mention")
    reel.take("delivery", 3.5, "swipe -360")
    say(f"  {s.lang}：delivery")

    reel.take("inbox", 3.5, "open inbox")
    say(f"  {s.lang}：inbox")

    # The steward: what was said in Claude Code, and asked who is waiting.
    steward_setup(s.api, t, s.lines)
    said, _, _ = t["steward"]["talk"][0]
    reel.take("steward", 1.5, "reload", "open steward", "steward-page home", "steward-draft ")
    reel.typing("steward", "steward-draft", said, 5, 0.18, 1.0)
    s.api("POST", "/api/steward/messages", {"text": said}, 120)
    reel.take("steward", 4.0, "steward-draft ")
    say(f"  {s.lang}：steward")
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
    p.add_argument("--keep", action="store_true", help=f"keep {BASE} (the last language's home, pictures and logs)")
    a = p.parse_args()
    if not shutil.which("magick"):
        sys.exit("需要 ImageMagick（brew install imagemagick）：视频用它加字幕、合成 GIF")
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)

    def do(lang, server_bin, app_bin, node):
        raw = os.path.join(BASE, "shots")
        with Stage(lang, server_bin, app_bin, node, raw) as s:
            frames = record(s)
        publish(raw, frames, lang, out)
    each_language(a.lang, a.keep, do)
    say(f"\n演示视频在 {out}；提交前完整看一遍")


if __name__ == "__main__":
    main()
