#!/usr/bin/env python3
"""测试用的 macOS 虚拟机，给别的应用用：和 Janus 的测试共用一台机器、一把锁，同一时间只有一台在运行。

    macvm.py session [--copy 名字] [--for 谁在用] [-- 本机上的命令…]
        开一台新的虚拟机，运行这条命令，结束后删掉虚拟机；退出码就是它的。命令里用下面几条操作虚拟机。
        不写命令时打开虚拟机里的终端，退出终端就结束。有别人在用时排队。
    macvm.py session --save 名字 [-- 命令…]       命令成功后把虚拟机存成副本，以后用 --copy 从它开始

    macvm.py ssh [命令…]                          在虚拟机里执行；没有屏幕，窗口显示不出来
    macvm.py open <程序> [参数…]                  在虚拟机的桌面会话里执行，等它结束，输出和退出码照样传回来
    macvm.py put <本机路径> [虚拟机里的路径]       传进去；get <虚拟机里的路径> <本机路径> 取回来
    macvm.py give <本机路径>                      传凭据：放进 ~/given，只有登录的用户能读；给过的虚拟机不能存成副本
    macvm.py shot <文件.png>                      截图
    macvm.py status | delete <名字>
"""
# @project-doc docs/operations/20261223-e2e_vm.md#other_apps

import argparse
import contextlib
import fcntl
import hashlib
import json
import os
import re
import secrets
import shlex
import struct
import subprocess
import sys
import zlib

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import vm  # noqa: E402
import vm_setup  # noqa: E402
from lib import Failure, say  # noqa: E402
from vm_setup import ADMIN, CLT, COPY, LOCK, NODE_BIN, base_name, kept_hosts, known_hosts, ssh_options, sweep, vm_dir  # noqa: E402

GIVEN = "given"


def named(name):
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,30}", name):
        raise argparse.ArgumentTypeError("副本的名字只能用小写字母、数字和连字符")
    return name


def machine():
    """正在运行的那台。"""
    now = vm.running()
    if not now:
        raise Failure("没有虚拟机在运行；这条命令要写在 session 里用")
    # 别的应用的命令不会碰到不是自己开的那台：session 把自己这台的地址告诉它运行的命令。
    mine = os.environ.get("MACVM_IP")
    if mine != now["ip"]:
        raise Failure(f"正在运行的虚拟机是{now['for'] or '别人'}开的，不是这个 session 的")
    return vm.Machine(now["ip"])


def session(args):
    if args.copy and args.copy not in vm_setup.copies():
        raise Failure(f"没有副本 {args.copy}；现有的：{'、'.join(vm_setup.copies()) or '没有'}")
    m = vm.start(COPY + args.copy if args.copy else None, args.holder)
    keep = None
    try:
        env = dict(os.environ, MACVM_IP=m.ip)
        command = args.command or [sys.executable, "-I", os.path.abspath(__file__), "ssh"]
        code = subprocess.run(command, env=env).returncode
        if args.save and code == 0:
            if m.ssh(f"test -e {GIVEN}").returncode == 0:
                raise Failure("给过它凭据，不能存成副本")
            _keep_host_key()
            keep = COPY + args.save
        elif args.save:
            say(f"命令没有成功（{code}），没有存副本")
    finally:
        m.close(keep)
    if keep:
        say(f"存成了副本 {args.save}")
    return code


def _keep_host_key():
    """副本的主机密钥和做它的基础镜像一样；镜像更新后旧的会删掉，所以另记一份。"""
    with open(known_hosts(), encoding="utf-8") as f:
        line = f.read()
    with open(kept_hosts(), "a+", encoding="utf-8") as f:
        f.seek(0)
        if line not in f.read():
            f.write(line)


def ssh(args):
    m = machine()
    return subprocess.run(["ssh", *([] if args.command else ["-t"]), *ssh_options(), f"{ADMIN}@{m.ip}", *args.command]).returncode


def open_program(args):
    m, step = machine(), "macvm"
    there = f"/Users/{ADMIN}/.macvm"
    m.ssh(f"mkdir -p {there}", check=True)
    with open(os.path.join(HERE, "vm_guest.py"), "rb") as f:
        m.ssh(f"cat > {there}/vm_guest.py", stdin=f, check=True)
    spec = {"step": step, "argv": [args.program, *args.arguments], "cwd": f"/Users/{ADMIN}", "log": f"{there}/log",
            "env": {"PATH": f"{CLT}/usr/bin:{NODE_BIN}:/usr/bin:/bin:/usr/sbin:/sbin", "LANG": "en_US.UTF-8"}}
    return m.ssh(f"{CLT}/usr/bin/python3 -I {there}/vm_guest.py", stdin=None, input=json.dumps(spec), text=True).returncode


def _scp(source, target):
    return subprocess.run(["scp", "-q", *ssh_options(), source, target]).returncode


def _folder(read, write):
    """把 `read` 打的包交给 `write` 解开。scp 会把符号链接换成它指的文件，应用的签名就坏了。"""
    pack = subprocess.Popen(read, stdout=subprocess.PIPE)
    code = subprocess.run(write, stdin=pack.stdout).returncode
    pack.stdout.close()
    return pack.wait() or code


def _there(m, command):
    return ["ssh", *ssh_options(), f"{ADMIN}@{m.ip}", command]


def put(args):
    m, path = machine(), os.path.abspath(args.path)
    to = args.to or os.path.basename(path)
    if not os.path.isdir(path):
        return _scp(path, f"{ADMIN}@{m.ip}:{to}")
    return _folder(["/usr/bin/tar", "-cf", "-", "-C", path, "."], _there(m, f"mkdir -p {shlex.quote(to)} && tar -xf - -C {shlex.quote(to)}"))


def get(args):
    m, to = machine(), os.path.abspath(args.to)
    if m.ssh(f"test -d {shlex.quote(args.path)}").returncode:
        return _scp(f"{ADMIN}@{m.ip}:{args.path}", to)
    os.makedirs(to, exist_ok=True)
    return _folder(_there(m, f"tar -cf - -C {shlex.quote(args.path)} ."), ["/usr/bin/tar", "-xf", "-", "-C", to])


def give(args):
    m, name = machine(), os.path.basename(os.path.abspath(args.path))
    with open(args.path, "rb") as f:
        code = m.ssh(f"umask 077 && mkdir -p {GIVEN} && cat > {GIVEN}/{shlex.quote(name)}", stdin=f).returncode
    if code == 0:
        say(f"/Users/{ADMIN}/{GIVEN}/{name}")
    return code


def shot(args):
    """经虚拟机自己的「屏幕共享」取一幅画面，走 SSH，不开新的端口。截图命令要在虚拟机里点一次授权，用不了。"""
    m = machine()
    tunnel = subprocess.Popen(["ssh", *ssh_options(), "-W", "127.0.0.1:5900", f"{ADMIN}@{m.ip}"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        width, height, pixels = _screen(tunnel.stdin, tunnel.stdout)
    finally:
        tunnel.kill()
        tunnel.wait()
    with open(args.file, "wb") as f:
        f.write(_png(width, height, pixels))
    return 0


def _screen(to, come):
    """RFB 协议里取一幅画面要的那几步：(宽, 高, 每个像素四字节的 BGRX)。"""
    def read(n):
        data = come.read(n)
        if len(data) != n:
            raise Failure("虚拟机的「屏幕共享」断开了，截不了图")
        return data

    def send(data):
        to.write(data)
        to.flush()

    def number(n):
        return int.from_bytes(read(n), "big")

    send(read(12))
    if 30 not in read(number(1)):
        raise Failure("虚拟机的「屏幕共享」不支持用账户登录")
    # 苹果的登录方式：交换出一个密钥，用它加密账户和密码（都是镜像公开的）。
    send(b"\x1e")
    generator, size = number(2), number(2)
    prime, theirs = number(size), number(size)
    mine = secrets.randbelow(prime - 2) + 1
    key = hashlib.md5(pow(theirs, mine, prime).to_bytes(size, "big")).hexdigest()
    who = b"".join(text.encode().ljust(64, b"\0") for text in (ADMIN, vm_setup.PASSWORD))
    sealed = subprocess.run(["/usr/bin/openssl", "enc", "-aes-128-ecb", "-nopad", "-K", key], input=who, capture_output=True, check=True).stdout
    send(sealed + pow(generator, mine, prime).to_bytes(size, "big"))
    if number(4):
        raise Failure("虚拟机的「屏幕共享」没有让登录")
    send(b"\1")
    width, height = number(2), number(2)
    read(16)
    read(number(4))
    # 每个像素 32 位，蓝绿红各一字节；只要不压缩的画面。
    send(struct.pack(">B3xBBBBHHHBBB3x", 0, 32, 24, 0, 1, 255, 255, 255, 16, 8, 0) + struct.pack(">BxHi", 2, 1, 0))
    send(struct.pack(">BBHHHH", 3, 0, 0, 0, width, height))
    pixels, left = bytearray(width * height * 4), width * height
    while left > 0:
        kind = number(1)
        if kind == 2:
            continue
        if kind == 3:
            read(3)
            read(number(4))
            continue
        if kind:
            raise Failure(f"看不懂「屏幕共享」的回答（{kind}）")
        read(1)
        for _ in range(number(2)):
            x, y, w, h, encoding = struct.unpack(">HHHHi", read(12))
            if encoding:
                raise Failure(f"画面用了没要过的编码（{encoding}）")
            for row in range(y, y + h):
                at = (row * width + x) * 4
                pixels[at:at + w * 4] = read(w * 4)
            left -= w * h
    return width, height, pixels


def _png(width, height, pixels):
    rgb = bytearray(width * height * 3)
    for to, come in enumerate((2, 1, 0)):
        rgb[to::3] = pixels[come::4]
    rows = b"".join(b"\0" + rgb[y * width * 3:(y + 1) * width * 3] for y in range(height))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b"")


def status(_):
    lacking = vm_setup.lacking()
    say(f"还缺：{'、'.join(lacking)}，运行 just e2e-vm setup" if lacking else f"准备好了：{base_name()}")
    now = vm.running()
    say(f"运行中：{now['for'] or '没有写是谁'}在用" if now else "没有运行")
    say(f"副本：{'、'.join(vm_setup.copies()) or '没有'}")


def delete(args):
    if args.name not in vm_setup.copies():
        raise Failure(f"没有副本 {args.name}")
    with open(LOCK, "a+") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise Failure("虚拟机正在运行，等它结束再删") from None
        sweep(COPY + args.name)
    if os.path.isdir(vm_dir(COPY + args.name)):
        raise Failure(f"没能删掉副本 {args.name}")
    say(f"已删除副本 {args.name}")


def main():
    parser = argparse.ArgumentParser(prog="macvm.py", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True)

    def add(name, function, *arguments):
        command = commands.add_parser(name)
        for flags, options in arguments:
            command.add_argument(*flags, **options)
        command.set_defaults(do=function)
    rest = {"nargs": argparse.REMAINDER}
    add("session", session, (["--copy"], {"type": named, "metavar": "名字"}), (["--save"], {"type": named, "metavar": "名字"}),
        (["--for"], {"dest": "holder", "default": "", "metavar": "名字"}), (["command"], rest))
    add("ssh", ssh, (["command"], rest))
    add("open", open_program, (["program"], {}), (["arguments"], rest))
    add("put", put, (["path"], {}), (["to"], {"nargs": "?"}))
    add("get", get, (["path"], {}), (["to"], {}))
    add("give", give, (["path"], {}))
    add("shot", shot, (["file"], {}))
    add("status", status)
    add("delete", delete, (["name"], {"type": named}))
    args = parser.parse_args()
    if getattr(args, "command", None) and args.command[0] == "--":
        args.command = args.command[1:]
    try:
        with contextlib.suppress(BrokenPipeError):
            sys.exit(args.do(args))
    except (Failure, OSError, subprocess.CalledProcessError) as e:
        sys.exit(f"✗ {e}")
    except KeyboardInterrupt:
        sys.exit(130)


if __name__ == "__main__":
    main()
