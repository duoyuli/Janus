#!/usr/bin/env python3
"""The test of what Janus serves to the browser on this Mac: a published Artifact in Janus's frame.

Starts the server on a scratch Janus home at a free port of 127.0.0.1 with the stand-in agents,
makes a chat that published a page and a run delivered with issues not resolved, then runs the Playwright tests beside this script against it.
This happens in a virtual machine (backend/e2e/vm.py), where this script runs again on what was
built here, with the Chrome the machine has; `--this-mac` keeps it here, with the Chrome installed on
this Mac. Playwright downloads no browser. Its packages are installed here (`node_modules`, not in the
repository) when missing or not what the lock file says, and copied into the machine.

Usage: backend/e2e/browser/browser.py [--keep] [--this-mac] [-- playwright arguments …]
"""

import argparse
import contextlib
import json
import os
import shutil
import subprocess
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))

from lib import (ADDR, SERVER_BUILT, Ctx, Failure, Registry, Server, build_server, local_token, lower_priority, machine_lock, real_node, say,  # noqa: E402
                 scratch, server_files, stand_in_runtimes, subtask)
import vm  # noqa: E402

# The browser the tests drive, when it is not the Chrome installed on the machine (playwright.config.ts).
CHROME = "JANUS_BROWSER_CHROME"


def install():
    """Playwright and TypeScript as the lock file names them, without their install scripts."""
    lock, installed = os.path.join(HERE, "package-lock.json"), os.path.join(HERE, "node_modules", ".package-lock.json")
    if os.path.isfile(installed) and os.path.getmtime(installed) >= os.path.getmtime(lock):
        return
    subprocess.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"], cwd=HERE, check=True)


def prepare(ctx):
    """A chat whose agent published a page: Chrome opens its frame, comments on it and fills its form. Another whose
    agent answers the comments on the page, one that publishes the pages a test writes, others whose agent publishes new versions while the page is open, in English
    too, and one looked at on another device. And a run delivered with an issue not resolved and a subtask that failed, which Janus lists on a page of its own."""
    pages = ctx.team("artifact", members=("m1",))
    member = pages.member("m1")

    def publishing(lang):
        """A chat in `lang` whose agent has published a first version, and that artifact."""
        ctx.api("PUT", "/api/language", {"language": lang})
        chat = ctx.open_chat(member)
        chat.act("message", member="lead", text="[artifact] 做一份季度报告")
        return {"chat": chat.id, "artifact": chat.wait_event("artifact.published")["data"]["artifact"]}
    english, versions, devices, answers, pages_of, comments = (publishing(lang) for lang in ("en", "zh", "zh", "zh", "zh", "zh"))
    team = ctx.team("unresolved", members=("m1", "m2"), script={
        "T1": ["write:notes.md"], "T2": ["fail", "work-fail"], "C1": ["find"], "C2": ["still"], "lead-told": ["decline:I1"]})
    run = team.run("写一份笔记")
    run.orchestrate(subtask("T1", team.member("m1")), subtask("T2", team.member("m2")))
    run.read_board(lambda b: "[完成] T1" in b and "[失败] T2" in b)
    run.finish("## 结论\n笔记写好了")
    page = ctx.api("GET", f"{ctx.at(run.id)}/view?lang=zh")["page"]["issuesPage"]
    return {"comments": comments, "answers": answers, "versions": versions, "english": english, "devices": devices, "pages": pages_of,
            "fake": pages.fake.dir, "run": run.id, "issues": page["artifact"]}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--keep", action="store_true", help="keep the scratch home")
    p.add_argument("--this-mac", action="store_true", help="run on this Mac, with the Chrome installed on it, instead of in the virtual machine")
    p.add_argument("playwright", nargs="*", help="arguments for playwright test (after --)")
    a = p.parse_args()
    if vm.GUEST in os.environ:
        sys.exit(test(a, build_server(), scratch("janus-browser-e2e-")))
    machine_lock(" ".join(["just e2e-browser"] + sys.argv[1:]))
    lower_priority()
    # The machine starts while the rest is made ready.
    with contextlib.nullcontext() if a.this_mac else vm.machine() as machine:
        install()
        subprocess.run(["npm", "run", "-s", "check"], cwd=HERE, check=True)
        say("构建服务（cargo build）…")
        server_bin = build_server()
        tmp = scratch("janus-browser-e2e-")
        say(f"临时目录：{tmp}")
        if a.this_mac:
            sys.exit(test(a, server_bin, tmp))
        machine.push("browser", {**server_files(server_bin), "repo/backend/e2e/browser/node_modules": os.path.join(HERE, "node_modules")})
        sys.exit(machine.run_test("browser", [f"{vm.CLT}/usr/bin/python3", "-I", "backend/e2e/browser/browser.py", *(["--keep"] if a.keep else []), "--", *a.playwright],
                                  {SERVER_BUILT: vm.guest_dir("browser", "bin", "janus"), CHROME: vm.CHROME_APP}, tmp))


def test(a, server_bin, tmp):
    """Run the tests on this machine, writing under `tmp`; the exit code."""
    report = os.path.join(tmp, "report")
    home = os.path.join(tmp, "home")
    os.makedirs(report)
    os.makedirs(home)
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
        env = dict(os.environ, JANUS_BROWSER_URL=f"http://{ADDR}", JANUS_BROWSER_DATA=json.dumps(data),
                   JANUS_BROWSER_REPORT=report, JANUS_BROWSER_TOKEN=local_token(home))
        code = subprocess.run([os.path.join(HERE, "node_modules", ".bin", "playwright"), "test", *a.playwright], cwd=HERE, env=env).returncode
    except Failure as e:
        say(f"✗ 无法开始：{e}")
    finally:
        server.stop()
        registry.close()
    say(f"\nArtifact 页面测试：{'通过' if code == 0 else '没通过'}，用时 {time.time() - t0:.0f} 秒")
    say(f"报告：{os.path.join(report, 'playwright')}（npx playwright show-report 打开）")
    say(f"截图：{os.path.join(report, 'shots')}")
    if not a.keep and code == 0:
        shutil.rmtree(home, ignore_errors=True)
    return code


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
