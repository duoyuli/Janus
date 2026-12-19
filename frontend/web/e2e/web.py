#!/usr/bin/env python3
"""Web end-to-end test: the web client in Chrome, on the real server it is built into
(docs/operations/20261206-e2e_tests.md#web_e2e).

Builds the web client (`just web`, unless nothing it is built from changed since the last build) and the server that embeds it (cargo build),
starts the server on a scratch Janus home at a free port of 127.0.0.1 with the stand-in agents,
makes runs that wait on the person (questions with and without quick answers, a permission, a
form, a delivery) and a chat that published a page, then runs the Playwright tests beside this script against it: Chrome is paired with a
code taken as the Mac app takes it, then each page's drawn state (`window.__janus.state()`) is
compared item by item with what the service returns, every page is pictured at phone and desktop
width, and what the tests type and click reaches the service. Playwright drives the Chrome installed
on this Mac; it downloads no browser.

Usage: frontend/web/e2e/web.py [--keep] [--built] [-- playwright arguments …]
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
# The server harness every part's end-to-end tests share (backend/e2e/lib.py).
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "..", "backend", "e2e")]

from lib import ADDR, ROOT, Ctx, Failure, Registry, Server, build_server, build_web, local_token, lower_priority, machine_lock, real_node, say, scratch, stand_in_runtimes, subtask, wait  # noqa: E402

WEB = os.path.join(ROOT, "frontend", "web")


def build(built):
    """The server binary, with the web client built inside it (already built when `built`)."""
    if not built:
        say("构建 Web 版（just web）…")
        say("  构建好了" if build_web() else "  没有变化，沿用上次的构建")
    say("构建服务（cargo build）…")
    return build_server()


def prepare(ctx):
    """Runs that wait on the person, as the tests expect them (their ids go to the tests)."""
    t = ctx.team("web", members=("m1",))
    # A question with options: answered from the inbox.
    asked = t.run("选一个部署环境")
    text, err = asked.lead().call("ask_user", {"question": "部署到哪个环境？", "why": "需要用户的账号", "options": ["测试", "生产"], "recommend": "测试"})
    if err:
        raise Failure(f"ask_user 被拒绝：{text}")
    asked.wait_event("question.escalated", actor="lead")
    # A question without options: answered on the run page.
    later = t.run("整理一份发布说明")
    text, err = later.lead().call("ask_user", {"question": "发布说明用中文还是英文？", "why": "看读者是谁"})
    if err:
        raise Failure(f"ask_user 被拒绝：{text}")
    later.wait_event("question.escalated", actor="lead")
    # A question with options: picked with a note on its run page, over plain HTTP.
    picked = t.run("定一个版本号")
    text, err = picked.lead().call("ask_user", {"question": "这次发哪个版本号？", "why": "要写进发布说明", "options": ["1.0", "2.0"]})
    if err:
        raise Failure(f"ask_user 被拒绝：{text}")
    picked.wait_event("question.escalated", actor="lead")
    # Its own team: a lead told to finish finishes every lead on the team's scripted agent.
    delivered = ctx.team("web-notes", members=("m1",)).run("写一份笔记")
    delivered.lead()
    delivered.finish("目标已完成：笔记写好了")
    # A goal whose subtasks wait on the person: a permission and a form.
    s = ctx.team("web-session", members=("m1", "m2", "m3"), files={"README.md": "e2e\n"},
                 script={"T1": ["rich"], "T2": ["permission-edit"], "T3": ["elicit"]})
    goal = s.run("看得见的会话")
    goal.lead()
    goal.orchestrate(subtask("T1", s.member("m1")), subtask("T2", s.member("m2")), subtask("T3", s.member("m3")))
    goal.wait_event("subtask.succeeded", subtask="T1")
    goal.wait_event("approval.requested", subtask="T2")
    goal.wait_event("input.requested", subtask="T3")
    # A team whose lead finishes every goal: the goal the browser starts there runs to
    # delivery. Its Agents pass their check, as a person's would, so its team can run.
    fresh = ctx.team("web-new", members=("m1",))
    fresh.fake.touch("lead-go", "目标已完成：网页上提的目标")
    checked = (fresh.lead_agent["id"], fresh.member_agent["id"])
    for c in checked:
        ctx.api("POST", f"/api/agents/{c}/check")
    wait(lambda: all(x.get("phase") == "ok" for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] in checked),
         "web-new 的 Agent 通过配置检查", timeout=90)
    # A chat whose agent published a page: Chrome opens its frame, comments on it and fills its form.
    shown = ctx.open_chat(ctx.team("web-artifact", members=("m1",)).member("m1"))
    shown.act("message", member="lead", text="[artifact] 做一份季度报告")
    published = shown.wait_event("artifact.published")["data"]
    # Two chats that answer at once: one shown while both change within one refresh batch.
    batch = ctx.team("web-batch", members=("m1",))
    batched = [ctx.open_chat(batch.member("m1")).id for _ in range(2)]
    # Each one is in the inbox before the browser opens it.
    wait(lambda: {asked.id, later.id, picked.id, delivered.id, goal.id} <= {e["run"] for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"]},
         "五个 Run 都进了收件箱", timeout=60)
    return {"asked": asked.id, "later": later.id, "picked": picked.id, "delivered": delivered.id, "goal": goal.id, "newTeam": "web-new",
            "artifactChat": shown.id, "artifact": published["artifact"], "batch": batched}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--keep", action="store_true", help="keep the scratch home")
    p.add_argument("--built", action="store_true", help="frontend/web/dist is already built (just e2e builds it first)")
    p.add_argument("playwright", nargs="*", help="arguments for playwright test (after --)")
    a = p.parse_args()
    machine_lock(" ".join(["just e2e-web"] + sys.argv[1:]))
    lower_priority()
    server_bin = build(a.built)
    tmp = scratch("janus-web-e2e-")
    report = os.path.join(tmp, "report")
    home = os.path.join(tmp, "home")
    os.makedirs(report)
    os.makedirs(home)
    say(f"临时目录：{tmp}")
    stand_in_runtimes(home, sys.executable)
    registry = Registry()
    env = {"JANUS_NODE": real_node(), "npm_config_registry": registry.url}
    server = Server(server_bin, home, os.path.join(report, "janus.log"), env=env)
    ctx = Ctx(tmp=tmp, home=home, addr=ADDR, server=server, report=report, python=sys.executable)
    t0 = time.time()
    code = 1
    try:
        meta = server.start()
        say(f"服务 {meta.get('version')} 在 {ADDR}")
        data = prepare(ctx)
        say(f"准备好的数据：{data}")
        env = dict(os.environ, JANUS_WEB_URL=f"http://{ADDR}", JANUS_WEB_DATA=json.dumps(data), JANUS_WEB_REPORT=report,
                   JANUS_WEB_TOKEN=local_token(home))
        code = subprocess.run(["npx", "--no-install", "playwright", "test", "-c", "e2e/playwright.config.ts", *a.playwright], cwd=WEB, env=env).returncode
    except Failure as e:
        say(f"✗ 无法开始：{e}")
    finally:
        server.stop()
        registry.close()
    shots = os.path.join(report, "shots")
    say(f"\nWeb 端到端测试：{'通过' if code == 0 else '没通过'}，用时 {time.time() - t0:.0f} 秒")
    say(f"报告：{os.path.join(report, 'playwright')}（npx playwright show-report 打开）")
    say(f"截图：{shots}（桌面和手机宽度，看一遍新功能涉及的页面）")
    if not a.keep and code == 0:
        shutil.rmtree(home, ignore_errors=True)
    sys.exit(code)


if __name__ == "__main__":
    main()
