# @project-doc docs/operations/20261223-e2e_vm.md#real_runtimes
"""Codex, Claude Code and Pi for the `--real` scenarios: the versions the Janus of this Mac has installed, so that
no test downloads hundreds of megabytes the Mac already has.

`take` copies them once per run and only reads `INSTALLED`: nothing else in the person's Janus home is looked at,
and nothing there is written. The copy goes into the virtual machine; `put` gives each scenario's Janus home its own.
One that is missing here, or has only some of its files, Janus installs from npm as for anyone."""

import glob
import json
import os
import platform
import shutil
import subprocess

from lib import FIXED_RUNTIMES, RUNTIME_PACKAGES, Failure, say

INSTALLED = "~/.janus/cache/runtimes"
# Set in the virtual machine: the copy that was brought in.
BROUGHT = "JANUS_E2E_RUNTIMES"
# In the copy: {kind: {"version": …} or {"missing": why}}.
LIST = "runtimes.json"
NAMES = {"codex": "Codex", "claude": "Claude Code", "pi": "Pi"}
_ARCH = {"x86_64": "x64"}.get(platform.machine(), platform.machine())
# What a version must hold besides the package Janus starts: the agent's own program. npm leaves the one for this
# platform out without a word when its download fails.
PROGRAMS = {"codex": f"node_modules/@openai/codex-darwin-{_ARCH}/vendor/*/bin/codex",
            "claude": f"node_modules/@anthropic-ai/claude-agent-sdk-darwin-{_ARCH}/claude",
            "pi": "node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js"}


def take(kinds, into, source=INSTALLED):
    """Copy the installed version of each of `kinds` into the new folder `into`, and say there which were."""
    os.makedirs(into)
    found = {}
    for kind in sorted(kinds):
        try:
            found[kind] = {"version": _take(kind, os.path.join(os.path.expanduser(source), kind), os.path.join(into, kind))}
        except Failure as e:
            shutil.rmtree(os.path.join(into, kind), ignore_errors=True)
            found[kind] = {"missing": str(e)}
        say(f"{NAMES[kind]} 的运行组件：{told(found[kind])}")
    with open(os.path.join(into, LIST), "w", encoding="utf-8") as f:
        json.dump(found, f, ensure_ascii=False)
    return into


def _take(kind, here, into):
    # Its Janus may put another version in place meanwhile: then once more, from that one.
    for _ in range(3):
        before = _current(here)
        if not before:
            raise Failure("本机的 Janus 没有装")
        version = os.path.basename(before[0])
        shutil.rmtree(into, ignore_errors=True)
        os.makedirs(into)
        copied = _clone(before[0], into)
        if copied and _current(here) == before:
            _whole(kind, version, os.path.join(into, version))
            return version
    raise Failure("本机的 Janus 正在更新它，没能完整复制")


def _current(here):
    """The version folder `current` leads to, and which folder that is: a reinstall puts another in its place."""
    path = os.path.realpath(os.path.join(here, "current"))
    try:
        return (path, os.stat(path).st_ino) if os.path.isdir(path) and os.path.dirname(path) == os.path.realpath(here) else None
    except FileNotFoundError:
        return None


def _whole(kind, version, folder):
    """Fail unless Janus can start this version as it is."""
    package, fixed = FIXED_RUNTIMES.get(kind) or (RUNTIME_PACKAGES[kind], version)
    if version != fixed:
        raise Failure(f"本机的 Janus 装的是 {version}，这个版本的 Janus 只用 {fixed}")
    for needed in (".janus-runtime.json", f"node_modules/{package}/package.json", PROGRAMS[kind]):
        if not any(os.path.isfile(p) for p in glob.glob(os.path.join(glob.escape(folder), needed))):
            raise Failure(f"本机的 Janus 装的 {version} 不完整，缺 {needed}")


def _clone(folder, into):
    """Copy `folder` into the folder `into`; whether all of it was. `-c`: a clone, which takes neither time nor space on one volume."""
    return subprocess.run(["cp", "-cR", folder, into + "/"], capture_output=True).returncode == 0


def told(one):
    return f"用本机 Janus 装好的 {one['version']}" if "version" in one else f"由 Janus 从 npm 安装（{one['missing']}）"


def put(brought, home, kinds):
    """Give the Janus home `home` the real `kinds`, in place of the stand-ins: installed, or not there at all for
    Janus to install. {kind: what `take` says of it}"""
    with open(os.path.join(brought, LIST), encoding="utf-8") as f:
        found = json.load(f)
    for kind in kinds:
        there = os.path.join(home, "cache", "runtimes", kind)
        shutil.rmtree(there, ignore_errors=True)
        if "version" in found[kind]:
            os.makedirs(there)
            if not _clone(os.path.join(brought, kind, found[kind]["version"]), there):
                raise Failure(f"没能把 {NAMES[kind]} 的运行组件放进测试的 Janus home")
            os.symlink(found[kind]["version"], os.path.join(there, "current"))
    return {kind: found[kind] for kind in kinds}


def check(api, c, put_in):
    """What each of `put_in` (from `put`) runs on, once its agent is checked: a version brought along is the one
    in use, neither downloaded again nor updated."""
    current = {a["id"]: a["current"] for a in api("GET", "/api/runtimes")["runtimes"]}
    for kind, one in put_in.items():
        c(current[kind] == one.get("version", current[kind]) and current[kind],
          f"{NAMES[kind]} 的运行组件是 {current[kind]}，{told(one)}")
