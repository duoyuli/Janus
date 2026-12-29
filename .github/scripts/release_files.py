#!/usr/bin/env python3
"""The files of a release: what they are called, and the list of them that an installed Janus updates from.

    release_files.py mac DIR     writes the Mac's part of the list into DIR, from what sign-app.sh made there

The list (`MANIFEST`) is one file for all platforms, each with a part of its own:

    {"platforms": {"mac": {"manifest": "<text>"}, "windows": {"manifest": "<text>", "signature": "<base64>"}}}

A part is kept as the very text it was written as, so that it can be signed whole and is never written anew when another platform's comes
beside it. In that text: `platform`, `version`, `minimumSystemVersion` and `files`, each with `kind`, `name`, `size` and `sha256`, a
difference with the version it is `from`. An app reads its own platform's part, and of that the kinds it knows. Windows' is signed
(update_signing.py); the Mac's is not yet, and would have its `signature` in the same place.

It runs with the Python of macOS too (3.9).
"""
# @project-doc docs/operations/20261228-release_flow.md#files

import hashlib
import json
import sys
from pathlib import Path

MANIFEST = "Janus-Update-manifest.json"
# The next one, while it takes the place of the one before (publish_release.py).
PENDING = "Janus-Update-manifest.next.json"
# By platform and kind. An installed Janus for Windows takes `Janus-*.nupkg` alone, and it and its updater know the whole one by `-full.nupkg`.
NAMES = {
    "mac": {
        "installer": "Janus-Installer-macOS-{v}.dmg",
        "app": "Janus-Update-macOS-{v}-app.tar.gz",
        "node": "Janus-Update-macOS-{v}-nodejs.tar.gz",
    },
    "windows": {
        "installer": "Janus-Installer-Windows-{v}.exe",
        "full": "Janus-Update-Windows-{v}-full.nupkg",
        "delta": "Janus-Update-Windows-{v}-delta.nupkg",
    },
}
# What an app of 2026.12.28.1 or before looks for in place of the list, by these names; the last of each tells it there is an update.
LEGACY = {"mac": ("update.json",), "windows": ("releases.win.json.sig", "releases.win.json")}


def names(platform, version):
    return {kind: name.format(v=version) for kind, name in NAMES[platform].items()}


def sum_of(path):
    said = hashlib.sha256()
    with open(path, "rb") as f:
        for part in iter(lambda: f.read(1 << 20), b""):
            said.update(part)
    return said.hexdigest()


def part(platform, version, minimum, folder, kinds, **more):
    """A platform's part, of the files of `kinds` ({kind: what else is said of it}) in `folder`."""
    called = names(platform, version)
    files = [{"kind": kind, "name": called[kind], "size": (folder / called[kind]).stat().st_size, "sha256": sum_of(folder / called[kind]), **said} for kind, said in kinds.items()]
    return {"manifest": json.dumps({"platform": platform, "version": version, "minimumSystemVersion": minimum, **more, "files": files}, ensure_ascii=False)}


def write(at, platforms):
    Path(at).write_text(json.dumps({"platforms": platforms}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def read(said):
    """The parts of a list, by platform."""
    return json.loads(said)["platforms"]


def mac(folder):
    old = json.loads((folder / LEGACY["mac"][0]).read_text(encoding="utf-8"))
    kinds = {"installer": {}, **{p["name"]: {"content": p["content"]} for p in old["parts"]}}
    write(folder / MANIFEST, {"mac": part("mac", old["version"], old["minimumSystemVersion"], folder, kinds, build=old["build"])})


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] != "mac":
        raise SystemExit(__doc__)
    mac(Path(sys.argv[2]))
