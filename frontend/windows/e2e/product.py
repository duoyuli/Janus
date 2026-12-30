#!/usr/bin/env python3
"""The Windows app end to end: the real service and app, with a scripted agent in place of the real ones. Each scenario
drives the app as the Mac app's do (`frontend/macos/e2e/app.py`, `backend/e2e/lib.py`), checks what the page says
against the service, and pictures it.

It opens windows: it runs on a machine nobody works on (GitHub's, or `just e2e-windows run`), not on a person's own.

Usage: python product.py [--out DIR] [--only NAME ...] [--again] [--list]
`JANUS_APP_BUILT` and `JANUS_SERVER_BUILT` name an app and a service already built.
"""
# @project-doc docs/operations/20261227-windows.md#app

import argparse
import concurrent.futures
import itertools
import json
import os
import shutil
import sys

# Imports must not leave __pycache__ in the checkout (AGENTS.md rule 9).
sys.dont_write_bytecode = True
if not hasattr(os, "getuid"):
    # lib.py names the Mac's lock files with it as it loads. That machine runs one test with windows at a time.
    os.getuid = lambda: 0
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
sys.path[:0] = [HERE, os.path.join(ROOT, "frontend", "macos", "e2e"), os.path.join(ROOT, "backend", "e2e")]

from app import build_app, run_scenario, write_report  # noqa: E402
from lib import build_server, say, scratch  # noqa: E402
from scenarios import SCENARIOS, Ctx  # noqa: E402


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", help="where the report and the pictures go (a new folder of the system's temporary one)")
    ap.add_argument("--only", nargs="+", choices=list(SCENARIOS), metavar="NAME")
    ap.add_argument("--beside", type=int, default=1, metavar="N", help="how many of those that share the desktop (`beside`) run at once; the others run alone after them")
    ap.add_argument("--again", action="store_true", help="run each that failed once more, alone: one that then passes counts as passed, and is written in flaky.json with what went wrong")
    ap.add_argument("--list", action="store_true")
    args = ap.parse_args()
    chosen = args.only or list(SCENARIOS)
    if args.list:
        for name in chosen:
            say(f"{name}: {SCENARIOS[name].__doc__}")
        return 0
    tmp = scratch("janus-windows-e2e-")
    out = os.path.abspath(args.out or os.path.join(tmp, "report"))
    os.makedirs(out, exist_ok=True)
    server, app = build_server(), build_app()

    def made(name):
        ctx = Ctx(server, app, os.path.join(tmp, name), os.path.join(out, "app"))
        ctx.beside = args.beside > 1 and SCENARIOS[name].beside
        return ctx

    def one(name, ctx=None, out=out):
        ctx = ctx or made(name)
        try:
            result = run_scenario(SCENARIOS[name], ctx, name)
        finally:
            # One that ended before it had a window keeps nobody waiting for it.
            ctx.opened.set()
            ctx.close()
        # What ended the app or kept a part of it from being drawn: a scenario may not have looked there.
        noted = os.path.join(ctx.logs, "app-errors.log")
        if os.path.exists(noted):
            with open(noted, encoding="utf-8") as f:
                result(False, f"应用记下了错误：{f.read()[:2000]}")
        if not result.passed:
            # What the app and the service said, beside the pictures.
            shutil.copytree(ctx.logs, os.path.join(out, "logs", name), dirs_exist_ok=True)
        return name, result

    # The sharing ones first: a window that opens comes in front of the one a key is meant for.
    sharing = [name for name in chosen if args.beside > 1 and SCENARIOS[name].beside]
    menus = [name for name in sharing if SCENARIOS[name].menus]
    with concurrent.futures.ThreadPoolExecutor(args.beside) as pool:
        done = dict(pool.map(one, (name for name in sharing if name not in menus)))
        for at_once in itertools.batched(menus, args.beside):
            ctxs = [made(name) for name in at_once]
            for ctx in ctxs:
                ctx.among = [each.opened for each in ctxs]
            done |= dict(pool.map(one, at_once, ctxs))
    done |= dict(map(one, (name for name in chosen if name not in done)))
    flaky = {}
    for name in [name for name in chosen if args.again and not done[name].passed]:
        say(f"再跑一次，单独跑：{name}")
        # Beside the first, whose pictures and logs tell what went wrong.
        again = os.path.join(out, "again")
        _, result = one(name, Ctx(server, app, os.path.join(tmp, "again", name), os.path.join(again, "app")), again)
        if result.passed:
            first = done[name]
            flaky[name] = [what for ok, what in first.items if not ok] + ([first.error.splitlines()[0]] if first.error else [])
        done[name] = result
    if args.again:
        with open(os.path.join(out, "flaky.json"), "w", encoding="utf-8") as f:
            json.dump(flaky, f, ensure_ascii=False, indent=1)
    results = [done[name] for name in chosen]
    write_report(os.path.join(out, "report.md"), "Windows 应用端到端测试", results, [f"- 偶发，第一次没过、单独再跑才过：{name}：{'；'.join(wrong)}" for name, wrong in flaky.items()])
    failed = [r.name for r in results if not r.passed]
    say(f"{len(results) - len(failed)}/{len(results)} 个场景通过" + (f"，没通过：{'、'.join(failed)}" if failed else "") + f"；报告在 {out}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
