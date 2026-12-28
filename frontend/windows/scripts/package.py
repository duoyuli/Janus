#!/usr/bin/env python3
"""Builds the Windows installer and the files the app updates itself from, into dist/windows/. Runs on Windows, with Rust
(backend/rust-toolchain.toml), the .NET SDK (frontend/windows/global.json), Git and Python.

    python frontend/windows/scripts/package.py [--version 2026.12.27] [--previous DIR] [--out DIR] [--trial DIR]

What it makes:
  Janus-<version>-setup.exe      installs into the person's own folder, asking for no administrator
  Janus-<package version>-full.nupkg, ...-delta.nupkg and releases.win.json   what an installed Janus updates from; the
                                 difference is made when --previous names the folder of the release before
  SHA256SUMS.txt

The folder that is packed is the app with .NET and the Windows App SDK in it, the service and its code mode helper with the C
library in them, and Node.js. `check` holds it to that: whatever a program in it loads is in the folder or is Windows' own.

A version is packed with the public keys its updates are signed with (update-keys.json), and not at all without them. With --trial
it takes a test's own (`update_signing.py trial DIR`), and its files are signed on the spot: such an app never takes a real release.

JANUS_GITHUB_CLIENT_SECRET, when set, goes into the service as in the Mac's package.sh; without it all works but signing in to GitHub.
"""
# @project-doc docs/operations/20261227-windows.md#package

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import pe  # noqa: E402
import update_signing  # noqa: E402

ROOT = Path(__file__).resolve().parents[3]
WINDOWS = ROOT / "frontend" / "windows"
# The same Node.js as the Mac app's (NODE_VERSION in frontend/macos/scripts/package.sh); the sum is SHASUMS256.txt's.
NODE = ("24.22.0", "f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3")
# Makes the installer. The same version as the Velopack the app is built with (Directory.Packages.props).
VPK = ("1.2.161", "ac9be73846d9a7a76483f8684abd1503cd50703b992727429dcdc045589c5e08")
TARGET = "x86_64-pc-windows-msvc"
APP_ID, CHANNEL = "Janus", "win"
WINDOWS_10 = b"{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"


def package_version(version):
    """A release as the installer's own format takes it: three numbers, none with a zero before it. 2026.12.07.3-rc.1 is
    2026.1207.3-rc.1, so they stay in order. `Versions.OfPackage` in Janus.Platform is the same."""
    m = re.fullmatch(r"(\d{4})\.(\d{2})\.(\d{2})(?:\.(\d+))?(-rc\.\d+)?", version)
    if not m:
        raise SystemExit(f"{version} 不是 Janus 的版本号：<年>.<月>.<日>[.<序号>][-rc.<序号>]")
    year, month, day, nth, candidate = m.groups()
    return f"{year}.{int(month) * 100 + int(day)}.{int(nth or 0)}{candidate or ''}"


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
    if sum_of(at) != sha256:
        at.unlink()
        raise SystemExit(f"校验失败：{at.name}")
    return at


def sum_of(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def build(version, app, repo, keys, secret):
    """The app in `app`, and the service built beside it: the two do not wait for each other. The service alone is given `secret`."""
    flags = f"CARGO_TARGET_{TARGET.upper().replace('-', '_')}_RUSTFLAGS"
    # The C library inside the programs: a new Windows has no vcruntime140.dll, and without it they end before their first line.
    env = {**os.environ, "JANUS_VERSION": version, flags: "-C target-feature=+crt-static"}
    if secret:
        env["JANUS_GITHUB_CLIENT_SECRET"] = secret
    log = tempfile.TemporaryFile()
    service = subprocess.Popen(["cargo", "build", "--release", "--locked", "--bins", "--target", TARGET], cwd=ROOT / "backend", env=env,
                               stdout=log, stderr=subprocess.STDOUT)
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
    built = ROOT / "backend" / "target" / TARGET / "release"
    shutil.copy2(built / "janus.exe", app / "janus-server.exe")
    # The service starts it from beside itself.
    shutil.copy2(built / "janus-code-mode.exe", app / "janus-code-mode.exe")


def add_node(app, cache):
    """node, npm and npx, what the agents' programs use: no headers and no corepack. `npm.ps1` stays out, since PowerShell would take it before
    `npm.cmd` and by default runs no scripts."""
    version, sha256 = NODE
    name = f"node-v{version}-win-x64"
    archive = fetch(f"https://nodejs.org/dist/v{version}/{name}.zip", sha256, cache)
    keep = ("node.exe", "npm", "npm.cmd", "npx", "npx.cmd", "LICENSE", "node_modules/npm/")
    with zipfile.ZipFile(archive) as z:
        for item in z.infolist():
            inside = item.filename.removeprefix(name + "/")
            if not item.is_dir() and (inside in keep or inside.startswith(keep[-1])):
                to = app / "node" / inside
                to.parent.mkdir(parents=True, exist_ok=True)
                with z.open(item) as src, open(to, "wb") as dst:
                    shutil.copyfileobj(src, dst)


def notes(version):
    """What the version changed (CHANGELOG.md), by the script the Mac's package uses; "" for a build that is no release. Git's own bash: `bash`
    alone may be the one of Windows' Linux."""
    git = Path(shutil.which("git")).resolve()
    bash = next(p / "bin" / "bash.exe" for p in git.parents if (p / "bin" / "bash.exe").exists())
    said = subprocess.run([str(bash), "frontend/macos/scripts/release-notes.sh", version], cwd=ROOT, check=True, capture_output=True)
    return said.stdout.decode("utf-8")


def check(app, version, keys):
    """What a computer with nothing but Windows on it needs of the folder."""
    wrong = pe.missing(app)
    # Without it a Chinese input method puts nothing into the window (docs/architecture/20261227-windows_app.md#windows_ui).
    if WINDOWS_10 not in (app / "Janus.exe").read_bytes():
        wrong.append("Janus.exe 的清单里没有 Windows 10 的 supportedOS")
    for name in ("Janus.exe", "janus-server.exe", "janus-code-mode.exe", "node/node.exe"):
        if pe.machine(app / name) != pe.X64:
            wrong.append(f"{name} 不是 x64 的")
    if not all(key.encode() in (app / "Janus.dll").read_bytes() for key in keys):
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
    version, sha256 = VPK
    fetch(f"https://api.nuget.org/v3-flatcontainer/vpk/{version}/vpk.{version}.nupkg", sha256, cache / "vpk")
    config = work / "nuget.config"
    config.write_text(f'<configuration><packageSources><clear/><add key="here" value="{cache / "vpk"}"/></packageSources></configuration>', encoding="utf-8")
    # A cache of packages of its own: one of the same name from elsewhere is not taken for it.
    env = {**os.environ, "NUGET_PACKAGES": str(work / "packages")}
    run(["dotnet", "tool", "install", "vpk", "--version", version, "--tool-path", work / "tools", "--configfile", config], cwd=work, env=env)
    return work / "tools" / "vpk.exe"


def describe(out, packed, before):
    """Leave of what vpk made what a release carries: this version's own files, and the list of them the app reads (`Releases` in Janus.Platform), which
    says for the difference what it is the difference from. A difference put on any other version gives a broken package."""
    at = out / f"releases.{CHANNEL}.json"
    mine = [a for a in json.loads(at.read_text(encoding="utf-8-sig"))["Assets"] if a["Version"] == packed]
    for one in mine:
        if one["Type"] == "Delta":
            one["From"] = re.fullmatch(rf"{APP_ID}-(.+)-full\.nupkg", next(iter(before)))[1]
        if one["SHA256"].lower() != sum_of(out / one["FileName"]):
            raise SystemExit(f"清单里 {one['FileName']} 的校验值不对")
    if sorted(a["Type"] for a in mine) != (["Delta", "Full"] if before else ["Full"]):
        raise SystemExit(f"更新文件不全：{[a['FileName'] for a in mine]}")
    at.write_text(json.dumps({"Assets": mine}, indent=1), encoding="utf-8")
    keep = {at.name, f"{APP_ID}-{CHANNEL}-Setup.exe", *(a["FileName"] for a in mine)}
    for other in out.iterdir():
        if other.name not in keep:
            other.unlink()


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
        build(version, app, "duoyuli/Janus" if args.version else "", keys, secret)
        changed = notes(version)
        if changed:
            (app / "release-notes.md").write_text(changed, encoding="utf-8")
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
        describe(out, packed, before)
        if args.trial:
            for name, key in ((update_signing.SIGNATURE, "in-use.pem"), ("strange.sig", "stranger.pem")):
                (out / name).write_bytes(update_signing.signature(args.trial / key, (out / update_signing.MANIFEST).read_bytes()))
        size = sum(p.stat().st_size for p in app.rglob("*") if p.is_file())
    (out / f"{APP_ID}-{CHANNEL}-Setup.exe").rename(out / f"Janus-{version}-setup.exe")
    made = sorted(p for p in out.iterdir() if p.is_file())
    (out / "SHA256SUMS.txt").write_text("".join(f"{sum_of(p)}  {p.name}\n" for p in made), encoding="utf-8", newline="\n")
    print(f"装好后的程序 {size / 1e6:.0f} MB；产物在 {out}：")
    for p in made:
        print(f"  {p.name}  {p.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
