#!/usr/bin/env python3
"""`just release-windows TAG`: packs, tries and publishes the Windows part of a release from the maintainer's own Mac, for when GitHub's machines
do not. It does what release-windows.yml does, with the same scripts, and makes the same files; Windows is the machine of `just e2e-windows`.

    release_windows.py TAG [--dry-run | --packed] [--memory GB]     on the tagged commit, with nothing uncommitted

It packs in one Windows and tries what came out in others, each put back to how it was before: what is tried and published is what
was fetched to the Mac. The key updates are signed with never goes in there. It is used here, by the last step, and in no other.

--dry-run stops before publishing: it asks for no tag on GitHub, no mark and no secrets. --packed publishes what an earlier run packed and
tried, when only the end of it did not succeed: what is packed anew is never the same, and would not complete a release that is half out.

The key is windows-update.pem, and the secret Janus signs in to GitHub with is github-client-secret or JANUS_GITHUB_CLIENT_SECRET, both in
~/.config/janus/signing (JANUS_SIGNING_DIR for a test's own).
"""
# @project-doc docs/operations/20261229-release_local.md#release_windows

import argparse
import contextlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPTS = Path(__file__).resolve().parent
ROOT = SCRIPTS.parents[1]
sys.path[:0] = [str(SCRIPTS), str(ROOT / "frontend" / "windows" / "scripts"), str(ROOT / "backend" / "e2e" / "windows_vm"), str(ROOT / "backend" / "e2e")]
import janus_tests  # noqa: E402
import lib  # noqa: E402
import package as packing  # noqa: E402
import publish_release  # noqa: E402
import update_signing  # noqa: E402
import winvm  # noqa: E402
from janus_tests import OUT, PYTHON, REPO, Step, lasted  # noqa: E402

# The release after it, which the one that is tried updates to: later than any date.
NEXT = "2999.01.01"
KEYS, SECRET = f"{janus_tests.RUN}/keys", "github-client-secret"
WAIT_FOR_MAC = 180


def nobody_else(tag):
    """Stop while the workflow is at the same release: two that upload at once would leave the files of both."""
    said = json.loads(publish_release.gh("api", f"repos/{publish_release.REPO}/actions/workflows/release-windows.yml/runs?branch={tag}&per_page=100"))
    for run in said["workflow_runs"]:
        if run["status"] != "completed":
            raise SystemExit(f"GitHub 也在发 {tag} 的 Windows 版，不能两边一起传：等它结束，或先取消它（gh run cancel {run['id']}）")


# ---- In Windows ----

def package(version, *args):
    return [PYTHON, "frontend/windows/scripts/package.py", "--version", version, *args]


@contextlib.contextmanager
def windows(commit, memory, out):
    """A Windows with the commit in it, and nothing of what ran before. What the steps left goes into `out`."""
    out.mkdir()
    with janus_tests.machine(memory, "--force", "--reset", holder="Janus 的 Windows 发布"):
        janus_tests.put_checkout(commit)
        try:
            yield
        finally:
            janus_tests.collect(out)


def do(step, out):
    print(f"… {step.title}", flush=True)
    code, seconds = janus_tests.run_step(step)
    if code:
        raise SystemExit(f"✗ {step.title}：{lasted(seconds)}，退出码 {code}；日志在 {out / 'steps' / step.name}.log")
    print(f"✓ {step.title}：{lasted(seconds)}", flush=True)


def pack(commit, version, secret, before, memory, out, into):
    """The package for people, and the two to try updating with, as the workflow packs them: into `into`, as windows, trial and next."""
    trial = [*janus_tests.TOOLCHAIN, ([PYTHON, "frontend/windows/scripts/update_signing.py", "ready"], ""), ([PYTHON, "frontend/windows/scripts/update_signing.py", "trial", KEYS], ""),
             (package(version, "--trial", KEYS, "--out", "dist/trial"), ""), (package(NEXT, "--trial", KEYS, "--previous", "dist/trial", "--out", "dist/next"), "")]
    official = package(version, *(["--previous", "before"] if before else []))
    # Python in a new Windows does not know every certificate: that system fetches one when it first needs it, and Python does not ask it to.
    cache = ROOT / "dist" / "cache"
    packing.fetch_node(cache)
    packing.fetch_vpk(cache)
    with windows(commit, memory, out):
        winvm.powershell(winvm.USER, f"New-Item -ItemType Directory {REPO}/dist | Out-Null")
        winvm.scp(winvm.USER, cache, f"{REPO}/dist/cache")
        if before:
            winvm.scp(winvm.USER, before, f"{REPO}/before")
        do(Step("pack-trial", "打两个试更新的包", trial, limit=90 * 60), out)
        if secret:
            with tempfile.TemporaryDirectory(prefix="janus-given-") as tmp:
                with open(os.open(Path(tmp) / SECRET, os.O_WRONLY | os.O_CREAT, 0o600), "w", encoding="utf-8") as f:
                    f.write(secret)
                janus_tests.vm("give", f"{tmp}/{SECRET}")
            # Read where it is used: a step's own environment is written down, and comes back with the logs.
            official = ["powershell", "-NoProfile", "-Command", f"$env:JANUS_GITHUB_CLIENT_SECRET = [IO.File]::ReadAllText((Join-Path $HOME 'given/{SECRET}')); {' '.join(official)}; exit $LASTEXITCODE"]
        do(Step("pack", "打正式包", [(official, "")], limit=90 * 60), out)
        if secret:
            janus_tests.vm("take-back")
        for name in ("windows", "trial", "next"):
            winvm.copy(f"{winvm.USER}@127.0.0.1:{REPO}/dist/{name}", str(into / name))


def try_it(commit, version, name, memory, out, packed):
    """Install, open, update and uninstall the package `name`, on a Windows it was not packed on."""
    with windows(commit, memory, out):
        janus_tests.keep_dumps()
        for source, target in ((name, "package"), ("next", "next")):
            winvm.scp(winvm.USER, packed / source, f"{janus_tests.RUN}/{target}")
        at = janus_tests.RUN
        # Without what the tests set so that Windows asks for no administrator: whether it asks is seen here.
        do(Step("install", {"windows": "正式包：安装、打开、拒绝测试签的更新、卸载", "trial": "试更新的包：安装、打开、更新、卸载"}[name],
                [([PYTHON, "frontend/windows/e2e/install.py", "--package", f"{at}/package", "--version", version, "--next", f"{at}/next", "--next-version", NEXT,
                   "--out", f"{OUT}/install", *(["--official"] if name == "windows" else [])], "")], env={"__COMPAT_LAYER": ""}, window=True), out)


# ---- Here ----

def release_before(tag, folder):
    """The folder with what the difference is made from; None when there is none, or it is not as it was signed: people then fetch the whole package."""
    found = publish_release.before(tag, folder)
    try:
        if found:
            update_signing.check(folder, found)
    except SystemExit as e:
        print(f"{found} 不拿来打差分包：{e}")
        found = None
    print(f"上一版：{found or '没有，不打差分包'}", flush=True)
    return folder if found and list(folder.glob("*-full.nupkg")) else None


def make(tag, commit, secret, memory, folder):
    """Pack and try; what goes out is then in `folder`, unsigned."""
    version = tag.removeprefix("v")
    out = Path(tempfile.mkdtemp(prefix="janus-windows-release-"))
    print(f"日志和报告在 {out}", flush=True)
    with tempfile.TemporaryDirectory(prefix="janus-windows-packed-") as tmp:
        packed = Path(tmp)
        pack(commit, version, secret, release_before(tag, packed / "before"), memory, out / "pack", packed)
        # What signing would refuse is said before it is tried.
        update_signing.for_release(packed / "windows", update_signing.listed(packed / "windows", tag), update_signing.public_keys())
        for name in ("windows", "trial"):
            try_it(commit, version, name, memory, out / f"try-{name}", packed)
        folder.parent.mkdir(exist_ok=True)
        shutil.move(packed / "windows", folder)


def main(argv):
    # Out of the environment first: nothing started here is given them that way, and the key is only ever the file.
    secret = os.environ.pop("JANUS_GITHUB_CLIENT_SECRET", "").strip()
    os.environ.pop("WINDOWS_UPDATE_KEY", None)
    ap = argparse.ArgumentParser(prog="just release-windows", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tag")
    how = ap.add_mutually_exclusive_group()
    how.add_argument("--dry-run", action="store_true", help="pack and try, publish nothing")
    how.add_argument("--packed", action="store_true", help="publish what an earlier run packed and tried")
    ap.add_argument("--memory", type=int, default=janus_tests.MEMORY_GB, help=f"of the machine, in GB; {janus_tests.MEMORY_GB} if not given")
    args = ap.parse_args(argv)
    tag, began = args.tag, time.monotonic()
    folder, record = ROOT / "dist" / "windows", ROOT / "dist" / "windows-packed.json"
    kept = Path(os.environ.get("JANUS_SIGNING_DIR") or update_signing.KEPT)

    # All that can stop it comes before the build.
    packing.package_version(tag.removeprefix("v"))
    commit = lib.clean_commit()
    if not commit:
        raise SystemExit("工作区有没提交的改动，不能打包发布")
    update_signing.public_keys()
    if not args.dry_run:
        if subprocess.run([SCRIPTS / "release-ready.sh", tag], cwd=ROOT).returncode:
            raise SystemExit(1)
        nobody_else(tag)
        update_signing.usable(kept / "windows-update.pem")
    mine = {"tag": tag, "commit": commit}
    if args.packed:
        if not record.is_file() or json.loads(record.read_text(encoding="utf-8")) != mine:
            raise SystemExit(f"dist/windows/ 里没有 {tag} 打好又试过的包：不带 --packed 重新来")
    else:
        if not args.dry_run:
            publish_release.unpublished("windows", tag)
        if not secret and (kept / SECRET).is_file():
            secret = (kept / SECRET).read_text(encoding="utf-8").strip()
        if not secret and not args.dry_run:
            raise SystemExit(f"没有登录 GitHub 用的密钥：设 JANUS_GITHUB_CLIENT_SECRET，或放进签名目录的 {SECRET}")
        janus_tests.choose()
        janus_tests.has_tools()
        record.unlink(missing_ok=True)
        shutil.rmtree(folder, ignore_errors=True)
        make(tag, commit, secret, args.memory, folder)
        print(f"打好了，也装过了，在 {folder}，用了 {lasted(time.monotonic() - began)}", flush=True)
        if args.dry_run:
            print("没有签名，也没有发布")
            return
        record.write_text(json.dumps(mine), encoding="utf-8")
    try:
        publish_release.wait_for_mac(tag, WAIT_FOR_MAC)
        # Again: somebody may have run it since.
        nobody_else(tag)
        update_signing.sign(folder, tag, kept / "windows-update.pem")
        publish_release.publish("windows", folder, tag)
    except SystemExit as e:
        raise SystemExit(f"{e}\n打好的包留着，解决后接着发：just release-windows {tag} --packed") from None


if __name__ == "__main__":
    main(sys.argv[1:])
