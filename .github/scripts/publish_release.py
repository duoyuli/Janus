#!/usr/bin/env python3
"""Puts one platform's files on the GitHub release of a tag, and says how to install what is there. The release workflow runs it for each
platform, and release-mac.sh for the Mac's from the maintainer's own Mac.

    publish_release.py mac DIR TAG               makes the release
    publish_release.py windows DIR TAG           adds to it, once the Mac's files are out
    publish_release.py wait-for-mac TAG MINUTES  returns once the Mac's files are out, whoever put them there
    publish_release.py unpublished TAG           fails when the Mac's files are already out
    publish_release.py notes TAG                 fails when CHANGELOG.md has no section for it

An installed Janus finds an update by one file of the release (`LAST`): it goes up last, and once it is there the platform is published.
What is published stays as it is: the same files again change nothing, and others are refused. A release that stopped halfway is
completed. The text is made anew each time from CHANGELOG.md and the files that are there, so neither platform undoes the other's.

Needs `gh`, with GH_TOKEN or signed in.
"""
# @project-doc docs/operations/20261228-release_flow.md#publish

import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import release_notes  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
REPO = os.environ.get("GITHUB_REPOSITORY") or "duoyuli/Janus"
LAST = {"mac": "update.json", "windows": "releases.win.json"}
SUMS = {"mac": "SHA256SUMS.txt", "windows": "SHA256SUMS-windows.txt"}

MAC = (
    "下载 Janus-{v}.dmg，打开后把 Janus 拖进「应用程序」。安装包没有用 Apple 开发者证书签名，第一次打开时需要在「系统设置 › 隐私与安全性」中点「仍要打开」；之后可在应用内一键更新。macOS 的资源访问权限仍可能需要重新授权，可在「设置 › 权限」逐项处理。只支持 Apple 芯片（M 系列）的 Mac，macOS 15 以上。Node.js 已经打包在应用里，各种 Agent 的程序由 Janus 在用到时下载，不用另装。",
    "Download Janus-{v}.dmg, open it and drag Janus into Applications. The package is not signed with an Apple developer certificate, so on first launch choose Open Anyway under System Settings › Privacy & Security; later versions update inside the app. macOS resource permissions may still need renewed authorization; use Settings › Permissions to review them. Apple silicon Macs (M series) only, macOS 15 or later. Node.js comes with the app, and Janus downloads each agent when it is first used, so there is nothing else to install.",
)
WINDOWS = (
    "**Windows**：下载 Janus-{v}-setup.exe 并打开，不需要管理员权限。安装包没有签名：浏览器拦下时选择保留；出现「Windows 已保护你的电脑」时点「更多信息」，再点「仍要运行」。之后可在应用内更新。支持 Windows 11；Arm 电脑上通过系统自带的 x64 转译运行。Node.js 已经打包在应用里，各种 Agent 的程序由 Janus 在用到时下载。",
    "**Windows**: Download Janus-{v}-setup.exe and open it; no administrator rights are needed. The installer is not signed: if the browser holds it back, choose to keep it; if “Windows protected your PC” appears, choose More info, then Run anyway. Later versions update inside the app. Windows 11 is required; Arm PCs run it through Windows' own x64 translation. Node.js comes with the app, and Janus downloads each agent when it is first used.",
)
CANDIDATE = (
    "这是测试版（RC）：只有在「设置 › 关于 › 更新」里选了「测试版」渠道的 Janus 会更新到它。",
    "This is a release candidate: only a Janus that follows the RC channel (Settings › About › Updates) updates to it.",
)


def gh(*args, given=None):
    done = subprocess.run(["gh", *map(str, args)], input=given, capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        raise SystemExit(f"gh {' '.join(map(str, args[:2]))} 没有成功：{done.stderr.strip()}")
    return done.stdout


def release(tag):
    """The release of `tag`, a draft that was not finished too; None when there is none. Its files are {name: sha256}."""
    done = subprocess.run(["gh", "release", "view", tag, "--repo", REPO, "--json", "assets,isDraft,body"], capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        # Any other failure is not taken for "there is none": what is there would be made again.
        if "release not found" in done.stderr:
            return None
        raise SystemExit(f"读不到 {tag} 的 Release：{done.stderr.strip()}")
    said = json.loads(done.stdout)
    # A file whose upload broke off is not there.
    files = {a["name"]: (a.get("digest") or "").removeprefix("sha256:") for a in said["assets"] if a.get("state", "uploaded") == "uploaded"}
    return {"draft": said["isDraft"], "body": said["body"], "files": files}


def published(there, platform):
    return bool(there) and not there["draft"] and LAST[platform] in there["files"]


def sum_of(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def files_of(platform, folder, version):
    """What goes out from `folder`, {name: sha256}: exactly the files that make the platform's release, and as its list of sums has them."""
    listed = dict(reversed(line.split(maxsplit=1)) for line in (folder / SUMS[platform]).read_text(encoding="utf-8").splitlines())
    listed = {name.strip().removeprefix("*"): said for name, said in listed.items()}
    if platform == "mac":
        want = {f"Janus-{version}.dmg", f"Janus-{version}-app.tar.gz", f"Janus-{version}-node.tar.gz", LAST[platform]}
    else:
        packages = {a["FileName"] for a in json.loads((folder / LAST[platform]).read_text(encoding="utf-8"))["Assets"]}
        want = {f"Janus-{version}-setup.exe", LAST[platform], *packages}
    if set(listed) != want:
        raise SystemExit(f"{SUMS[platform]} 里的文件不对：应该是 {'、'.join(sorted(want))}")
    for name, said in listed.items():
        if sum_of(folder / name) != said:
            raise SystemExit(f"{name} 和 {SUMS[platform]} 里的不一样")
    extra = [SUMS[platform]] + ([LAST[platform] + ".sig"] if platform == "windows" else [])
    return {**listed, **{name: sum_of(folder / name) for name in extra}}


def notes(version):
    """What the version changed, by kind, from its section of CHANGELOG.md, which is written before tagging."""
    said = release_notes.written(release_notes.section(version))
    if not said:
        raise SystemExit(f"CHANGELOG.md 缺少「## {version}」一节：发布前先写这一版的 change log")
    if found := release_notes.wrong(version):
        raise SystemExit(f"CHANGELOG.md 的「## {version}」写得不对：\n" + "\n".join(f"  {one}" for one in found))
    if any(line.strip() == "---" for line in said.split("\n")):
        raise SystemExit(f"CHANGELOG.md 的「## {version}」里有一行只有 ---：应用只显示它上面的，去掉它")
    return said


def body(version, names):
    """An app shows only what stands above the line."""
    parts = [notes(version), "---"]
    if "-rc." in version:
        parts += CANDIDATE
    if LAST["mac"] in names:
        parts += MAC
    if LAST["windows"] in names:
        parts += WINDOWS
    return "\n\n".join(part.replace("{v}", version) if i else part for i, part in enumerate(parts))


def publish(platform, folder, tag):
    version = tag.removeprefix("v")
    if platform == "windows":
        check_signature(folder, tag)
    files, last = files_of(platform, folder, version), LAST[platform]
    there = release(tag)
    candidate = "--prerelease=" + ("true" if "-rc." in version else "false")
    if published(there, platform):
        changed = sorted(name for name, said in files.items() if there["files"].get(name) != said)
        if changed:
            raise SystemExit(f"{tag} 已经发布，不覆盖：{'、'.join(changed)} 和发出去的不一样。要改就用下一个序号重发。")
        print(f"{tag} 的这些文件已经发布了")
    elif there is None:
        if platform != "mac":
            raise SystemExit(f"{tag} 还没有 Release：先发 Mac 版")
        # gh fills a draft and publishes it when all of it is there.
        gh("release", "create", tag, *(folder / name for name in files), "--repo", REPO, "--verify-tag", "--title", f"Janus {version}", "--notes-file", "-", candidate,
           given=body(version, files))
    else:
        gh("release", "upload", tag, *(folder / name for name in files if name != last), "--repo", REPO, "--clobber")
        gh("release", "upload", tag, folder / last, "--repo", REPO, "--clobber")
    now = release(tag)
    said = body(version, now["files"])
    if now["draft"] or now["body"].replace("\r\n", "\n").strip() != said.strip():
        gh("release", "edit", tag, "--repo", REPO, "--draft=false", candidate, "--notes-file", "-", given=said)
        now = release(tag)
    wrong = sorted(name for name, sha in files.items() if now["files"].get(name) != sha)
    if wrong or now["draft"]:
        raise SystemExit(f"{tag} 的 Release 不完整：{'、'.join(wrong) or '还是草稿'}。重跑这个任务")
    print(f"{tag} 已发布：{'、'.join(files)}")


def check_signature(folder, tag):
    sys.path.insert(0, str(ROOT / "frontend" / "windows" / "scripts"))
    import update_signing

    update_signing.check(folder, tag)


def wait_for_mac(tag, minutes):
    """Whoever puts the Mac's out: the workflow, or the maintainer from their Mac."""
    end = time.monotonic() + minutes * 60
    while not published(release(tag), "mac"):
        if time.monotonic() >= end:
            raise SystemExit(f"等了 {minutes} 分钟，{tag} 的 Mac 版还没有发布。发布后重跑这个任务。")
        print("Mac 版还没有发布，再等等", flush=True)
        time.sleep(30)


def main(argv):
    match argv:
        case [("mac" | "windows") as platform, folder, tag]: publish(platform, Path(folder), tag)
        case ["unpublished", tag]:
            if published(release(tag), "mac"):
                raise SystemExit(f"{tag} 已经发布，不覆盖。要改就用下一个序号重发。")
        case ["wait-for-mac", tag, minutes]: wait_for_mac(tag, int(minutes))
        case ["notes", tag]: notes(tag.removeprefix("v"))
        case _: raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
