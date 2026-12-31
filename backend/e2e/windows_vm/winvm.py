#!/usr/bin/env python3
"""一台不开界面的 Windows 11 Arm64 虚拟机：QEMU 加 Hypervisor.framework，经 SSH 使用。

用真实账号跑任务、看界面、试中文输入法、测首次安装；Janus 的测试也在它的一份副本里跑（janus_tests.py）。
全部文件在 vm_home.py 给出的目录里：`clean/` 是只读的干净快照，`work/` 是在它上面的改动，
还原就是丢掉 `work/`。SSH 和远程画面只监听 127.0.0.1。

`--copy 名字` 换成一份自己的副本（`copies/名字/`）：装自己的工具，`save` 之后还原到装好的样子，不影响干净的那份和
别人的副本。同一时间只有一台在运行，不论是哪一份；`start --wait` 排队。

    winvm.py build --iso-url-file <文件>   # 第一次：下载、安装、做干净快照
    winvm.py start | stop | status | reset | verify | remove
    winvm.py --copy <名字> new | save | start | …   # 自己的副本；remove 只删这一份
    winvm.py ssh [--admin] [命令…]
    winvm.py put <本机路径> [虚拟机里的路径] | get <虚拟机里的路径> <本机路径>   # 不含凭据的文件
    winvm.py window                       # 用系统自带的「屏幕共享」打开画面
    winvm.py open <程序> [参数…]           # 在普通用户的桌面上打开程序
    winvm.py give <本机路径> [--to 目录]   # 只给普通用户；take-back 删掉并核对
"""

import argparse
import base64
import contextlib
import fcntl
import json
import os
import re
import secrets
import shutil
import signal
import socket
import string
import subprocess
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]

import fetch  # noqa: E402
from vm_home import vm_home  # noqa: E402

HOME = Path(vm_home("windows"))
DOWNLOADS, FIRMWARE, BUILDING, CLEAN, WORK, RUN = (
    HOME / name for name in ("downloads", "firmware", "building", "clean", "work", "run"))
# 选中的副本（`choose`）；没选就是干净快照上的 `work/`。`SAVED` 是副本存下来的样子。
COPY, COPIES, SAVED = None, HOME / "copies", None
KEY, SECRETS, GIVEN = HOME / "ssh/key", HOME / "passwords.json", WORK / "given.json"
SSH_PORT, VNC_PORT = 52222, 5977
MEMORY_GB, CPUS, DISK_GB = 8, 6, 80
# 启动后至少给本机留这么多，免得挤掉正在跑的测试。
SPARE_GB = 6
# 不排队的命令等锁的上限，秒。排队的每两秒看一次有没有空出来，看的时候也拿着锁，不到一秒就放开。
LOCK_SECONDS = 15
ADMIN, USER = "vmadmin", "tester"


def fail(text):
    raise SystemExit(text)


def choose(name):
    global COPY, WORK, SAVED, GIVEN
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,30}", name):
        fail("副本的名字只能用小写字母、数字和连字符")
    # 和 `clean/`、`saved/` 的相对位置写在磁盘文件里，两层目录的深度不能变。
    COPY, WORK, SAVED = name, COPIES / name / "work", COPIES / name / "saved"
    GIVEN = WORK / "given.json"


def copies():
    return sorted(path.name for path in COPIES.iterdir()) if COPIES.exists() else []


# ---- 进程 ----

def alive(name):
    """run/<name>.pid 里的进程还是不是我们启动的那个；进程号可能已被别的程序用上。"""
    try:
        pid = int((RUN / f"{name}.pid").read_text())
    except (FileNotFoundError, ValueError):
        return None
    command = subprocess.run(["ps", "-o", "command=", "-p", str(pid)], capture_output=True, text=True).stdout
    return pid if str(HOME) in command else None


def leftovers():
    """命令行里带着这台虚拟机目录的 qemu 和 swtpm。"""
    listing = subprocess.run(["ps", "-axo", "pid=,command="], capture_output=True, text=True).stdout
    return [line.strip()[:120] for line in listing.splitlines()
            if str(HOME) in line and re.match(r"\s*\d+ \S*(qemu-system|swtpm)", line)]


def running():
    """正在运行的是哪一份、谁在用；没有运行时是 None。"""
    if not alive("qemu"):
        return None
    with contextlib.suppress(FileNotFoundError):
        return json.loads((RUN / "machine.json").read_text())
    return {"copy": None, "for": ""}


def described(machine):
    return (f"副本 {machine['copy']}" if machine["copy"] else "没有用副本的那份") + (f"，{machine['for']} 在用" if machine["for"] else "")


def ours():
    """正在运行的不是选中的这一份时停下：不停掉、不改动别人正在用的。"""
    machine = running()
    if machine and machine["copy"] != COPY:
        fail(f"正在运行的是{described(machine)}，不是你选的这份")
    return bool(machine)


def available_gb(text=None):
    """马上能拿来用的内存：空着的，加上文件的缓存。缓存不分用得多不多都能让出来，程序自己的内存只能压缩或换出，不算。"""
    text = text or subprocess.run(["vm_stat"], capture_output=True, text=True).stdout
    page = int(re.search(r"page size of (\d+)", text)[1])
    pages = {name: int(count) for name, count in re.findall(r"^([\w -]+):\s+(\d+)", text, re.M)}
    return (pages["Pages free"] + pages["File-backed pages"]) * page / 2**30


# ---- QMP ----

class Qmp:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(20)
        self.socket.connect(str(RUN / "qmp.sock"))
        self.stream = self.socket.makefile("rw")
        self.stream.readline()
        self.do("qmp_capabilities")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        # 两个都关才真的断开；QEMU 同时只接一个控制连接。
        self.stream.close()
        self.socket.close()

    def do(self, command, **arguments):
        self.stream.write(json.dumps({"execute": command, "arguments": arguments}) + "\n")
        self.stream.flush()
        while True:
            reply = json.loads(self.stream.readline() or fail("虚拟机的控制通道断了"))
            if "error" in reply:
                fail(f"{command}：{reply['error']['desc']}")
            if "return" in reply:
                return reply["return"]

    def keys(self, *codes):
        self.do("send-key", keys=[{"type": "qcode", "data": code} for code in codes])

    def type(self, text):
        # 美式键盘；中文要靠虚拟机里的输入法。
        plain = dict(zip(" \n-=.,/\\;'`[]", ("spc", "ret", "minus", "equal", "dot", "comma", "slash", "backslash",
                                            "semicolon", "apostrophe", "grave_accent", "bracket_left", "bracket_right")))
        shifted = dict(zip('_+><?|:"~{}!@#$%^&*()', [plain[char] for char in "-=.,/\\;'`[]"] + list("1234567890")))
        for char in text:
            if char in shifted or char.isupper():
                self.keys("shift", shifted.get(char, char.lower()))
            else:
                self.keys(plain.get(char, char))
            time.sleep(0.05)

    def click(self, x, y, width, height):
        def event(kind, data):
            self.do("input-send-event", events=[{"type": kind, "data": item} for item in data])
        event("abs", [{"axis": "x", "value": x * 32767 // width}, {"axis": "y", "value": y * 32767 // height}])
        for down in (True, False):
            time.sleep(0.05)
            event("btn", [{"button": "left", "down": down}])


# ---- SSH ----

def ssh_options():
    return ["-F", "/dev/null", "-i", str(KEY), "-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes",
            "-o", f'UserKnownHostsFile="{HOME / "ssh/known_hosts"}"', "-o", "StrictHostKeyChecking=accept-new",
            "-o", "ConnectTimeout=15", "-o", "LogLevel=ERROR"]


def ssh(user, *command, **kwargs):
    return subprocess.run(["ssh", *ssh_options(), "-p", str(SSH_PORT), f"{user}@127.0.0.1", *command], **kwargs)


def scp(user, source, target):
    copy(str(source), f"{user}@127.0.0.1:{target}")


def copy(source, target):
    """虚拟机忙的时候会接不上（255）；重传一遍没有坏处。"""
    for left in (2, 1, 0):
        code = subprocess.run(["scp", "-q", "-r", *ssh_options(), "-P", str(SSH_PORT), source, target]).returncode
        if code == 0:
            return
        if code != 255 or not left:
            fail(f"没能传文件（{code}）：{source} → {target}")
        time.sleep(3)


def powershell(user, script, **kwargs):
    # 输出统一成 UTF-8；中文 Windows 默认是 GBK。
    script = ("$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;"
              "$ErrorActionPreference='Stop';" + script)
    encoded = base64.b64encode(script.encode("utf-16-le")).decode()
    done = ssh(user, "powershell", "-NoProfile", "-EncodedCommand", encoded, capture_output=True, text=True, **kwargs)
    if done.returncode:
        fail(f"虚拟机里的命令失败（{done.returncode}）：{done.stdout}{done.stderr}")
    return done.stdout.strip()


def on_desktop(program, *arguments):
    """在普通用户的桌面上打开程序。经 SSH 直接启动的程序没有桌面，窗口显示不出来。"""
    argument = f"-Argument {quoted(' '.join(arguments))}" if arguments else ""
    powershell(ADMIN, f"""$action = New-ScheduledTaskAction -Execute {quoted(program)} {argument}
        $who = New-ScheduledTaskPrincipal -UserId {USER} -LogonType Interactive -RunLevel Limited
        $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -ExecutionTimeLimit 0
        Register-ScheduledTask janus-open -Action $action -Principal $who -Settings $set -Force | Out-Null
        Start-ScheduledTask janus-open; Start-Sleep 1; Unregister-ScheduledTask janus-open -Confirm:$false""")


def quoted(path):
    return "'" + path.replace("'", "''") + "'"


def wait_ssh(user, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if not alive("qemu"):
            fail(f"QEMU 退出了，见 {RUN / 'qemu.log'}")
        with contextlib.suppress(subprocess.TimeoutExpired):
            if ssh(user, "exit", "0", capture_output=True, timeout=20).returncode == 0:
                return
        time.sleep(0.5)
    fail(f"{seconds} 秒内没有连上 SSH")


# ---- 启动和停止 ----

# 固件和启动画面只会画在 ramfb 上，它最高 1024×768；进了 Windows 后桌面只用 virtio-gpu 这一块。
SCREEN = (1440, 900)
DISPLAY = ("ramfb", f"virtio-gpu-pci,id=gpu,xres={SCREEN[0]},yres={SCREEN[1]}")


def launch(folder, display=DISPLAY, extra=(), internet=True, memory=MEMORY_GB, cpus=CPUS, holder=""):
    if machine := running():
        fail(f"已经在运行：{described(machine)}")
    if left := leftovers():
        fail("还有上次留下的进程：\n" + "\n".join(left))
    free = available_gb()
    if free < memory + SPARE_GB:
        fail(f"本机可用内存 {free:.1f} GB，启动要 {memory} GB 并留出 {SPARE_GB} GB")
    shutil.rmtree(RUN, ignore_errors=True)
    RUN.mkdir(mode=0o700)
    (RUN / "machine.json").write_text(json.dumps({"copy": COPY, "for": holder}, ensure_ascii=False))
    subprocess.run(
        ["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={folder / 'tpm'}", "--ctrl", f"type=unixio,path={RUN / 'tpm.sock'}",
         "--terminate", "--daemon", "--pid", f"file={RUN / 'swtpm.pid'}"], check=True)
    command = [
        "qemu-system-aarch64", "-name", "janus-windows", "-nodefaults", "-no-user-config",
        "-M", "virt,gic-version=3", "-accel", "hvf", "-cpu", "host", "-smp", str(cpus), "-m", f"{memory}G",
        "-drive", f"if=pflash,format=raw,readonly=on,file={FIRMWARE / 'code.fd'}",
        "-drive", f"if=pflash,format=raw,file={folder / 'vars.fd'}",
        "-chardev", f"socket,id=tpm,path={RUN / 'tpm.sock'}", "-tpmdev", "emulator,id=tpm0,chardev=tpm",
        # ppi 要映射一段 4K 的内存，Apple 芯片的页是 16K，开着 QEMU 起不来。代价是 Windows 自己用 TPM 时报错（事件 15）。
        "-device", "tpm-tis-device,tpmdev=tpm0,ppi=off",
        "-drive", f"if=none,id=disk,file={folder / 'disk.qcow2'},discard=unmap,detect-zeroes=unmap",
        "-device", "nvme,drive=disk,serial=janus,bootindex=2",
        "-netdev", f"user,id=net,restrict={'off' if internet else 'on'},hostfwd=tcp:127.0.0.1:{SSH_PORT}-:22", "-device", "virtio-net-pci,netdev=net,romfile=",
        "-device", "qemu-xhci", "-device", "usb-kbd", "-device", "usb-tablet", *[item for device in display for item in ("-device", device)],
        "-display", "none", "-vnc", f"127.0.0.1:{VNC_PORT - 5900},password=on" + (",display=gpu" if len(display) > 1 else ""),
        "-qmp", f"unix:{RUN / 'qmp.sock'},server=on,wait=off", "-rtc", "base=utc", *extra,
    ]
    with (RUN / "qemu.log").open("wb") as log:
        process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    (RUN / "qemu.pid").write_text(str(process.pid))
    for _ in range(100):
        if process.poll() is not None:
            fail(f"QEMU 没能启动：{(RUN / 'qemu.log').read_text()}")
        with contextlib.suppress(OSError), Qmp():
            return
        time.sleep(0.1)
    fail("QEMU 的控制通道没有打开")


def wait_gone(seconds):
    end = time.monotonic() + seconds
    while leftovers():
        if time.monotonic() > end:
            return False
        time.sleep(0.3)
    return True


def halt(force=False):
    close_window()
    if not alive("qemu"):
        if left := leftovers():
            fail("QEMU 不在了，但还有进程：\n" + "\n".join(left))
        return
    if not force:
        with contextlib.suppress(subprocess.TimeoutExpired):
            ssh(ADMIN, "shutdown", "/s", "/t", "0", capture_output=True, timeout=15)
        if wait_gone(90):
            return
        fail("Windows 90 秒内没有关机；可以用 stop --force 直接断电")
    for name in ("qemu", "swtpm"):
        if pid := alive(name):
            with contextlib.suppress(ProcessLookupError):
                os.kill(pid, signal.SIGTERM)
    if not wait_gone(10):
        fail("进程没有退出：\n" + "\n".join(leftovers()))


# ---- 准备 ----

def random_password():
    # 末尾固定一段，保证满足 Windows 的复杂度要求。
    return "".join(secrets.choice(string.ascii_letters + string.digits) for _ in range(20)) + "aA1"


def prepare():
    for tool in ("qemu-system-aarch64", "swtpm"):
        if not shutil.which(tool):
            fail("先运行 brew install qemu swtpm")
    if not KEY.exists():
        KEY.parent.mkdir(mode=0o700, exist_ok=True)
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "janus-windows-vm", "-f", str(KEY)], check=True)
    if not SECRETS.exists():
        with open(os.open(SECRETS, os.O_CREAT | os.O_WRONLY, 0o600), "w") as file:
            json.dump({ADMIN: random_password(), USER: random_password()}, file)
    if not FIRMWARE.exists():
        # Debian 的 AAVMF：Homebrew 的 QEMU 自带的 Arm 固件没有安全启动，Windows 11 要求有。
        unpack = HOME / "firmware.new"
        shutil.rmtree(unpack, ignore_errors=True)
        unpack.mkdir()
        subprocess.run(["tar", "-xf", str(DOWNLOADS / "aavmf.deb"), "-C", str(unpack), "data.tar.xz"], check=True)
        subprocess.run(["tar", "-xf", str(unpack / "data.tar.xz"), "-C", str(unpack), "./usr/share/AAVMF"], check=True)
        source = unpack / "usr/share/AAVMF"
        shutil.copyfile(source / "AAVMF_CODE.secboot.fd", unpack / "code.fd")
        shutil.copyfile(source / "AAVMF_VARS.ms.fd", unpack / "vars.fd")
        shutil.rmtree(unpack / "usr")
        (unpack / "data.tar.xz").unlink()
        unpack.rename(FIRMWARE)


@contextlib.contextmanager
def mounted(image):
    point = HOME / "mnt"
    point.mkdir(exist_ok=True)
    subprocess.run(["hdiutil", "attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint", str(point), str(image)], check=True)
    try:
        yield point
    finally:
        subprocess.run(["hdiutil", "detach", "-quiet", str(point)], check=True)
        point.rmdir()


def answer_disc(folder, index):
    """应答文件、网卡驱动、SSH 服务和公钥，做成第二张光盘。里面有一次性的管理员密码，装完就删。"""
    disc = folder / "disc"
    files = disc / "janus"
    files.mkdir(parents=True)
    text = (HERE / "autounattend.xml").read_text()
    text = text.replace("@ADMIN_PASSWORD@", random_password()).replace("@IMAGE_INDEX@", str(index))
    (disc / "autounattend.xml").write_text(text)
    (files / "specialize.cmd").write_bytes((HERE / "specialize.cmd").read_text().replace("\n", "\r\n").encode("ascii"))
    shutil.copyfile(HERE / "sshd_config", files / "sshd_config")
    shutil.copyfile(f"{KEY}.pub", files / "id.pub")
    shutil.copyfile(DOWNLOADS / "openssh-arm64.msi", files / "openssh.msi")
    with mounted(DOWNLOADS / "virtio-win.iso") as point:
        (files / "netkvm").mkdir()
        for kind in ("inf", "cat", "sys"):
            shutil.copyfile(point / f"NetKVM/w11/ARM64/netkvm.{kind}", files / f"netkvm/netkvm.{kind}")
        # inf 里还引用了这两个程序，缺了驱动装不上。
        for name in ("netkvmco.exe", "netkvmp.exe"):
            shutil.copyfile(point / "NetKVM/w11/ARM64" / name, files / "netkvm" / name)
    image = folder / "answer.iso"
    subprocess.run(["hdiutil", "makehybrid", "-quiet", "-iso", "-joliet", "-udf", "-default-volume-name", "JANUS",
                    "-o", str(image), str(disc)], check=True)
    shutil.rmtree(disc)
    return image


def install(index):
    folder = BUILDING
    if folder.exists():
        fail(f"上次在装 Windows 时断了，接不上：停掉虚拟机、删掉 {folder} 再来")
    (folder / "tpm").mkdir(parents=True)
    # 新装的系统主机密钥也是新的。
    (HOME / "ssh/known_hosts").unlink(missing_ok=True)
    shutil.copyfile(FIRMWARE / "vars.fd", folder / "vars.fd")
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", str(folder / "disk.qcow2"), f"{DISK_GB}G"], check=True)
    answer = answer_disc(folder, index)
    # USB 光驱读得慢（约 5 MB/s），但接 AHCI 的话这个固件没有驱动，启动不了。
    cds = []
    for name, path, boot in (("win", DOWNLOADS / fetch.WINDOWS_ISO, ",bootindex=1"), ("answer", answer, "")):
        cds += ["-drive", f"if=none,id={name},media=cdrom,readonly=on,file={path}", "-device", f"usb-storage,drive={name}{boot}"]
    # 安装程序没有 virtio-gpu 的驱动。
    # 不让它上外网：安装收尾时能上网的话，Windows 会先更新再重启，时机不定，还会清掉自动登录的设置。
    launch(folder, ("ramfb",), cds, internet=False)
    # 光盘启动时问「按任意键」；只在开头这十几秒按，重启后按就会又进安装程序。
    with Qmp() as qmp:
        for _ in range(12):
            qmp.keys("ret")
            time.sleep(1)
    print("正在安装 Windows，约半小时；进度用 shot 看", flush=True)
    wait_ssh(ADMIN, 5400)


def wait_setup_done(seconds):
    """SSH 服务在安装收尾之前就起来了。收尾由临时账户 defaultuser0 做，它停用、界面进程也没了才算完；中途还会重启。

    不看 CloudExperienceHostBroker：它在会话 0 里，装完也一直开着。
    """
    script = (r"$setup = Get-ItemProperty HKLM:\SYSTEM\Setup; $temp = Get-LocalUser defaultuser0 -ErrorAction SilentlyContinue;"
              r"$busy = Get-Process WWAHost, msoobe, windeploy -ErrorAction SilentlyContinue;"
              r"-not ($setup.SystemSetupInProgress -or $setup.OOBEInProgress -or ($temp -and $temp.Enabled) -or $busy)")
    end, calm = time.monotonic() + seconds, 0
    while calm < 6:
        if time.monotonic() > end:
            fail("安装没有收尾，用 shot 看停在哪里")
        try:
            calm = calm + 1 if powershell(ADMIN, script, timeout=30) == "True" else 0
        except (SystemExit, subprocess.TimeoutExpired):
            calm = 0
        time.sleep(5)


def provision():
    folder = BUILDING
    if not alive("qemu"):
        launch(folder, internet=False)
    wait_ssh(ADMIN, 300)
    wait_setup_done(1800)
    script = folder / "provision.ps1"
    # PowerShell 5 要有 BOM 才按 UTF-8 读。
    script.write_text((HERE / "provision.ps1").read_text(), encoding="utf-8-sig")
    scp(ADMIN, script, "C:/Windows/Temp/provision.ps1")
    scp(ADMIN, DOWNLOADS / "git-arm64.exe", "C:/Windows/Temp/git.exe")
    driver = folder / "viogpudo"
    driver.mkdir(exist_ok=True)
    with mounted(DOWNLOADS / "virtio-win.iso") as point:
        for source in (point / "viogpudo/w11/ARM64").iterdir():
            if source.suffix != ".pdb":
                shutil.copyfile(source, driver / source.name)
    scp(ADMIN, driver, "C:/Windows/Temp/viogpudo")
    shutil.rmtree(driver)
    passwords = json.loads(SECRETS.read_text())
    done = ssh(ADMIN, "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r"C:\Windows\Temp\provision.ps1",
               input=f"{passwords[USER]}\n{passwords[ADMIN]}\n", capture_output=True, text=True, errors="replace")
    if "provisioned" not in done.stdout:
        fail(f"配置没有完成：{done.stdout}{done.stderr}")
    powershell(ADMIN, r"Remove-Item C:\Windows\Temp\provision.ps1")
    script.unlink()
    halt()
    (folder / "answer.iso").unlink(missing_ok=True)


def first_login():
    halt()
    launch(BUILDING)
    wait_ssh(USER, 300)
    # 中国区的 Windows 在每个用户首次登录时要求同意「个人数据跨境传输」，不同意就进不了桌面；它由 WWAHost 显示。
    powershell(ADMIN, "$end = (Get-Date).AddMinutes(3);"
                      "while (-not (Get-Process explorer -ErrorAction SilentlyContinue)) {"
                      " if ((Get-Date) -gt $end) { throw '普通用户没有自动登录' }; Start-Sleep 2 }; Start-Sleep 45")
    for _ in range(12):
        if powershell(ADMIN, "[bool](Get-Process WWAHost -ErrorAction SilentlyContinue)") != "True":
            break
        print("同意首次登录的「个人数据跨境传输」页", flush=True)
        with Qmp() as qmp:
            qmp.keys("ret")
        time.sleep(10)
    else:
        fail("普通用户没有进到桌面，用 shot 看")
    on_desktop("displayswitch.exe", "/internal")
    # 首次登录还要装自带应用，等它安静下来再做快照。最后把已删除的数据块也清掉。
    time.sleep(120)
    powershell(ADMIN, "Optimize-Volume C -ReTrim")


def seal():
    halt()
    folder = BUILDING
    print("压实磁盘文件", flush=True)
    subprocess.run(["qemu-img", "convert", "-O", "qcow2", str(folder / "disk.qcow2"), str(folder / "compact.qcow2")], check=True)
    (folder / "compact.qcow2").replace(folder / "disk.qcow2")
    (folder / "sha256").write_text(fetch.sha256(folder / "disk.qcow2"))
    (folder / "stage").unlink()
    folder.rename(CLEAN)
    for path in CLEAN.rglob("*"):
        if path.is_file():
            path.chmod(0o400)
    renew()


def renew():
    """丢掉 work/，在干净快照上新建一层；副本存过的话，在存下来的那层上。"""
    below = SAVED if SAVED and SAVED.exists() else CLEAN
    shutil.rmtree(WORK, ignore_errors=True)
    (WORK / "tpm").mkdir(parents=True, mode=0o700)
    for source in [below / "vars.fd", *(below / "tpm").iterdir()]:
        target = WORK / source.relative_to(below)
        shutil.copyfile(source, target)
        target.chmod(0o600)
    # 快照写成相对这层的路径：整个目录换了地方，两层仍连得上。
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-F", "qcow2", "-b", os.path.relpath(below / "disk.qcow2", WORK),
                    str(WORK / "disk.qcow2")], check=True)


# ---- 命令 ----

def build(args):
    if CLEAN.exists():
        fail("已经有干净快照了；要重做先运行 remove")
    fetch.fetch(DOWNLOADS, args.iso_url_file.read_text().strip() if args.iso_url_file else None)
    prepare()
    # 每步做完记一笔，出错后重新运行 build 就从断的那步接着走，不用重装。
    stage = BUILDING / "stage"
    done = int(stage.read_text()) if stage.exists() else 0
    for number, step in enumerate((lambda: install(args.image_index), provision, first_login), 1):
        if number > done:
            step()
            stage.write_text(str(number))
    seal()
    print("干净快照做好了")


def new(_):
    if not COPY:
        fail("要用 --copy 给副本起个名字")
    if not CLEAN.exists():
        fail("还没有虚拟机，先运行 build")
    if WORK.parent.exists():
        fail(f"副本 {COPY} 已经有了")
    renew()
    print(f"副本 {COPY} 建好了，现在和干净的那份一样")


def save(_):
    """把副本现在的样子存下来，以后 reset 回到这里。"""
    if not COPY:
        fail("干净的那份不能改，要用 --copy 选一份副本")
    if not WORK.exists():
        fail(f"没有副本 {COPY}，先运行 --copy {COPY} new")
    if ours():
        fail("先停掉它再存")
    if given := given_paths():
        fail(f"里面还有用 give 放进去的：{'、'.join(given)}。凭据不能存进副本：先 reset，重新装好工具再存")
    if SAVED.exists():
        for path in SAVED.rglob("*"):
            path.chmod(0o700 if path.is_dir() else 0o600)
        subprocess.run(["qemu-img", "commit", "-q", str(WORK / "disk.qcow2")], check=True)
        for source in [WORK / "vars.fd", *(WORK / "tpm").iterdir()]:
            shutil.copyfile(source, SAVED / source.relative_to(WORK))
    else:
        GIVEN.unlink(missing_ok=True)
        WORK.rename(SAVED)
    for path in SAVED.rglob("*"):
        if path.is_file():
            path.chmod(0o400)
    renew()
    print(f"存好了，副本 {COPY} 以后还原到现在的样子")


def start(args):
    if not CLEAN.exists():
        fail("还没有虚拟机，先运行 build")
    if not WORK.exists():
        fail(f"没有副本 {COPY}，先运行 --copy {COPY} new")
    began = time.monotonic()
    # 先看，别人开着的不能停。
    if machine := running():
        fail(f"已经在运行：{described(machine)}")
    try:
        launch(WORK, memory=args.memory, cpus=args.cpus, holder=args.holder)
        wait_ssh(USER, 180)
        close_welcome()
    except BaseException:
        # 开了机却用不了：没有人会来停它，后面的人一直排队。锁还在手里，停的一定是自己刚开的这台。
        halt(force=True)
        raise
    print(f"可以用了，启动用了 {time.monotonic() - began:.1f} 秒")


def close_welcome():
    """关掉 Windows 的「入门」窗口。它登录后自己打开一次，还原后又是第一次；盖在最前面，按键都到它那里。桌面出来一秒左右它就启动，忙的时候更晚：
    等它出来，最多三十秒，一直没有也行。"""
    powershell(ADMIN, """$end = (Get-Date).AddSeconds(60)
        while (-not (Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -lt (Get-Date).AddSeconds(-5) })) {
            if ((Get-Date) -gt $end) { throw '桌面没有出来' }; Start-Sleep -Milliseconds 500 }
        $end = (Get-Date).AddSeconds(30)
        while (-not (Get-Process WebExperienceHostApp -ErrorAction SilentlyContinue) -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 500 }
        Get-Process WebExperienceHostApp -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        # 最后一条命令没找到东西，PowerShell 就以 1 退出。
        exit 0""")


def stop(args):
    began = time.monotonic()
    halt(args.force)
    print(f"已停止，用了 {time.monotonic() - began:.1f} 秒，没有残留进程")
    if args.reset:
        reset(args)


def status(_):
    pid = alive("qemu")
    print(f"运行中：{described(running())}" if pid else "没有运行")
    if pid:
        print(subprocess.run(["ps", "-o", "pid,%cpu,rss,etime,comm", "-p", f"{pid},{alive('swtpm') or pid}"],
                             capture_output=True, text=True).stdout.strip())
    for path in (DOWNLOADS, CLEAN, HOME / "work", *(COPIES / name for name in copies())):
        if path.exists():
            print(subprocess.run(["du", "-sh", str(path)], capture_output=True, text=True).stdout.strip())
    if given := given_paths():
        print("普通用户那里还有传进去的：" + "、".join(given))


def reset(_):
    if not WORK.exists() and COPY:
        fail(f"没有副本 {COPY}")
    machine = running()
    if machine and machine["copy"] == COPY:
        halt(force=True)
    renew()
    print("已还原到存下来的样子" if SAVED and SAVED.exists() else "已还原到干净快照")


def verify(_):
    ok = fetch.sha256(CLEAN / "disk.qcow2") == (CLEAN / "sha256").read_text()
    print("干净快照没有变" if ok else fail("干净快照变了，用 remove 删掉后重做"))


def remove(args):
    if COPY:
        if COPY not in copies():
            fail(f"没有副本 {COPY}")
        if ours():
            halt(force=True)
        shutil.rmtree(COPIES / COPY)
        print(f"已删除副本 {COPY}")
        return
    if left := copies():
        fail(f"还有别人的副本：{'、'.join(left)}。它们离不开干净快照，确认都不要了，用 --copy <名字> remove 逐个删掉再来")
    halt(force=True)
    for path in list(HOME.iterdir()):
        if args.keep_downloads and path == DOWNLOADS:
            continue
        shutil.rmtree(path) if path.is_dir() else path.unlink()
    if args.keep_downloads:
        print(f"已删除，只留下 {DOWNLOADS}")
    else:
        HOME.rmdir()
        print(f"已删除 {HOME}")


def viewers():
    found = subprocess.run(["pgrep", "-x", "Screen Sharing"], capture_output=True, text=True).stdout
    return {int(pid) for pid in found.split()}


def close_window():
    with contextlib.suppress(FileNotFoundError, ValueError, ProcessLookupError):
        pid = int((RUN / "viewer.pid").read_text())
        if pid in viewers():
            os.kill(pid, signal.SIGTERM)
        (RUN / "viewer.pid").unlink()


def window(_):
    # VNC 的密码最多 8 位，所以每次现生成，只在这次开机里有效。
    password = "".join(secrets.choice(string.ascii_letters + string.digits) for _ in range(8))
    with Qmp() as qmp:
        qmp.do("set_password", protocol="vnc", password=password)
        qmp.do("expire_password", protocol="vnc", time="+60")
    close_window()
    # 单独开一个实例：已开着的「屏幕共享」里要是还留着上次断开的窗口，它会拒绝再连同一个地址。
    # 也因此能只关自己开的，不碰用户用它连着别的机器的窗口。
    before = viewers()
    subprocess.run(["open", "-n", "-a", "Screen Sharing", f"vnc://:{password}@127.0.0.1:{VNC_PORT}"], check=True)
    for _ in range(50):
        if new := viewers() - before:
            (RUN / "viewer.pid").write_text(str(new.pop()))
            break
        time.sleep(0.1)
    print("正在用「屏幕共享」打开；60 秒后这个密码就不能再用来连接，已打开的窗口不受影响")


def shot(args):
    with Qmp() as qmp:
        # 安装时只有 ramfb，没有名叫 gpu 的屏幕。
        gpu = any(item["name"] == "gpu" for item in qmp.do("qom-list", path="/machine/peripheral"))
        qmp.do("screendump", filename=str(args.file.resolve()), format="png", **({"device": "gpu"} if gpu else {}))


def type_text(args):
    with Qmp() as qmp:
        qmp.type(args.text)


def press(args):
    with Qmp() as qmp:
        qmp.keys(*args.keys)


def click(args):
    with Qmp() as qmp:
        qmp.click(args.x, args.y, *args.size)


def open_program(args):
    on_desktop(args.program, *args.arguments)


def run_ssh(args):
    raise SystemExit(ssh(ADMIN if args.admin else USER, *args.command).returncode)


def put(args):
    scp(ADMIN if args.admin else USER, args.path.resolve(strict=True), args.to)


def get(args):
    user = ADMIN if args.admin else USER
    copy(f"{user}@127.0.0.1:{args.path}", str(args.to))


def given_paths():
    return json.loads(GIVEN.read_text()) if GIVEN.exists() else []


def give(args):
    """传进普通用户的用户目录，访问权只留给这个用户。先记下路径再传，传到一半断了也删得掉。"""
    source = args.path.resolve(strict=True)
    folder = args.to.replace("\\", "/").strip("/")
    if ".." in folder.split("/") or ":" in folder:
        fail("--to 是用户目录里的相对路径")
    target = f"{folder}/{source.name}"
    there = powershell(USER, f"Set-Location $HOME; Test-Path -LiteralPath {quoted(target)}")
    if there != "False":
        fail(f"{target} 已经存在，不覆盖")
    GIVEN.write_text(json.dumps(sorted({*given_paths(), target})))
    powershell(USER, f"Set-Location $HOME; New-Item -ItemType Directory -Force {quoted(folder)} | Out-Null")
    scp(USER, source, target)
    print(powershell(USER, f"""Set-Location $HOME; $path = (Resolve-Path -LiteralPath {quoted(target)}).Path
        $grant = if (Test-Path -LiteralPath $path -PathType Container) {{ '{USER}:(OI)(CI)F' }} else {{ '{USER}:F' }}
        icacls $path /inheritance:r /grant:r $grant | Out-Null; if ($LASTEXITCODE) {{ throw 'icacls' }}; $path"""))


def take_back(_):
    for target in given_paths():
        left = powershell(USER, f"""Set-Location $HOME; $path = {quoted(target)}
            if (Test-Path -LiteralPath $path) {{ Remove-Item -LiteralPath $path -Recurse -Force }}; Test-Path -LiteralPath $path""")
        if left != "False":
            fail(f"没删掉：{target}")
        GIVEN.write_text(json.dumps([path for path in given_paths() if path != target]))
        print(f"已删除并核对：{target}")
    print("程序自己复制出去的内容和磁盘上的旧数据块不在这里管，停止后运行 reset 才全部清掉")


def take_lock(wait):
    """改动虚拟机的命令一次一条；`wait` 时等到没有虚拟机在运行，锁也拿到了。不排队的只等 `LOCK_SECONDS`：锁多半是排队的人
    看一眼时占着的，这时就放弃，停机的命令停不掉虚拟机，排队的也永远等不到。"""
    said, end = False, time.monotonic() + LOCK_SECONDS
    while True:
        lock = open(HOME / "lock", "w")
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            if not wait or not leftovers():
                return lock
            busy = described(running() or {"copy": None, "for": ""})
        except BlockingIOError:
            if not wait:
                lock.close()
                if time.monotonic() > end:
                    fail("另一个 winvm.py 正在启动、停止或改动这台虚拟机")
                time.sleep(0.2)
                continue
            busy = "另一个 winvm.py 正在启动、停止或改动它"
        lock.close()
        if not said:
            print(f"排队等虚拟机空出来：{busy}", flush=True)
            said = True
        time.sleep(2)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--copy", metavar="名字", help="用自己的一份副本，不碰干净的那份和别人的")
    commands = parser.add_subparsers(required=True)

    def add(name, function, *arguments):
        command = commands.add_parser(name)
        for flags, options in arguments:
            command.add_argument(*flags, **options)
        command.set_defaults(run=function)

    add("build", build, (["--iso-url-file"], {"type": Path}), (["--image-index"], {"type": int, "default": 3}))
    add("start", start, (["--wait"], {"action": "store_true", "help": "有别人在用时排队等"}),
        (["--for"], {"dest": "holder", "default": "", "metavar": "名字", "help": "谁在用，别人用 status 看得到"}),
        (["--memory"], {"type": int, "default": MEMORY_GB, "help": "GB"}), (["--cpus"], {"type": int, "default": CPUS}))
    add("stop", stop, (["--force"], {"action": "store_true"}), (["--reset"], {"action": "store_true", "help": "停掉后马上还原，中间别人插不进来"}))
    for name, function in (("new", new), ("save", save), ("status", status), ("reset", reset), ("verify", verify),
                           ("window", window), ("take-back", take_back)):
        add(name, function)
    add("remove", remove, (["--keep-downloads"], {"action": "store_true"}))
    add("ssh", run_ssh, (["--admin"], {"action": "store_true"}), (["command"], {"nargs": argparse.REMAINDER}))
    admin = (["--admin"], {"action": "store_true"})
    add("put", put, admin, (["path"], {"type": Path}), (["to"], {"nargs": "?", "default": "."}))
    add("get", get, admin, (["path"], {}), (["to"], {"type": Path}))
    add("give", give, (["path"], {"type": Path}), (["--to"], {"default": "given"}))
    add("open", open_program, (["program"], {}), (["arguments"], {"nargs": argparse.REMAINDER}))
    add("shot", shot, (["file"], {"type": Path}))
    add("type", type_text, (["text"], {}))
    add("press", press, (["keys"], {"nargs": "+"}))
    add("click", click, (["x"], {"type": int}), (["y"], {"type": int}), (["--size"], {"type": int, "nargs": 2, "default": SCREEN}))
    args = parser.parse_args()
    if args.copy:
        choose(args.copy)
    if args.run in (build, new, start, stop, reset, save, remove, give, take_back):
        HOME.mkdir(parents=True, mode=0o700, exist_ok=True)
        lock = take_lock(args.run is start and args.wait)  # noqa: F841 - 开着才占着锁
    if args.run not in (build, new, start, status, reset, save, remove, verify):
        ours()
    args.run(args)


if __name__ == "__main__":
    main()
