#!/usr/bin/env python3
"""The orchestrator's tests on Windows, against the list of those that do not pass there yet
(`known_failures.toml`): the run is red when a test off the list fails, when one on it passes, and when a name
on it is no test. So the list is what is left to do, and it only gets shorter.

A test for macOS alone is left out where it is written (`#[cfg(target_os = "macos")]`) and is not on the list.

First every test off the list runs, a program's own tests side by side as `cargo test` has them. Then each
one on the list runs in a process of its own, with a time limit: some of them hang, and none may
hold up or fail another.

Usage: python tests.py [--build | --built] [--prepare-python] [--without PROGRAM] [--part K/N] [--list FILE]
`--build` builds the test programs and writes down which they are (`backend/target/tests.json`); `--built`
runs those instead of building, on this machine or on one with the repository in the same folder.
"""
# @project-doc docs/operations/20261227-windows.md#known_failures

import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import tomllib
from dataclasses import asdict, dataclass

HERE = os.path.dirname(os.path.abspath(__file__))
BACKEND = os.path.dirname(os.path.dirname(HERE))
KNOWN = os.path.join(HERE, "known_failures.toml")
BUILT = os.path.join(BACKEND, "target", "tests.json")

# How long a test program may go on without a test ending, and a test on the list by itself.
STUCK_AFTER = 180
ALONE = 60
# How many tests run at once: most wait for a stand-in, so it is more than the machine has processors. Those
# on the list mostly wait for what does not come.
AT_ONCE = 8
LISTED_AT_ONCE = 16
# Windows takes 32767 characters in a command line.
COMMAND_LINE = 30000
# A test on the list counts as fixed when it passes this often in a row: some fail only now and then.
FIXED = 3


@dataclass
class Program:
    """A test program: its name (`janus_base`), where it is and the folder of its package."""
    name: str
    exe: str
    cwd: str


@dataclass
class Group:
    """Tests that fail for one reason, `program::test` each."""
    name: str
    why: str
    tests: list


def read_known(text):
    """The groups of the list, and what is wrong with it."""
    groups = [Group(g["name"], g["why"], g["tests"]) for g in tomllib.loads(text).get("group", [])]
    seen, wrong = set(), []
    for g in groups:
        if g.tests != sorted(g.tests):
            wrong.append(f"「{g.name}」里的测试要按字母顺序排")
        for t in g.tests:
            if t in seen:
                wrong.append(f"{t} 列了两次")
            seen.add(t)
    return groups, wrong


def share(tests, part):
    """The tests of part `K/N` (none: all of them): every Nth, so that the long ones, which stand together,
    are spread over the parts. Every test is in one part."""
    if not part:
        return set(tests)
    k, n = map(int, part.split("/"))
    if not 1 <= k <= n:
        raise ValueError(f"no part {part}")
    return set(sorted(tests)[k - 1::n])


def batches(names, room):
    """`names` in groups whose names fit in `room` characters of a command line."""
    out, used = [], room
    for name in names:
        if used + len(name) + 1 > room:
            out.append([])
            used = 0
        out[-1].append(name)
        used += len(name) + 1
    return out


def read_results(text):
    """What a test program printed: which tests passed, and what each that failed said."""
    passed = set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. .*?ok$", text, re.M))
    said = dict(re.findall(r"^---- (\S+) stdout ----\n(.*?)(?=^---- |^failures:$|\Z)", text, re.M | re.S))
    failed = set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. .*?FAILED$", text, re.M)) | set(said)
    return passed - failed, {t: said.get(t, "").strip() for t in failed}


def judge(failed, known, still, tests):
    """What makes the run red: the `failed` tests off the list, those of `known` that are not `still`
    failing, and the names of `known` that are none of `tests`."""
    return {
        "没在清单里的测试失败了：修好它，或者查明原因后写进清单": sorted(failed),
        "清单里的测试已经通过：从清单里去掉": sorted(t for t in known if t in tests and t not in still),
        "清单里的名字对不上任何测试：改名或删掉的，跟着改清单": sorted(t for t in known if t not in tests),
    }


# ---- running them


def build():
    """Build every test program, as `cargo test` does; which they are, also written to `BUILT`."""
    began = time.monotonic()
    cmd = ["cargo", "test", "--locked", "--no-run", "--message-format=json-render-diagnostics"]
    out = subprocess.run(cmd, cwd=BACKEND, stdout=subprocess.PIPE, check=True).stdout
    programs = []
    for line in out.decode("utf-8").splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
            programs.append(Program(m["target"]["name"], m["executable"], os.path.dirname(m["manifest_path"])))
    with open(BUILT, "w", encoding="utf-8") as f:
        json.dump([asdict(p) for p in programs], f)
    print(f"编译用了 {time.monotonic() - began:.0f} 秒", flush=True)
    return programs


def built():
    """The test programs `build` wrote down."""
    with open(BUILT, encoding="utf-8") as f:
        return [Program(**p) for p in json.load(f)]


def tests_of(p):
    """The tests of a program but those run by hand (`#[ignore]`)."""
    def listed(*more):
        out = subprocess.run([p.exe, "--list", "--format", "terse", *more], cwd=p.cwd, stdout=subprocess.PIPE, check=True)
        return [line.removesuffix(": test") for line in out.stdout.decode("utf-8").splitlines() if line.endswith(": test")]
    by_hand = set(listed("--ignored"))
    return [t for t in listed() if t not in by_hand]


def run(p, names, stuck_after, threads):
    """Run the tests `names` of a program, `threads` at once: what passed, what failed with what it said. The program is ended,
    with what it started, once no test ends for `stuck_after` seconds; what had not ended then failed."""
    cmd = [p.exe, "--exact", f"--test-threads={threads}", *names]
    child = subprocess.Popen(cmd, cwd=p.cwd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    lines, last = [], [time.monotonic()]

    def read():
        for line in child.stdout:
            text = line.decode("utf-8", "replace").replace("\r\n", "\n")
            lines.append(text)
            if text.startswith("test ") and " ... " in text:
                last[0] = time.monotonic()

    reading = threading.Thread(target=read, daemon=True)
    reading.start()
    stuck = False
    while child.poll() is None:
        time.sleep(0.05)
        if time.monotonic() - last[0] > stuck_after:
            stuck = True
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(child.pid)], capture_output=True)
            child.wait()
    # Not to its end: what a test left running may hold the pipe open, and has nothing more to say.
    reading.join(timeout=5)
    passed, failed = read_results("".join(list(lines)))
    how = f"{stuck_after} 秒没有结束" if stuck else f"测试程序中途退出（{child.returncode}）"
    for t in names:
        if t not in passed and t not in failed:
            failed[t] = how
    return passed, failed


def prepare_python():
    """Make this machine's Python run the stand-ins: started as `python3`, and as `python/sitecustomize.py` says.
    It changes that Python for good, so only a machine that is thrown away does it."""
    import site
    folder = os.path.dirname(sys.executable)
    if not os.path.exists(os.path.join(folder, "python3.exe")):
        shutil.copy(sys.executable, os.path.join(folder, "python3.exe"))
    for name in ("sitecustomize.py", "fcntl.py"):
        shutil.copy(os.path.join(HERE, "python", name), site.getsitepackages()[-1])


def whole(said):
    """All a test off the list said: one that fails now and then may not fail again to be looked at."""
    lines = said.splitlines()
    cut = lines if len(lines) <= 400 else lines[:200] + [f"（省略 {len(lines) - 400} 行）"] + lines[-200:]
    return "\n".join("    " + line[:600] for line in cut) or "    （没有留下原因）"


def short(said):
    """Why a test failed, of what it said: its panic and what follows, with the failures of the tests it ran."""
    kept = [line for line in said.splitlines() if line.strip() and not line.startswith("note: ")]
    why = max((i for i, line in enumerate(kept) if " panicked at " in line), default=0)
    ran = [at for i, line in enumerate(kept) if line.lstrip().startswith("not ok ") for at in kept[i:i + 12]]
    return "\n".join("    " + line[:600] for line in kept[why:why + 12] + ran) or "    （没有留下原因）"


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    how = ap.add_mutually_exclusive_group()
    how.add_argument("--build", action="store_true", help="build the test programs and run none")
    how.add_argument("--built", action="store_true", help="run the test programs built before")
    ap.add_argument("--prepare-python", action="store_true", help="first make this machine's Python run the stand-ins")
    ap.add_argument("--only-prepare-python", action="store_true", help="that alone, and no test")
    ap.add_argument("--without", action="append", default=[], metavar="PROGRAM", help="leave out this test program, which runs elsewhere")
    ap.add_argument("--part", metavar="K/N", help="check the Kth of N equal parts of the tests alone")
    ap.add_argument("--list", default=KNOWN, help="the list of what does not pass yet")
    args = ap.parse_args()
    if args.build:
        build()
        return 0
    if args.prepare_python or args.only_prepare_python:
        prepare_python()
    if args.only_prepare_python:
        return 0
    os.environ["PATH"] = os.path.dirname(sys.executable) + os.pathsep + os.environ["PATH"]
    with open(args.list, encoding="utf-8") as f:
        groups, wrong = read_known(f.read())

    programs = built() if args.built else build()
    if absent := set(args.without) - {p.name for p in programs}:
        raise SystemExit(f"没有这个测试程序：{'、'.join(sorted(absent))}")
    programs = [p for p in programs if p.name not in args.without]
    where = {f"{p.name}::{t}": (p, t) for p in programs for t in tests_of(p)}
    listed = {t for g in groups for t in g.tests}
    # The two shared out apart: those on the list take longest. A name of no test is every part's to say.
    here = share(where.keys() - listed, args.part) | share(where.keys() & listed, args.part)
    known = {t for t in listed if t in here or t not in where}
    for g in groups:
        g.tests = [t for t in g.tests if t in known]
    groups = [g for g in groups if g.tests]
    began = time.monotonic()
    passed, failed = set(), {}

    def batch(p, names):
        ok, bad = run(p, names, STUCK_AFTER, AT_ONCE // 2)
        return {f"{p.name}::{t}" for t in ok}, {f"{p.name}::{t}": why for t, why in bad.items()}

    todo = [(p, names) for p in programs
            for names in batches([t for full, (q, t) in where.items() if q is p and full in here - known], COMMAND_LINE)]
    # The largest first, so that none is left to run alone at the end.
    todo.sort(key=lambda b: -len(b[1]))
    # Two programs side by side, so that a long one does not hold up the short.
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        for ok, bad in pool.map(lambda b: batch(*b), todo):
            passed |= ok
            failed |= bad
    print(f"没在清单里的：通过 {len(passed)}，失败 {len(failed)}，用了 {time.monotonic() - began:.0f} 秒", flush=True)

    began = time.monotonic()

    def still_fails(full):
        p, t = where[full]
        for _ in range(FIXED):
            _, bad = run(p, [t], ALONE, 1)
            if bad:
                return full, bad[t]
        return full, None

    with concurrent.futures.ThreadPoolExecutor(LISTED_AT_ONCE) as pool:
        alone = dict(pool.map(still_fails, sorted(t for t in known if t in where)))
    still = {t: why for t, why in alone.items() if why is not None}
    print(f"清单里的：还过不了 {len(still)}，已经通过 {len(alone) - len(still)}，用了 {time.monotonic() - began:.0f} 秒", flush=True)

    for g in groups:
        print(f"\n::group::还过不了：{g.name}（{len(g.tests)}）")
        print(g.why)
        for t in g.tests:
            print(f"  {t}\n{short(still.get(t, '通过了，或者没有这个测试'))}")
        print("::endgroup::")
    red = {what: names for what, names in judge(failed, known, still, where).items() if names}
    if wrong:
        red["清单写得不对"] = wrong
    for what, names in red.items():
        print(f"\n✗ {what}")
        for t in names:
            print(f"  {t}" + (f"\n{whole(failed[t])}" if t in failed else ""))
    summary = [f"通过 {len(passed)}，还过不了 {len(still)}", "", "| 还过不了的原因 | 测试 |", "| --- | --- |",
               *(f"| {g.name} | {len(g.tests)} |" for g in groups)]
    for what, names in red.items():
        summary += ["", f"**{what}**", "", *(f"- `{t}`" for t in names)]
    print("\n" + summary[0])
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("\n".join(summary) + "\n")
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main())
