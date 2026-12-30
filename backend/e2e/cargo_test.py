#!/usr/bin/env python3
"""`just test`: the orchestrator's tests.

A full `cargo test` uses every core for minutes; several worktrees running it at once kept the
machine at a load of 20 to 40 and end-to-end scenarios timed out. So a full run waits for any
other full run on this machine (`lib.TEST_LOCK`, its own lock: see there why not the e2e one).
A narrowed run (`narrowed`) is a part of the tests
and does not wait.

`--changed` tests the packages the work touched and those that use them directly (`plan`): the files
changed in the working tree and the index against HEAD, new files, and the files the branch's commits
changed since it left origin/main. A file no single package owns (the workspace's manifest and lock,
the test data every package reads) makes it the full run, and so does a package most others use.

Usage: just test [--changed] [cargo test arguments …]
"""

import json
import os
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from lib import ROOT, TEST_LOCK, TEST_LOCK_HELD, machine_lock, say  # noqa: E402

BACKEND = os.path.join(ROOT, "backend")
# Files under backend/ that are not an input of `cargo test`: the scripts of the end-to-end tests.
NOT_CARGO = ("backend/e2e/",)
# `cargo test` options that take a value, given as the next argument unless joined to it.
VALUE_OPTIONS = {"-p", "--package", "--exclude", "-j", "--jobs", "-F", "--features", "--target", "--target-dir",
                 "--manifest-path", "--profile", "--test", "--bin", "--example", "--bench", "--color",
                 "--message-format", "--config", "-Z", "--lockfile-path"}
# The options of the test harness (after `--`) that take a value.
HARNESS_VALUE_OPTIONS = {"--test-threads", "--skip", "--logfile", "--format", "--color", "-Z", "--shuffle-seed"}
# Options naming the tests to build and run: a package, or a test target by name.
PICKING_OPTIONS = {"-p", "--package", "--test", "--bin", "--example", "--bench"}


def _option(arg, value_options):
    """The option `arg` is (`--jobs` of `--jobs=4`, `-p` of `-pjanus`) when it is one of
    `value_options`, and whether its value is joined to it (else it is the next argument)."""
    if arg.startswith("--"):
        name, eq, _ = arg.partition("=")
        return (name, bool(eq)) if name in value_options else (None, False)
    if arg[:2] in value_options:
        return arg[:2], len(arg) > 2
    return None, False


def narrowed(args):
    """Whether `args` run a part of the tests: some packages (`-p`, unless `--workspace` asks for all
    of them), a test target by name (`--test architecture`), or the tests whose names match a filter
    (`wiki`, also after `--`). Anything else is the full run."""
    packages = whole = by_name = False
    harness = False
    i = 0
    while i < len(args):
        arg = args[i]
        if not harness and arg == "--":
            harness = True
        elif not arg.startswith("-"):
            by_name = True
        elif harness:
            name, joined = _option(arg, HARNESS_VALUE_OPTIONS)
            i += bool(name and not joined)
        elif arg in ("--workspace", "--all"):
            whole = True
        else:
            name, joined = _option(arg, VALUE_OPTIONS)
            if name in ("-p", "--package"):
                packages = True
            elif name in PICKING_OPTIONS:
                by_name = True
            i += bool(name and not joined)
        i += 1
    return by_name or (packages and not whole)


def plan(files, packages, uses):
    """What `--changed` runs for the changed `files` (paths from the repository's root): `("none",
    None)` when no file is an input of `cargo test`, `("packages", changed, users)` when each one belongs
    to a package, else `("full", reason)`. `uses` are the packages each package names among its
    dependencies: who uses a changed one is tested with it. `packages` maps each package's name to its directory from the
    repository's root (`backend` for the composition root `janus`, whose own code is `backend/src/`)."""
    own = {}
    for name, folder in packages.items():
        own[folder + ("/src/" if folder == "backend" else "/")] = name
    picked, strays = set(), []
    for path in files:
        if not path.startswith("backend/") or path.startswith(NOT_CARGO):
            continue
        folder = max((f for f in own if path.startswith(f)), key=len, default=None)
        if folder:
            picked.add(own[folder])
        else:
            strays.append(path)
    if strays:
        more = f" 等 {len(strays)} 个文件" if len(strays) > 1 else ""
        return "full", f"{strays[0]}{more}不属于某一个包，每个包的测试都可能受影响"
    if not picked:
        return "none", None
    users = {name for name, used in uses.items() if picked & set(used)} - picked
    # That many build and run as long as all, and are to wait for another full run as all do.
    if len(picked | users) * 2 > len(packages):
        return "full", f"{'、'.join(sorted(picked))} 连同直接用到它的包超过一半"
    return "packages", sorted(picked), sorted(users)


def _git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)


def changed_files():
    """The files the work changed: in the working tree and the index against HEAD, new files not
    ignored, and in the commits since the branch left origin/main (none when there is no origin/main)."""
    lists = [_git("diff", "--name-only", "HEAD"), _git("ls-files", "--others", "--exclude-standard")]
    base = _git("merge-base", "HEAD", "origin/main")
    if base.returncode == 0:
        lists.append(_git("diff", "--name-only", base.stdout.strip(), "HEAD"))
    for listed in lists:
        if listed.returncode != 0:
            sys.exit(f"git 没能列出改动的文件：{listed.stderr.strip()}")
    return sorted({line for listed in lists for line in listed.stdout.splitlines() if line})


def workspace_packages():
    """Each package of the workspace by name, with its directory from the repository's root, and with
    the packages it depends on, as its manifest says (`cargo metadata`), not guessed from the
    directory's name."""
    meta = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"], cwd=BACKEND,
                          capture_output=True, text=True, check=True)
    root = os.path.realpath(ROOT)
    found = json.loads(meta.stdout)["packages"]
    names = {p["name"] for p in found}
    return ({p["name"]: os.path.relpath(os.path.dirname(os.path.realpath(p["manifest_path"])), root) for p in found},
            {p["name"]: sorted({d["name"] for d in p["dependencies"]} & names) for p in found})


def _cut(args):
    """Where the arguments for the test harness start (`--`), else the end."""
    return args.index("--") if "--" in args else len(args)


def changed_args(args):
    """The `cargo test` arguments for `--changed` with the other `args`, or None when nothing is to run."""
    cut = _cut(args)
    if any(a in ("--workspace", "--all") or _option(a, VALUE_OPTIONS)[0] in ("-p", "--package") for a in args[:cut]):
        sys.exit("--changed 自己选包，不和 -p、--workspace 一起用")
    what, detail, *users = plan(changed_files(), *workspace_packages())
    if what == "none":
        say("没有改到后端的包，不跑测试")
        return None
    if what == "full":
        say(f"退回完整的后端测试：{detail}")
        return args
    say(f"跑改到的包的测试：{'、'.join(detail)}" + (f"；和直接用到它们的包：{'、'.join(users[0])}" if users[0] else ""))
    picks = [arg for name in detail + users[0] for arg in ("-p", name)]
    return args[:cut] + picks + args[cut:]


def main():
    args = sys.argv[1:]
    cut = _cut(args)
    if "--changed" in args[:cut]:
        args = changed_args([a for a in args[:cut] if a != "--changed"] + args[cut:])
        if args is None:
            return
    if not narrowed(args):
        machine_lock(" ".join(["just test"] + args), TEST_LOCK, TEST_LOCK_HELD, "完整的后端测试")
    sys.exit(subprocess.run(["cargo", "test", "--locked", *args], cwd=BACKEND).returncode)


if __name__ == "__main__":
    main()
