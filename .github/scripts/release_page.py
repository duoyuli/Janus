"""The page of a release on GitHub: what changed, then what to download for each platform that is out, how to install it, and what every file is for.
publish_release.py puts it there; the tests of the apps' updates show it to them, some with the Python of macOS (3.9)."""

import os

from release_files import LEGACY, MANIFEST, names

REPO = os.environ.get("GITHUB_REPOSITORY") or "duoyuli/Janus"
# What the table says of each platform: its name and what it asks for, Chinese and English.
NEEDS = {
    "mac": ("macOS", "macOS 15 以上，Apple 芯片（M 系列）<br>macOS 15 or later, Apple silicon (M series)"),
    "windows": ("Windows", "Windows 11；Arm 电脑经系统自带的 x64 转译运行<br>Windows 11; Arm PCs run it through Windows' own x64 translation"),
}
INSTALL = {
    "mac": (
        "打开下载的 DMG，把 Janus 拖进「应用程序」。安装包没有用 Apple 开发者证书签名，第一次打开时需要在「系统设置 › 隐私与安全性」中点「仍要打开」；之后可在应用内一键更新。macOS 的资源访问权限仍可能需要重新授权，可在「设置 › 权限」逐项处理。",
        "Open the DMG and drag Janus into Applications. The package is not signed with an Apple developer certificate, so on first launch choose Open Anyway under System Settings › Privacy & Security; later versions update inside the app. macOS resource permissions may still need renewed authorization; use Settings › Permissions to review them.",
    ),
    "windows": (
        "打开下载的安装程序，不需要管理员权限。安装包没有签名：浏览器拦下时选择保留；出现「Windows 已保护你的电脑」时点「更多信息」，再点「仍要运行」。之后可在应用内更新。",
        "Open the installer; no administrator rights are needed. It is not signed: if the browser holds it back, choose to keep it; if “Windows protected your PC” appears, choose More info, then Run anyway. Later versions update inside the app.",
    ),
}
BOTH = (
    "Node.js 已经打包在应用里，各种 Agent 的程序由 Janus 在用到时下载，不用另装。",
    "Node.js comes with the app, and Janus downloads each agent when it is first used, so there is nothing else to install.",
)
FIRST = (
    "第一次安装用下面的 Installer。已经装了 Janus 的，在应用里更新。",
    "To install Janus for the first time, use the Installer below. If you already have Janus, update inside the app.",
)
REST = (
    "名字以 Janus-Update 开头的附件都由应用自动下载，不用手动下。",
    "Janus downloads the files whose names start with Janus-Update by itself; you don't need them.",
)
CANDIDATE = (
    "这是测试版（RC）：只有在「设置 › 关于 › 更新」里选了「测试版」渠道的 Janus 会更新到它。",
    "This is a release candidate: only a Janus that follows the RC channel (Settings › About › Updates) updates to it.",
)
# What each file is for, by kind.
FOR = {
    "installer": ("第一次安装", "First installation"),
    "app": ("自动更新：Janus 本身", "Automatic update: Janus itself"),
    "node": ("自动更新：自带的 Node.js，变了才下载", "Automatic update: the Node.js inside, downloaded only when it changed"),
    "full": ("自动更新：完整的 Janus", "Automatic update: all of Janus"),
    "delta": ("自动更新：和上一版的差别", "Automatic update: what differs from the version before"),
}
LIST = ("自动更新：更新清单", "Automatic update: the list of update files")
OLD_LIST = ("自动更新：给旧版 Janus 看的更新清单", "Automatic update: the list for older versions of Janus")
SUMS = (
    "每个附件的 SHA256 显示在下方附件列表里。",
    "The SHA256 of every file is shown in the list of assets below.",
)


def body(version, platforms, files, said):
    """The release's text: what changed (`said`, from release_notes.py), and under a line what to download for the `platforms` that are out,
    whose `files` are there. An app shows only what stands above the line; one of 2026.12.28.1 or before looks for that line (`---`)."""
    there = [p for p in NEEDS if p in platforms]
    parts = [said, "---", "## 下载 / Download"]
    if "-rc." in version:
        parts.append("> " + "<br>".join(CANDIDATE))
    parts.append("<br>".join(FIRST))
    rows = ["| 平台 / Platform | 系统要求 / Requirements | 第一次安装用这个 / First installation |", "| --- | --- | --- |"]
    for platform in there:
        file = names(platform, version)["installer"]
        rows.append(f"| {' | '.join(NEEDS[platform])} | [{file}](https://github.com/{REPO}/releases/download/v{version}/{file}) |")
    parts += ["\n".join(rows), "<br>".join(REST), "<details><summary>安装说明和附件用途 / Installation and files</summary>", *BOTH]
    for platform in there:
        parts += [f"**{NEEDS[platform][0]}**", *INSTALL[platform]]
    uses = [(file, FOR[kind]) for platform in there for kind, file in names(platform, version).items()]
    uses += [(MANIFEST, LIST), *((file, OLD_LIST) for platform in there for file in LEGACY[platform][::-1])]
    rows = ["| 附件 / File | 用途 / What it is for |", "| --- | --- |", *(f"| `{file}` | {'<br>'.join(use)} |" for file, use in uses if file in files)]
    return "\n\n".join([*parts, "**附件 / Files**", "\n".join(rows), "<br>".join(SUMS), "</details>"])
