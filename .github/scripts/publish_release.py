#!/usr/bin/env python3
"""Puts one platform's files on the GitHub release of a tag, and says how to install what is there. The release workflow runs it for each
platform, and release-mac.sh and release_windows.py from the maintainer's own Mac.

    publish_release.py mac DIR TAG               makes the release
    publish_release.py windows DIR TAG           adds to it, once the Mac's files are out
    publish_release.py wait-for-mac TAG MINUTES  returns once the Mac's files are out, whoever put them there
    publish_release.py unpublished PLATFORM TAG  fails when the platform's files are already out
    publish_release.py notes TAG                 fails when CHANGELOG.md has no section for it
    publish_release.py before TAG DIR            fetches what Windows' difference is made from into DIR, and says which release it is of

What a platform has published stays as it is: the same files again change nothing, and others are refused. A release that stopped halfway is
completed. The text (release_page.py) is made anew each time from CHANGELOG.md and the files that are there, so neither platform undoes the other's.

The list of update files (release_files.py) is one for all platforms: it goes up last, and a platform that comes later adds its part to it.
The lists that apps of 2026.12.28.1 or before look for go out beside it with the first `LEGACY_FOR` stable releases that have it.

Needs `gh`, with GH_TOKEN or signed in.
"""
# @project-doc docs/operations/20261228-release_flow.md#publish

import json
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import release_notes  # noqa: E402
from release_files import LEGACY, MANIFEST, PENDING, names, read, sum_of, write  # noqa: E402
from release_page import REPO, body  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
LEGACY_FOR = 3
# How long another's half-done change of the list is left alone, and how long until the next look, in seconds.
PATIENCE, PAUSE = 60, 5


def gh(*args, given=None):
    done = subprocess.run(["gh", *map(str, args)], input=given, capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        raise SystemExit(f"gh {' '.join(map(str, args[:2]))} 没有成功：{done.stderr.strip()}")
    return done.stdout


def release(tag):
    """The release of `tag`, a draft that was not finished too; None when there is none. Its files are {name: sha256}, and `at` where each is."""
    done = subprocess.run(["gh", "release", "view", tag, "--repo", REPO, "--json", "assets,isDraft,body"], capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        # Any other failure is not taken for "there is none": what is there would be made again.
        if "release not found" in done.stderr:
            return None
        raise SystemExit(f"读不到 {tag} 的 Release：{done.stderr.strip()}")
    said = json.loads(done.stdout)
    # A file whose upload broke off is not there, though its name is taken.
    files = {a["name"]: (a.get("digest") or "").removeprefix("sha256:") for a in said["assets"] if a.get("state", "uploaded") == "uploaded"}
    return {"draft": said["isDraft"], "body": said["body"], "files": files, "at": {a["name"]: a["apiUrl"] for a in said["assets"]}}


def releases():
    """Every release that is out, newest first: its `tag`, whether it is a candidate (`pre`), and its files, {name: where it is}."""
    said = gh("api", "--paginate", f"repos/{REPO}/releases?per_page=100", "--jq",
              '.[] | select(.draft | not) | {tag: .tag_name, pre: .prerelease, at: ([.assets[] | select(.state == "uploaded") | {(.name): .url}] | add // {})}')
    return [json.loads(line) for line in said.splitlines() if line.strip()]


def list_in(at, files):
    """The parts of the list of update files, by platform. While it is being replaced there is only the next one."""
    name = next((n for n in (MANIFEST, PENDING) if n in files), None)
    return read(gh("api", "-H", "Accept: application/octet-stream", at[name])) if name else {}


def published(there, platform):
    """Whether the platform is out: people may have it. One whose files are only partly there is not."""
    if not there or there["draft"]:
        return False
    if LEGACY[platform][-1] in there["files"]:
        return True
    # The Mac's comes first, and a release stops being a draft when all of it is there.
    if platform == "mac":
        return any(re.fullmatch(r"Janus-.*\.dmg", name) for name in there["files"])
    return platform in list_in(there["at"], there["files"])


def numbers(version):
    dotted, _, candidate = version.removeprefix("v").partition("-rc.")
    return [int(n) for n in dotted.split(".")], int(candidate) if candidate else None


def with_legacy(tag, there):
    """Whether the lists for apps of 2026.12.28.1 or before go out with `tag`: with the first `LEGACY_FOR` stable releases that have the list for
    all. A candidate does as the stable release it comes after. Once the Mac's part is out, what it did is what the release does. When the
    releases cannot be read, they go out: an app that does not find them gets no update."""
    if there and LEGACY["mac"][-1] in there["files"]:
        return True
    if published(there, "mac"):
        return False
    mine, candidate = numbers(tag)
    try:
        before = [r["tag"] for r in releases() if not r["pre"] and r["at"].keys() & {MANIFEST, PENDING} and numbers(r["tag"])[0] < mine]
    except (SystemExit, ValueError, KeyError, TypeError) as e:
        print(f"读不全以前的 Release，带上给旧版应用的清单：{e}")
        return True
    return len(before) < LEGACY_FOR + (candidate is not None)


def files_of(platform, folder, version):
    """What goes out from `folder`, {name: sha256}, and its part of the list: exactly the files that make the platform's release, as they were
    when they were packed. The lists say so of each, the installer too."""
    called = names(platform, version)
    if not (folder / MANIFEST).is_file():
        raise SystemExit(f"缺少 {MANIFEST}")
    parts = read((folder / MANIFEST).read_text(encoding="utf-8"))
    said = json.loads(parts[platform]["manifest"]) if set(parts) == {platform} else {}
    if (said.get("platform"), said.get("version")) != (platform, version):
        raise SystemExit(f"{MANIFEST} 不是 {platform} {version} 的")
    kinds = {f["kind"]: f for f in said["files"]}
    if len(kinds) != len(said["files"]) or set(kinds) | {"delta"} != set(called) | {"delta"} or any(f["name"] != called[kind] for kind, f in kinds.items()):
        raise SystemExit(f"{MANIFEST} 里的文件不对：应该是 {'、'.join(called.values())}")
    files = {}
    for f in said["files"]:
        at = folder / f["name"]
        if not at.is_file():
            raise SystemExit(f"缺少 {f['name']}")
        files[f["name"]] = sum_of(at)
        if (at.stat().st_size, files[f["name"]]) != (f["size"], f["sha256"]):
            raise SystemExit(f"{f['name']} 和 {MANIFEST} 里的不一样")
    for name in LEGACY[platform]:
        if not (folder / name).is_file():
            raise SystemExit(f"缺少 {name}")
        files[name] = sum_of(folder / name)
    old = json.loads((folder / LEGACY[platform][-1]).read_text(encoding="utf-8"))
    old = {(p["file"], p["sha256"], p["size"]) for p in old["parts"]} if platform == "mac" else {(a["FileName"], a["SHA256"].lower(), a["Size"]) for a in old["Assets"]}
    if old != {(f["name"], f["sha256"], f["size"]) for f in said["files"] if f["kind"] != "installer"}:
        raise SystemExit(f"{LEGACY[platform][-1]} 和 {MANIFEST} 里的更新文件不一样")
    return files, parts[platform]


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


def add_to_list(tag, platform, part):
    """Add the platform's part to the release's list of update files, leaving the others' as they are.

    GitHub changes no file: the next list goes up under a name of its own, the one before is taken away, and the next gets its name. In between
    an app finds no list, and takes that for no update. A name can be taken once, so whoever has put the next one up is alone at it; what
    somebody who stopped left there is finished or cleared away after `PATIENCE`."""
    waited = {}
    for _ in range(60):
        there = release(tag)
        at = there["at"]
        if PENDING in at:
            waited[at[PENDING]] = waited.get(at[PENDING], -PAUSE) + PAUSE
            if waited[at[PENDING]] < PATIENCE:
                time.sleep(PAUSE)
            elif MANIFEST not in at and PENDING in there["files"]:
                gh("api", "-X", "PATCH", at[PENDING], "-f", f"name={MANIFEST}", "--silent")
            else:
                gh("api", "-X", "DELETE", at[PENDING], "--silent")
            continue
        parts = list_in(at, there["files"])
        if platform in parts:
            if parts[platform]["manifest"] != part["manifest"]:
                raise SystemExit(f"{tag} 的 {MANIFEST} 里已经有 {platform} 的另一段，不覆盖")
            return
        if platform != "mac" and "mac" not in parts:
            # Seen a moment too early, or lost: without it no Mac would update.
            waited["mac"] = waited.get("mac", 0) + 1
            if waited["mac"] > 3:
                raise SystemExit(f"{tag} 的 {MANIFEST} 里没有 Mac 的一段：先重跑 Mac 的发布")
            time.sleep(PAUSE)
            continue
        with tempfile.TemporaryDirectory(prefix="janus-list-") as tmp:
            write(Path(tmp) / PENDING, {**parts, platform: part})
            try:
                gh("release", "upload", tag, Path(tmp) / PENDING, "--repo", REPO)
            except SystemExit as e:
                waited["upload"] = waited.get("upload", 0) + 1
                if waited["upload"] > 3 and PENDING not in release(tag)["at"]:
                    raise e
                time.sleep(PAUSE)
                continue
        now = release(tag)["at"]
        if now.get(MANIFEST) != at.get(MANIFEST):
            # Another's went in since it was read.
            gh("api", "-X", "DELETE", now[PENDING], "--silent")
            continue
        if MANIFEST in now:
            gh("api", "-X", "DELETE", now[MANIFEST], "--silent")
        gh("api", "-X", "PATCH", now[PENDING], "-f", f"name={MANIFEST}", "--silent")
    raise SystemExit(f"{tag} 的 {MANIFEST} 一直有别的任务在改，重跑这个任务")


def publish(platform, folder, tag):
    version = tag.removeprefix("v")
    if platform == "windows":
        check_signature(folder, tag)
    files, part = files_of(platform, folder, version)
    there = release(tag)
    if not with_legacy(tag, there):
        files = {name: said for name, said in files.items() if name not in LEGACY[platform]}
    candidate = "--prerelease=" + ("true" if "-rc." in version else "false")
    out = published(there, platform)

    def differs(now):
        """The files that are not there as they are here. A signature is another each time it is made: the one that is out stays."""
        return sorted(name for name, said in files.items() if now["files"].get(name) != said and not (out and name.endswith(".sig") and name in now["files"]))

    if out:
        parts = list_in(there["at"], there["files"])
        changed = differs(there) + ([MANIFEST] if platform in parts and parts[platform]["manifest"] != part["manifest"] else [])
        if changed:
            raise SystemExit(f"{tag} 已经发布，不覆盖：{'、'.join(changed)} 和发出去的不一样。要改就用下一个序号重发。")
        print(f"{tag} 的这些文件已经发布了")
    elif there is None:
        if platform != "mac":
            raise SystemExit(f"{tag} 还没有 Release：先发 Mac 版")
        # gh fills a draft and publishes it when all of it is there.
        gh("release", "create", tag, *(folder / name for name in (*files, MANIFEST)), "--repo", REPO, "--verify-tag", "--title", f"Janus {version}", "--notes-file", "-", candidate,
           given=body(version, [platform], [*files, MANIFEST], notes(version)))
    else:
        last = [name for name in files if name == LEGACY[platform][-1]]
        gh("release", "upload", tag, *(folder / name for name in files if name not in last), "--repo", REPO, "--clobber")
        # In a draft nobody sees it: what another build left of it is not kept.
        for name in last + ([MANIFEST] if there["draft"] else []):
            gh("release", "upload", tag, folder / name, "--repo", REPO, "--clobber")
    add_to_list(tag, platform, part)
    now = release(tag)
    said = body(version, [p for p in LEGACY if p == platform or published(now, p)], now["files"], notes(version))
    if now["draft"] or now["body"].replace("\r\n", "\n").strip() != said.strip():
        gh("release", "edit", tag, "--repo", REPO, "--draft=false", candidate, "--notes-file", "-", given=said)
        now = release(tag)
    wrong = differs(now) + ([] if MANIFEST in now["files"] else [MANIFEST])
    if wrong or now["draft"]:
        raise SystemExit(f"{tag} 的 Release 不完整：{'、'.join(wrong) or '还是草稿'}。重跑这个任务")
    print(f"{tag} 已发布：{'、'.join([*files, MANIFEST])}")


def before(tag, folder):
    """The newest release of the same channel that has Windows' files, and those of it that the next is made from. The first has none before it."""
    found = next((r["tag"] for r in releases() if r["tag"] != tag and r["pre"] == ("-rc." in tag)
                  and (LEGACY["windows"][-1] in r["at"] or "windows" in list_in(r["at"], r["at"]))), None)
    if found:
        folder.mkdir(parents=True, exist_ok=True)
        gh("release", "download", found, "--repo", REPO, "--dir", folder, "--pattern", "Janus-*-full.nupkg", "--pattern", MANIFEST, "--pattern", "releases.win.json*")
    return found


def check_signature(folder, tag):
    sys.path.insert(0, str(ROOT / "frontend" / "windows" / "scripts"))
    import update_signing

    update_signing.check(folder, tag)


def unpublished(platform, tag):
    if published(release(tag), platform):
        raise SystemExit(f"{tag} 已经发布，不覆盖。要改就用下一个序号重发。")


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
        case ["unpublished", ("mac" | "windows") as platform, tag]: unpublished(platform, tag)
        case ["wait-for-mac", tag, minutes]: wait_for_mac(tag, int(minutes))
        case ["notes", tag]: notes(tag.removeprefix("v"))
        case ["before", tag, folder]: print(before(tag, Path(folder)) or "", end="")
        case _: raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
