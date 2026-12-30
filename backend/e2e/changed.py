#!/usr/bin/env python3
"""`just e2e-changed`: before a merge, the end-to-end tests of what a branch changed since it left origin/main, on both systems, and a record of them.

Chosen here, and not by whoever merges: a scenario whose own code changed; one that uses a helper of the scenarios that changed; and of each part of the
product with a changed file the few that stand for it (`AREAS` in release_scope.py). Nothing else is run: the fixed list is for after the merge.

The Windows part tests a commit, so all of it does: with something uncommitted nothing starts. The record says the commit, what was chosen and why, what ran
and how it ended; it is what the merge goes by.

Usage: just e2e-changed [--list] [--system mac|windows] [--since REF]     (--list: says what would run, starts nothing, uncommitted changes count too)
"""
# @project-doc docs/operations/20261229-release_scope.md#before_merge

import argparse
import ast
import json
import os
import re
import shlex
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "windows"), os.path.join(HERE, "..", "..", "frontend", "macos", "e2e")]

import release_scope as r  # noqa: E402
from app import read_report  # noqa: E402
from lib import clean_commit, lower_priority, machine_lock, scratch  # noqa: E402
from reports import flaky  # noqa: E402

BUILD = "swift build --package-path frontend/macos --build-tests"
# Nothing on GitHub compiles the Mac's app: its own files, and what the service answers, which its tests read.
BUILDS = r"^frontend/macos/(Sources|Tests|Package\.)|^backend/testdata/replies\.json$"
# Tests that are no scenario, by their own files.
OTHERS = (
    ("mac", r"^backend/e2e/upgrade\.py$|^backend/testdata/upgrade/", r.UPGRADE),
    ("mac", r"^backend/e2e/browser/", r.PAGES),
    ("windows", r"^frontend/windows/e2e/install\.py$", "install"),
    ("windows", r"^backend/e2e/windows/(agents|model_api)\.py$", "agents"),
    ("windows", r"^backend/e2e/windows/(start|other_account)\.py$", "scenarios:setup"),
)


@dataclass
class Chosen:
    """What runs on each system: scenarios by name, other commands, groups of the Windows tests; and why, line by line."""
    mac: set = field(default_factory=set)
    commands: list = field(default_factory=list)
    windows: set = field(default_factory=set)
    said: dict = field(default_factory=lambda: {"mac": [], "windows": []})
    unknown: list = field(default_factory=list)

    def add(self, system, why, names):
        if names:
            getattr(self, system).update(names)
            self.said[system].append(f"{why}：{'、'.join(sorted(n.partition(':')[2] or n for n in names))}")


def parts(text):
    """The names a file of scenarios defines at its top, each with its code, what of its own and of other files it uses, and the scenario it is, if one."""
    tree = ast.parse(text)
    brought = {}
    for node in tree.body:
        if isinstance(node, ast.ImportFrom) and node.module:
            brought.update({a.asname or a.name: (node.module.rpartition(".")[2] + ".py", a.name) for a in node.names})
    found = {}
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.ClassDef)):
            names = [node.name]
        elif isinstance(node, (ast.Assign, ast.AnnAssign)):
            names = [n.id for t in (node.targets if isinstance(node, ast.Assign) else [node.target]) for n in ast.walk(t) if isinstance(n, ast.Name)]
        else:
            continue
        used = {n.id for n in ast.walk(node) if isinstance(n, ast.Name)} - set(names)
        scenario = next(iter(r.decorated(ast.unparse(node))), (None,))[0] if isinstance(node, ast.FunctionDef) else None
        for name in names:
            found[name] = (ast.dump(node), {brought.get(u, (None, u)) for u in used}, scenario)
    return found


def touched(before, now):
    """Of the scenarios of a folder, `before` and `now` ({file: text}): those whose own code changed, and for each changed helper none of them uses, one that
    does. A changed file that shows neither gives its first scenario."""
    old = {file: parts(text) for file, text in before.items()}
    new = {file: parts(text) for file, text in now.items()}
    different = {(file, name) for file, names in new.items() for name, (code, _, _) in names.items() if code != old.get(file, {}).get(name, (None,))[0]}
    uses = {(file, name): {(f or file, n) for f, n in used} for file, names in new.items() for name, (_, used, _) in names.items()}

    def reached(at):
        seen, left = set(), [at]
        while left:
            one = left.pop()
            if one not in seen and one in uses:
                seen.add(one)
                left += uses[one]
        return seen
    every = {(file, name): scenario for file, names in new.items() for name, (_, _, scenario) in names.items() if scenario}
    own = {at for at in every if at in different}
    through = set()
    for helper in sorted(different - own):
        users = [at for at in every if helper in reached(at)]
        if users and not set(users) & (own | through):
            # One beside it before one elsewhere.
            through.add(min(users, key=lambda at: (at[0] != helper[0], list(every).index(at))))
    for file, text in now.items():
        said = [at for at in every if at[0] == file]
        if said and text != before.get(file) and not any(f == file for f, _ in different) and ast.dump(ast.parse(text)) != ast.dump(ast.parse(before.get(file, ""))):
            through.add(said[0])
    return {every[at] for at in own}, {every[at] for at in through}


def folder(repo, where, base=None):
    if base is None:
        return {at.name: at.read_text(encoding="utf-8") for at in sorted(Path(repo, where).glob("*.py"))}
    names = r.git(repo, "ls-tree", "--name-only", base, where + "/").split()
    return {os.path.basename(n): r.git(repo, "show", f"{base}:{n}") for n in names if n.endswith(".py")}


def few(of):
    return f"{of[0]}{f' 等 {len(of)} 个文件' if len(of) > 1 else ''}"


def choose(base, repo=r.ROOT):
    """What the files changed since `base` ask for, those not committed too."""
    files, chosen, found = r.changed(base, repo=repo), Chosen(), r.scenarios(repo=repo)
    for where, system in ((r.MAC, "mac"), (r.WINDOWS, "windows")):
        if not any(os.path.dirname(f) == where for f in files):
            continue
        for why, names in zip(("改了场景", "改了场景共用的代码"), touched(folder(repo, where, base), folder(repo, where))):
            chosen.add(system, why, names if system == "mac" else {f"window:{n}" for n in names})
    by_area = {}
    for f in files:
        at = r.DRIVING if re.search(r.DRIVING.paths, f) else r.area(f)
        if at:
            by_area.setdefault(at.name, (at, []))[1].append(f)
        elif not r.OUTSIDE.search(f):
            chosen.unknown.append(f)
    for at, of in by_area.values():
        ours, theirs = [f for f in of if f.startswith("frontend/macos/")], [f for f in of if f.startswith("frontend/windows/")]
        service = [f for f in of if f not in ours + theirs]
        if ours or service:
            chosen.add("mac", f"{at.name}（{few(service + ours)}）", set(at.mac))
        if service:
            for command in at.also:
                chosen.commands.append(command)
                chosen.said["mac"].append(f"{at.name}（{few(service)}）：{command}")
        if windows := {f"scenarios:{n}" for n in at.service if service} | {f"window:{n}" for n in at.window if theirs}:
            chosen.add("windows", f"{at.name}（{few(service + theirs)}）", windows)
    for system, paths, what in OTHERS:
        if of := [f for f in files if re.search(paths, f)]:
            if system == "windows":
                chosen.add(system, few(of), {what})
            elif what not in chosen.commands:
                chosen.commands.append(what)
                chosen.said[system].append(f"{few(of)}：{what}")
    if of := [f for f in files if re.search(BUILDS, f)]:
        chosen.commands.insert(0, BUILD)
        chosen.said["mac"].insert(0, f"编译应用和它的测试（{few(of)}）")
    # A changed scenario of what the app no longer has is none to run.
    chosen.mac &= found.mac.keys()
    return files, chosen


def told(base, files, chosen):
    lines = [f"和 {base[:10]} 比，改了 {len(files)} 个文件"]
    for system, title, n in (("mac", "Mac", len(chosen.mac)), ("windows", "Windows", len(chosen.windows))):
        lines += ["", f"{title}（{n} 个场景{'或组' if system == 'windows' else ''}）：", *(f"- {s}" for s in chosen.said[system] or ["没有要跑的"])]
    if chosen.unknown:
        lines += ["", f"⚠ 不知道属于哪一块、没有据此加场景的文件：{'、'.join(chosen.unknown)}。在 backend/e2e/release_scope.py 的 AREAS 里补上"]
    return "\n".join(lines)


def commands(chosen, commit, system, out):
    """What to run, in order: (title, command, its report when it leaves one)."""
    todo = []
    if system != "windows":
        todo += [(command, command, None) for command in dict.fromkeys(chosen.commands)]
        if chosen.mac:
            real = " --real" if any(n.startswith("real") for n in chosen.mac) else ""
            todo.append(("Mac 的场景", "just e2e-product" + real + "".join(f" --only {n}" for n in sorted(chosen.mac)), "mac"))
    if system != "mac" and chosen.windows:
        todo.append(("Windows 的场景", f"just e2e-windows run {commit}" + "".join(f" --only {n}" for n in sorted(chosen.windows)) + f" --out {shlex.quote(out)}", "windows"))
    return todo


def outcome(kind, log, out):
    """The scenarios a run reports: {name: passed}."""
    if kind == "mac":
        at = next((line.removeprefix("报告：") for line in reversed(log) if line.startswith("报告：")), None)
        try:
            return {one.name: one.passed for one in read_report(at)} if at else {}
        except (OSError, ValueError):
            return {}
    ended = {}
    for at in Path(out, "report").glob("**/report.json"):
        for one in json.loads(at.read_text(encoding="utf-8"))["scenarios"]:
            ended[one["name"]] = not one["error"] and all(check["ok"] for check in one["checks"])
    return ended


def main():
    ap = argparse.ArgumentParser(prog="just e2e-changed", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--system", choices=("mac", "windows"), help="one of them alone")
    ap.add_argument("--since", default="origin/main", metavar="REF")
    args = ap.parse_args()
    base = subprocess.run(["git", "-C", str(r.ROOT), "merge-base", "HEAD", args.since], capture_output=True, text=True)
    if base.returncode:
        raise SystemExit(f"找不到和 {args.since} 分开的地方：{base.stderr.strip()}")
    base = base.stdout.strip()
    files, chosen = choose(base)
    words = told(base, files, chosen)
    print(words, flush=True)
    if args.list:
        return 0
    commit = clean_commit()
    if not commit:
        raise SystemExit("有没提交的改动：先提交，记录才说得清测的是什么。只看要跑什么，加 --list")
    machine_lock(" ".join(["just e2e-changed"] + sys.argv[1:]))
    lower_priority()
    tmp = scratch("janus-e2e-changed-")
    lines, fine = [f"# 合并前的端到端测试：{commit}", "", words, "", "## 结果", ""], True
    todo = commands(chosen, commit, args.system, os.path.join(tmp, "windows"))
    for n, (title, command, kind) in enumerate(todo, 1):
        print(f"\n… {title}：{command}", flush=True)
        began, log = time.time(), os.path.join(tmp, f"{n}.log")
        with open(log, "w") as f:
            code = subprocess.run(command, shell=True, cwd=r.ROOT, stdout=f, stderr=subprocess.STDOUT).returncode
        with open(log, errors="replace") as f:
            said = f.read().splitlines()
        ended = outcome(kind, said, os.path.join(tmp, "windows")) if kind else {}
        fine &= code == 0
        line = f"- {'✓' if code == 0 else '✗'} {title}，{time.time() - began:.0f} 秒：`{command}`，日志 {log}"
        if ended:
            line += f"\n  - 通过 {sum(ended.values())} 个：{'、'.join(n for n, ok in ended.items() if ok)}"
            if bad := [n for n, ok in ended.items() if not ok]:
                line += f"\n  - 没通过：{'、'.join(bad)}"
        if kind == "windows" and (again := flaky(Path(tmp, "windows", "report", "window"))):
            line += f"\n  - 第一次没过、单独重跑才过：{'、'.join(again)}"
        lines.append(line)
        print(line + ("" if code == 0 else "\n" + "\n".join(said[-30:])), flush=True)
    if not todo:
        lines.append("- 没有要跑的")
    if args.system:
        lines.append(f"- 只跑了 {args.system}，另一个平台没有跑")
    if clean_commit() != commit:
        fine = False
        lines.append("- ✗ 测的时候工作区变过，这份记录不算数")
    lines += ["", f"结论：{'通过' if fine else '没有通过'}"]
    record = os.path.join(tmp, "record.md")
    Path(record).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"\n{lines[-1]}。记录：{record}")
    return 0 if fine else 1


if __name__ == "__main__":
    sys.exit(main())
