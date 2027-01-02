#!/usr/bin/env python3
"""A stand-in for janus-apple (frontend/macos/Sources/JanusApple/main.swift), for the tests.

Run as `fake_apple.py <data.json> <calendar|reminders|notes> <allow|read> ...`: it answers from
<data.json> what Calendar, Reminders and Notes would, and what macOS would say to asking
(`"allowed": false` under an app: macOS refused). Every call is appended to <data.json>.log, so a
test can tell when macOS was asked and what was read. Exit codes as janus-apple's: 0, 3 refused,
1 anything else.
"""
import json
import sys


def say(obj, code=0):
    print(json.dumps(obj, ensure_ascii=False))
    sys.exit(code)


def main():
    data_path, kind, verb, *rest = sys.argv[1:]
    with open(data_path + ".log", "a", encoding="utf-8") as log:
        log.write(" ".join([kind, verb, *rest]) + "\n")
    with open(data_path, encoding="utf-8") as f:
        app = json.load(f).get(kind, {})
    allowed = app.get("allowed", True)
    if verb == "allow":
        say({"allowed": True}) if allowed else say({"denied": True}, 3)
    if verb != "read":
        say({"error": f"不认识：{kind} {verb}"}, 1)
    if not allowed:
        say({"denied": True}, 3)
    if kind == "calendar":
        lo, hi = map(int, rest)
        say({"events": [e for e in app.get("events", []) if e["start"] < hi and (e.get("end") or e["start"]) >= lo]})
    if kind == "reminders":
        since = int(rest[0])
        rs = app.get("reminders", [])
        say({"reminders": [r for r in rs if not r["completed"] or (r.get("completedAt") or 0) >= since]})
    if kind == "notes":
        since, most = map(int, rest)
        fresh = sorted((n for n in app.get("notes", []) if n["modified"] >= since), key=lambda n: -n["modified"])
        say({"notes": fresh[:most]})
    say({"error": f"不认识：{kind}"}, 1)


if __name__ == "__main__":
    main()
