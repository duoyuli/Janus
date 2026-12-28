"""下载安装 Windows 虚拟机要用的文件，核对 SHA-256。

大文件分段并行下载：微软和 Fedora 的服务器对单个连接限速。中断后重新运行会接着下。
"""

import concurrent.futures
import hashlib
import subprocess
from pathlib import Path

SEGMENTS = 16

# 名字 → (地址, SHA-256)。Git、OpenSSH 的摘要取自 GitHub 发布页，固件的取自 Debian 的软件包索引；
# virtio-win 的发布目录只给 RPM 的 MD5，这里的摘要是下载后自己算的，驱动另由 Windows 核对签名。
FILES = {
    "git-arm64.exe": (
        "https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.2/Git-2.56.1.2-arm64.exe",
        "5ff5bb442ad5cfead030b4a3e490dc7e7d74b83f3a6b1ed85c8e66529c36cbff",
    ),
    "openssh-arm64.msi": (
        "https://github.com/PowerShell/Win32-OpenSSH/releases/download/10.4.0.0p1-Preview/OpenSSH-ARM64-v10.4.0.0.msi",
        "75fa139d8975eedb706d9180f454e2148af09d417692825f383fe00610b00e21",
    ),
    "aavmf.deb": (
        "https://deb.debian.org/debian/pool/main/e/edk2/qemu-efi-aarch64_2025.02-8+deb13u1_all.deb",
        "a00b2411a79c8aeafd95a7c868ac3cd1aab592f1af9fff965f02d81a625276ed",
    ),
    "virtio-win.iso": (
        "https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/archive-virtio/virtio-win-0.1.302-1/virtio-win-0.1.302.iso",
        "303f7ae40dad495d6ae474fdc571df58958a4dbc5c37a522d80f9a203867949d",
    ),
}

# 地址由微软下载页现生成，24 小时有效，所以要自己从页面取：
# https://www.microsoft.com/software-download/windows11arm64 ，语言选「简体中文」。
WINDOWS_ISO = "windows11-arm64-zh-cn.iso"
WINDOWS_SHA256 = "cd573df724862300895d0f5d0836e663756d22cc4e964c752efdc05b4fc09e8b"


def sha256(path: Path) -> str:
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def _curl(url: str, *args: str) -> str:
    # 地址经标准输入交给 curl：微软的地址带签名，不出现在进程列表里。
    done = subprocess.run(
        ["curl", "-sfL", "--retry", "8", "--retry-all-errors", "-K", "-", *args],
        input=f'url = "{url}"\n', capture_output=True, text=True, check=False,
    )
    if done.returncode:
        raise SystemExit(f"下载失败（curl {done.returncode}）：{url.split('?')[0]}")
    return done.stdout


def _segment(url: str, path: Path, start: int, end: int) -> None:
    while (have := path.stat().st_size if path.exists() else 0) < end - start:
        with path.open("ab") as out:
            subprocess.run(
                ["curl", "-sfL", "--speed-limit", "1000", "--speed-time", "30", "-K", "-",
                 "-r", f"{start + have}-{end - 1}"],
                input=f'url = "{url}"\n'.encode(), stdout=out, check=False,
            )
        if path.stat().st_size == have:
            raise SystemExit(f"下载没有进展：{url.split('?')[0]}")


def download(url: str, target: Path, expected: str) -> None:
    if target.exists():
        return
    head = _curl(url, "-I").lower()
    size = int([line for line in head.splitlines() if line.startswith("content-length:")][-1].split(":")[1])
    parts = target.with_name(target.name + ".parts")
    parts.mkdir(exist_ok=True)
    edges = [size * index // SEGMENTS for index in range(SEGMENTS + 1)]
    jobs = [(parts / f"{index:02}", edges[index], edges[index + 1]) for index in range(SEGMENTS)]
    print(f"下载 {target.name}（{size / 1e9:.2f} GB）", flush=True)
    with concurrent.futures.ThreadPoolExecutor(SEGMENTS) as pool:
        list(pool.map(lambda job: _segment(url, *job), jobs))
    whole = parts / "whole"
    with whole.open("wb") as out:
        for path, _, _ in jobs:
            with path.open("rb") as part:
                while chunk := part.read(1 << 22):
                    out.write(chunk)
            path.unlink()
    actual = sha256(whole)
    if expected and actual != expected:
        raise SystemExit(f"{target.name} 的 SHA-256 不对：{actual}")
    whole.rename(target)
    parts.rmdir()
    print(f"{target.name} {actual}", flush=True)


def fetch(downloads: Path, windows_url: str | None) -> None:
    downloads.mkdir(parents=True, exist_ok=True)
    for name, (url, expected) in FILES.items():
        download(url, downloads / name, expected)
    if not (downloads / WINDOWS_ISO).exists():
        if not windows_url:
            raise SystemExit(
                "还缺 Windows 镜像：在 https://www.microsoft.com/software-download/windows11arm64 选简体中文，"
                "把下载地址存进一个文件，再加 --iso-url-file <文件>"
            )
        download(windows_url, downloads / WINDOWS_ISO, WINDOWS_SHA256)
