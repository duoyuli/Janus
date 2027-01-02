"""The page of a release on GitHub: what changed, then what to download for each platform that is out.
publish_release.py puts it there; the tests of the apps' updates show it to them, some with the Python of macOS (3.9)."""

import os

from release_files import names

REPO = os.environ.get("GITHUB_REPOSITORY") or "duoyuli/Janus"
# What the table says of each platform: its name and what it asks for, Chinese and English.
NEEDS = {
    "mac": ("macOS", "macOS 15 以上，Apple 芯片（M 系列）<br>macOS 15 or later, Apple silicon (M series)"),
    "windows": ("Windows", "Windows 11；Arm 电脑经系统自带的 x64 转译运行<br>Windows 11; Arm PCs run it through Windows' own x64 translation"),
}
CANDIDATE = (
    "这是测试版（RC）：只有在「设置 › 通用」最上面的更新方式里选了「测试版」渠道的 Janus 会更新到它。",
    "This is a release candidate: only a Janus that follows the RC channel (how it updates, at the top of Settings › General) updates to it.",
)


def body(version, platforms, said):
    """The release's text: what changed (`said`, from release_notes.py), and under a line what to download for the `platforms` that are out.
    An app shows only what stands above the line; one of 2026.12.28.1 or before looks for that line (`---`)."""
    parts = [said, "---", "## 下载 / Download"]
    if "-rc." in version:
        parts.append("> " + "<br>".join(CANDIDATE))
    rows = ["| 平台 / Platform | 系统要求 / Requirements | 安装用这个 / Installation |", "| --- | --- | --- |"]
    for platform in (p for p in NEEDS if p in platforms):
        file = names(platform, version)["installer"]
        rows.append(f"| {' | '.join(NEEDS[platform])} | [{file}](https://github.com/{REPO}/releases/download/v{version}/{file}) |")
    return "\n\n".join([*parts, "\n".join(rows)])
