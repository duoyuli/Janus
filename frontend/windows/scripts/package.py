#!/usr/bin/env python3
"""Builds the Windows installer and the files the app updates itself from, into dist/windows/. Runs on Windows, with Rust
(backend/rust-toolchain.toml), the .NET SDK (frontend/windows/global.json), Git and Python.

    python frontend/windows/scripts/package.py [--version 2026.12.27] [--previous DIR] [--out DIR] [--trial DIR]

What it makes:
  Janus-Installer-Windows-<version>.exe    installs into the person's own folder, asking for no administrator
  Janus-Update-Windows-<version>-full.nupkg, ...-delta.nupkg   what an installed Janus updates from; the difference is made when --previous
                                           names the folder of the release before
  Janus-Update-manifest.json               Windows' part of the list of a release's files (.github/scripts/release_files.py)
  releases.win.json                        the same for apps of 2026.12.28.1 or before

The folder that is packed is the app with .NET and the Windows App SDK in it, the service and its code mode helper with the C
library in them, and Node.js. `check` holds it to that: whatever a program in it loads is in the folder or is Windows' own. Then what was made of it is
looked at: that nothing of it is missing (`whole`), and that the difference gives the same package (`rebuilds`). A release is not installed to see that.

A version is packed with the public keys its updates are signed with (update-keys.json), and not at all without them. With --trial
it takes a test's own (`update_signing.py trial DIR`), and its files are signed on the spot: such an app never takes a real release.

JANUS_GITHUB_CLIENT_SECRET, when set, goes into the service as in the Mac's package.sh; without it all works but signing in to GitHub.
"""
# @project-doc docs/operations/20261227-windows.md#package

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
import zlib
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [str(Path(__file__).resolve().parent), str(Path(__file__).resolve().parents[3] / ".github" / "scripts")]

import pe  # noqa: E402
import release_files  # noqa: E402
import release_notes  # noqa: E402
import update_signing  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]
WINDOWS = ROOT / "frontend" / "windows"
# The same Node.js as the Mac app's (NODE_VERSION in frontend/macos/scripts/package.sh); the sum is SHASUMS256.txt's.
NODE = ("24.22.0", "f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3")
# Makes the installer. The same version as the Velopack the app is built with (Directory.Packages.props).
VPK = ("1.2.161", "ac9be73846d9a7a76483f8684abd1503cd50703b992727429dcdc045589c5e08")
TARGET = "x86_64-pc-windows-msvc"
APP_ID, CHANNEL = "Janus", "win"
# The same as `TargetPlatformMinVersion` in Draws.props.
WINDOWS_11 = "10.0.22000"
WINDOWS_10 = b"{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"


def package_version(version):
    """A release as the installer's own format takes it: three numbers, none with a zero before it. 2026.12.07.3-rc.1 is
    2026.1207.3-rc.1, so they stay in order. `Versions.OfPackage` in Janus.Platform is the same."""
    m = re.fullmatch(r"(\d{4})\.(\d{2})\.(\d{2})(?:\.(\d+))?(-rc\.\d+)?", version)
    if not m:
        raise SystemExit(f"{version} 不是 Janus 的版本号：<年>.<月>.<日>[.<序号>][-rc.<序号>]")
    year, month, day, nth, candidate = m.groups()
    return f"{year}.{int(month) * 100 + int(day)}.{int(nth or 0)}{candidate or ''}"


def release_version(packed):
    """The other way: the release a package's version is."""
    year, day, nth = packed.partition("-")[0].split(".")
    candidate = packed.partition("-")[2]
    said = f"{year}.{int(day) // 100:02}.{int(day) % 100:02}" + (f".{nth}" if nth != "0" else "") + (f"-{candidate}" if candidate else "")
    if package_version(said) != packed:
        raise SystemExit(f"{packed} 不是 Janus 的安装包的版本号")
    return said


def run(cmd, **kw):
    print("==>", " ".join(str(c) for c in cmd), flush=True)
    return subprocess.run([str(c) for c in cmd], check=True, **kw)


def fetch(url, sha256, into):
    """`url` in the folder of what was fetched before, held to its sum each time."""
    at = into / url.rsplit("/", 1)[1]
    if not at.exists():
        into.mkdir(parents=True, exist_ok=True)
        part = at.with_name(at.name + ".part")
        with urllib.request.urlopen(url, timeout=120) as answer, open(part, "wb") as f:
            shutil.copyfileobj(answer, f)
        os.replace(part, at)
    if release_files.sum_of(at) != sha256:
        at.unlink()
        raise SystemExit(f"校验失败：{at.name}")
    return at


def fetch_node(cache):
    version, sha256 = NODE
    return fetch(f"https://nodejs.org/dist/v{version}/node-v{version}-win-x64.zip", sha256, cache)


def fetch_vpk(cache):
    version, sha256 = VPK
    return fetch(f"https://api.nuget.org/v3-flatcontainer/vpk/{version}/vpk.{version}.nupkg", sha256, cache / "vpk")


def build(version, app, repo, keys, secret):
    """The app in `app`, and the service built beside it: the two do not wait for each other. The service alone is given `secret`,
    and only once all but its last file is built: the programs that others' code runs as it is compiled are not beside it."""
    flags = f"CARGO_TARGET_{TARGET.upper().replace('-', '_')}_RUSTFLAGS"
    # The C library inside the programs: a new Windows has no vcruntime140.dll, and without it they end before their first line.
    env = {**os.environ, "JANUS_VERSION": version, flags: "-C target-feature=+crt-static"}
    cargo = ["cargo", "build", "--release", "--locked", "--bins", "--target", TARGET]
    log = tempfile.TemporaryFile()
    service = subprocess.Popen(cargo, cwd=ROOT / "backend", env=env, stdout=log, stderr=subprocess.STDOUT)
    try:
        run(["dotnet", "publish", WINDOWS / "src" / "Janus", "-c", "Release", "-o", app, f"-p:JanusVersion={version}", f"-p:JanusUpdateRepo={repo}",
             *(f"-p:{name}={key}" for name, key in zip(("JanusUpdateKey", "JanusUpdateKeySpare"), keys, strict=False)), "-v", "q", "--nologo"], cwd=WINDOWS)
    finally:
        failed = service.wait()
        log.seek(0)
        said = log.read().decode("utf-8", "replace")
        print(said if failed else said[-300:], flush=True)
    if failed:
        raise SystemExit("Janus 服务没有编译成功")
    if secret:
        run(cargo, cwd=ROOT / "backend", env={**env, "JANUS_GITHUB_CLIENT_SECRET": secret})
    built = ROOT / "backend" / "target" / TARGET / "release"
    shutil.copy2(built / "janus.exe", app / "janus-server.exe")
    # The service starts them from beside itself.
    for helper in ("janus-code-mode.exe", "janus-file-text.exe"):
        shutil.copy2(built / helper, app / helper)


def add_node(app, cache):
    """node, npm and npx, what the agents' programs use: no headers and no corepack. `npm.ps1` stays out, since PowerShell would take it before
    `npm.cmd` and by default runs no scripts."""
    archive = fetch_node(cache)
    name = archive.stem
    keep = ("node.exe", "npm", "npm.cmd", "npx", "npx.cmd", "LICENSE", "node_modules/npm/")
    with zipfile.ZipFile(archive) as z:
        for item in z.infolist():
            inside = item.filename.removeprefix(name + "/")
            if not item.is_dir() and (inside in keep or inside.startswith(keep[-1])):
                to = app / "node" / inside
                to.parent.mkdir(parents=True, exist_ok=True)
                with z.open(item) as src, open(to, "wb") as dst:
                    shutil.copyfileobj(src, dst)


REPO = "duoyuli/Janus"


def check(app, version, keys):
    """What a computer with nothing but Windows on it needs of the folder."""
    wrong = pe.missing(app)
    # Without it a Chinese input method puts nothing into the window (docs/architecture/20261227-windows_app.md#windows_ui).
    if WINDOWS_10 not in (app / "Janus.exe").read_bytes():
        wrong.append("Janus.exe 的清单里没有 Windows 10 的 supportedOS")
    for name in ("Janus.exe", "janus-server.exe", "janus-code-mode.exe", "janus-file-text.exe", "node/node.exe"):
        if pe.machine(app / name) != pe.X64:
            wrong.append(f"{name} 不是 x64 的")
    said = (app / "Janus.dll").read_bytes()
    if version.encode() not in said:
        wrong.append(f"Janus.dll 里没有版本号 {version}")
    if keys and REPO.encode() not in said:
        wrong.append("Janus.dll 里没有写从哪里更新")
    if not all(key.encode() in said for key in keys):
        wrong.append("Janus.dll 里没有更新签名的公钥，它收不到更新")
    if not (app / "icon.png").is_file():
        wrong.append("没有 icon.png，通知和更新页上会没有图标")
    if wrong:
        raise SystemExit("打包的内容不对：\n  " + "\n  ".join(wrong))
    said = subprocess.run([str(app / "janus-server.exe"), "--version"], check=True, capture_output=True, text=True).stdout.strip()
    if said != f"janus {version}":
        raise SystemExit(f"服务说自己是「{said}」，应该是 {version}")
    # As the service runs it: node on npm's own script.
    run([app / "node" / "node.exe", app / "node" / "node_modules" / "npm" / "bin" / "npm-cli.js", "--version"])


def vpk(cache, work):
    """The tool that makes the installer, from the one package whose sum is above: `dotnet tool` keeps no sums of its own."""
    version = VPK[0]
    fetch_vpk(cache)
    config = work / "nuget.config"
    config.write_text(f'<configuration><packageSources><clear/><add key="here" value="{cache / "vpk"}"/></packageSources></configuration>', encoding="utf-8")
    # A cache of packages of its own: one of the same name from elsewhere is not taken for it.
    env = {**os.environ, "NUGET_PACKAGES": str(work / "packages")}
    run(["dotnet", "tool", "install", "vpk", "--version", version, "--tool-path", work / "tools", "--configfile", config], cwd=work, env=env)
    return work / "tools" / "vpk.exe"


def version_in(package):
    """The version a package is of, as it says itself: its name has been written in more than one way."""
    with zipfile.ZipFile(package) as z:
        [spec] = [n for n in z.namelist() if n.endswith(".nuspec") and "/" not in n]
        return re.search(r"<version>([^<]+)</version>", z.read(spec).decode("utf-8-sig"))[1]


def describe(out, version, before):
    """Leave of what vpk made what a release carries: this version's own files, called as a release's are, and the two lists of them the apps read. Those say
    for the difference what it is the difference from: put on any other version it gives a broken package."""
    at, called = out / f"releases.{CHANNEL}.json", release_files.names("windows", version)
    mine = [a for a in json.loads(at.read_text(encoding="utf-8-sig"))["Assets"] if a["Version"] == package_version(version)]
    kinds = {"installer": {}}
    (out / f"{APP_ID}-{CHANNEL}-Setup.exe").rename(out / called["installer"])
    for one in mine:
        kind = one["Type"].lower()
        kinds[kind] = {}
        if kind == "delta":
            one["From"] = version_in(out / next(iter(before)))
            kinds[kind]["from"] = release_version(one["From"])
        if one["SHA256"].lower() != release_files.sum_of(out / one["FileName"]):
            raise SystemExit(f"清单里 {one['FileName']} 的校验值不对")
        one["FileName"] = (out / one["FileName"]).rename(out / called[kind]).name
    if sorted(a["Type"] for a in mine) != (["Delta", "Full"] if before else ["Full"]):
        raise SystemExit(f"更新文件不全：{[a['FileName'] for a in mine]}")
    at.write_text(json.dumps({"Assets": mine}, indent=1), encoding="utf-8")
    release_files.write(out / release_files.MANIFEST, {"windows": release_files.part("windows", version, WINDOWS_11, out, kinds)})
    keep = {at.name, release_files.MANIFEST, *(called[kind] for kind in kinds)}
    for other in out.iterdir():
        if other.name not in keep:
            other.unlink()


def whole(app, out, version):
    """Stop unless the package has every file of the folder as it was looked at, and the updater, and the installer that very package."""
    called = release_files.names("windows", version)
    with zipfile.ZipFile(out / called["full"]) as z:
        packed = {i.filename.removeprefix("lib/app/"): (i.file_size, i.CRC) for i in z.infolist() if i.filename.startswith("lib/app/")}
    wrong = []
    for at in (p for p in app.rglob("*") if p.is_file() and p.suffix != ".pdb" and p.name != "createdump.exe"):  # For debugging .NET: vpk leaves them out.
        said = at.read_bytes()
        if packed.get(name := at.relative_to(app).as_posix()) != (len(said), zlib.crc32(said)):
            wrong.append(name)
    if "Squirrel.exe" not in packed:  # What it is called in there; installed, it is Update.exe.
        wrong.append("Squirrel.exe")
    if wrong:
        raise SystemExit(f"更新包里缺少或不一样的文件 {len(wrong)} 个：{'、'.join(sorted(wrong)[:5])}")
    if (out / called["full"]).read_bytes() not in (out / called["installer"]).read_bytes():
        raise SystemExit("安装包里装的不是同一个更新包")
    print(f"更新包和安装包里的文件齐全（{len(packed)} 个）")


def differences(one, other):
    """The files that are not the same in two packages, or only in one."""
    with zipfile.ZipFile(one) as a, zipfile.ZipFile(other) as b:
        said = [{(i.filename, i.file_size, i.CRC) for i in z.infolist()} for z in (a, b)]
    return sorted({name for name, _, _ in said[0] ^ said[1]})


def rebuilds(pack, work, old, difference, full):
    """Stop unless the difference, put on the package it is from, gives the whole one: it is what most people's Janus updates by."""
    made = work / "rebuilt.nupkg"
    run([pack, "delta", "patch", "--base", old, "--patch", difference, "--output", made], cwd=work)
    if wrong := differences(made, full):
        raise SystemExit(f"差分包拼不回完整包，{len(wrong)} 个文件不一样：{'、'.join(wrong[:5])}")
    print("差分包拼得回完整包")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--version", default="", help="the release, as its tag says it without the v; without one, a build that is no release")
    ap.add_argument("--previous", type=Path, help="the folder with the release before, to make the difference from")
    ap.add_argument("--trial", type=Path, help="a test's keys, in place of the ones releases are signed with")
    ap.add_argument("--out", type=Path, default=ROOT / "dist" / "windows")
    args = ap.parse_args()
    if sys.platform != "win32":
        raise SystemExit("Windows 安装包只能在 Windows 上打")
    version = args.version.removeprefix("v") or "2000.01.01"
    packed = package_version(version)
    # Said before anything is fetched or built. Not printed, and out of the way of every other program that runs here.
    secret = os.environ.pop("JANUS_GITHUB_CLIENT_SECRET", "")
    keys = update_signing.public_keys(args.trial / "keys.json" if args.trial else None) if args.version else []
    out, cache = args.out.resolve(), ROOT / "dist" / "cache"
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    with tempfile.TemporaryDirectory(prefix="janus-package-", ignore_cleanup_errors=True) as tmp:
        work, app = Path(tmp), Path(tmp) / "app"
        # What is fetched comes first: a sum that does not match is said before minutes of compiling.
        pack = vpk(cache, work)
        add_node(app, cache)
        # Only a release updates itself, from the same place as the Mac app.
        build(version, app, REPO if args.version else "", keys, secret)
        # What it changed; nothing for a build that is no release.
        changed = release_notes.written(release_notes.section(version))
        if changed:
            (app / "release-notes.md").write_text(changed + "\n", encoding="utf-8")
        check(app, version, keys)
        if args.previous:
            for old in args.previous.glob("*-full.nupkg"):
                shutil.copy2(old, out)
        before = {p.name for p in out.iterdir()}
        if len(before) > 1:
            raise SystemExit(f"--previous 里有不止一个版本：{'、'.join(sorted(before))}")
        run([pack, "pack", "--packId", APP_ID, "--packTitle", "Janus", "--packAuthors", "Janus", "--packVersion", packed, "--packDir", app,
             "--mainExe", "Janus.exe", "--icon", WINDOWS / "src" / "Janus" / "Assets" / "Janus.ico", "--channel", CHANNEL, "--runtime", "win-x64",
             "--shortcuts", "StartMenuRoot", "--noPortable", "--outputDir", out], cwd=work)
        describe(out, version, before)
        whole(app, out, version)
        if before:
            called = release_files.names("windows", version)
            rebuilds(pack, work, args.previous.resolve() / next(iter(before)), out / called["delta"], out / called["full"])
        if args.trial:
            update_signing.put(out, args.trial / "in-use.pem")
            # A stranger's signature of the same, for the tests of what is refused.
            [(said, _), *_] = update_signing.lists(out)
            (out / "strange.sig").write_bytes(update_signing.signature(args.trial / "stranger.pem", said))
        size = sum(p.stat().st_size for p in app.rglob("*") if p.is_file())
    made = sorted(p for p in out.iterdir() if p.is_file())
    print(f"装好后的程序 {size / 1e6:.0f} MB；产物在 {out}：")
    for p in made:
        print(f"  {p.name}  {p.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
