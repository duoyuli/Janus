"""The base of the tests' virtual machine: `just e2e-vm setup` downloads what it is made of and makes
it, `just e2e-vm remove` deletes all of it.

Everything is pinned here, by version and SHA-256: Tart (which runs the machine), the macOS image,
Node.js and Chrome. A run clones the base (vm.py) and never changes it. To update: change the pins,
run `just e2e-vm setup`; the base's name comes from them, so a run on an older one asks for it.
"""

import argparse
import concurrent.futures
import contextlib
import fcntl
import hashlib
import http.client
import http.server
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import system  # noqa: E402
from lib import Failure, say  # noqa: E402
from vm_home import vm_home  # noqa: E402

DATA = vm_home("macos")
TART_HOME = os.path.join(DATA, "tart")
DOWNLOADS = os.path.join(DATA, "downloads")
KEY = os.path.join(DATA, "ssh", "key")

TART = {"version": "2.43.0", "url": "https://github.com/openai/tart/releases/download/2.43.0/tart.tar.gz",
        "sha256": "5816bc7d7c292bea1255a0f6a394d3765b07fe776ed899cf8e8de4459a2c1411"}
# macOS 27.3, uploaded 2026-12-15.
IMAGE = {"repository": "cirruslabs/macos-golden-gate-vanilla", "digest": "sha256:3ca4faf51c09368c83e633f9d0d0c35792ab8551088d4a1752bf367ae3646bd5"}
# The version Janus.app carries (frontend/macos/scripts/package.sh `NODE_VERSION`).
NODE = {"version": "24.22.0", "url": "https://nodejs.org/dist/v24.22.0/node-v24.22.0-darwin-arm64.tar.gz",
        "sha256": "6a9724d9b50a5f22b4816cded441b5a8d9ddae546191a5e5b7efa5a5e2ee26d5"}
# Chrome for Testing: Google's build of one fixed version, which does not update itself.
CHROME = {"version": "159.0.8154.59", "url": "https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.59/mac-arm64/chrome-mac-arm64.zip",
          "sha256": "f5ee4cd641f1c3b0b15ec3f5126881fc08a9bf61a35c84b869379c842b6da0b4"}
# Counts up when `provision` changes what it puts in the base.
RECIPE = 1

# The image's own account; its password is as public as the image, so SSH takes only our key.
ADMIN = PASSWORD = "admin"
CLT = "/Library/Developer/CommandLineTools"
# Where the base has them.
NODE_BIN = "/opt/janus-e2e/node/bin"
CHROME_APP = "/opt/janus-e2e/chrome/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing"
# From this Mac's Command Line Tools: Git and Python, in the places the system's own stubs look.
FROM_CLT = ("usr/bin/git", "usr/bin/git-receive-pack", "usr/bin/git-upload-archive", "usr/bin/git-upload-pack", "usr/bin/python3", "usr/bin/python3.9",
            "usr/lib/libxcrun.dylib", "usr/libexec/git-core", "usr/share/git-core", "Library/Frameworks/Python3.framework")
# What a new base needs while it is made: the downloads, the image unpacked, the base's own changes.
NEEDS_GB = 80

# One machine of ours at a time on this Mac: the guard of a run (vm.guard) and the making of a base
# hold it for as long as theirs exists.
LOCK = system.lock_file("janus-e2e-vm")
NEW = "janus-e2e-new"
BASE = "janus-e2e-base-"
COPY = "copy-"
REGISTRY_PORT = 5077


def tart():
    return os.path.join(DATA, f"tart-{TART['version']}", "tart.app", "Contents", "MacOS", "tart")


def tart_env():
    # Tart deletes old images by itself when the disk runs low: never ours.
    return dict(os.environ, TART_HOME=TART_HOME, TART_NO_AUTO_PRUNE="1")


def vm_dir(name):
    return os.path.join(TART_HOME, "vms", name)


def base_name():
    pins = json.dumps([TART["version"], IMAGE["digest"], NODE["sha256"], CHROME["sha256"], RECIPE])
    return BASE + hashlib.sha256(pins.encode()).hexdigest()[:12]


def known_hosts():
    """The host key of one base and its clones."""
    return os.path.join(DATA, "ssh", base_name() + ".known_hosts")


def kept_hosts():
    """The host keys of the bases that copies were made from."""
    return os.path.join(DATA, "ssh", "copies.known_hosts")


def ready():
    """Fails, naming what is missing, unless a machine can be started."""
    missing = lacking()
    if missing:
        older = os.path.isdir(os.path.join(TART_HOME, "vms")) and any(n.startswith(BASE) for n in os.listdir(os.path.join(TART_HOME, "vms")))
        raise Failure(f"应用测试和有页面操作的测试在虚拟机里跑，这台 Mac 上{'的版本旧了，' if older else ''}还缺：{'、'.join(missing)}。运行 just e2e-vm setup 装好（"
                      f"{'只下载变了的部分' if older else '下载约 31 GB，装好后占约 40 GB'}，不用管理员权限）。没有虚拟机时，产品测试和 Artifact 页面测试可以加 --this-mac 在本机跑，窗口开在你的桌面上；应用测试不能在本机跑")


def copies():
    """The copies other applications keep (macvm.py), by name."""
    vms = os.path.join(TART_HOME, "vms")
    return sorted(n[len(COPY):] for n in os.listdir(vms) if n.startswith(COPY)) if os.path.isdir(vms) else []


def ssh_options():
    """The key and the machine's own host key, both made with the base: every clone has them, and a copy
    kept from an older base has that one's (`kept_hosts`). SSH
    splits an option's value at spaces unless it is in quotes."""
    return ["-i", KEY, "-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes", "-o", f'UserKnownHostsFile="{known_hosts()}" "{kept_hosts()}"', "-o", "HostKeyAlias=janus-e2e-vm", "-o", "StrictHostKeyChecking=yes",
            "-F", "none", "-o", "LogLevel=ERROR", "-o", "ConnectTimeout=5", "-o", "ServerAliveInterval=10", "-o", "ServerAliveCountMax=6"]


def tart_run(name):
    """The command that runs `name` with no window, sound, clipboard or USB of this Mac's."""
    return [tart(), "run", name, "--no-graphics", "--no-audio", "--no-clipboard", "--no-usb-accessories"]


def tart_do(*args):
    done = subprocess.run([tart(), *args], env=tart_env(), capture_output=True, text=True)
    if done.returncode:
        raise Failure(f"tart {args[0]}：{done.stderr.strip()[-400:]}")
    return done.stdout.strip()


def sweep(name):
    """End and delete the machine `name`, whoever left it. Only with `LOCK` held."""
    if os.path.isdir(vm_dir(name)):
        subprocess.run([tart(), "stop", name, "--timeout", "1"], env=tart_env(), capture_output=True)
        subprocess.run([tart(), "delete", name], env=tart_env(), capture_output=True)
        shutil.rmtree(vm_dir(name), ignore_errors=True)


def wait_for(p, log, name, answers, ended=None, timeout=180):
    """The address of the machine `name`, run by the process `p`, once `answers(address)`; None
    when `ended` is set first."""
    end, ip = time.time() + timeout, ""
    while time.time() < end:
        if p.poll() is not None:
            with open(log, errors="replace") as f:
                raise Failure(f"tart 退出了（{p.returncode}）：{' '.join(f.read().split())[-400:]}")
        ip = ip or subprocess.run([tart(), "ip", name], env=tart_env(), capture_output=True, text=True).stdout.strip()
        with contextlib.suppress(subprocess.TimeoutExpired):
            if ip and answers(ip):
                return ip
        if ended and ended.is_set():
            return None
        time.sleep(0.5)
    raise Failure(f"等了 {timeout} 秒，虚拟机还没有准备好")


# --- Downloads, each checked against its SHA-256.

def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            h.update(block)
    return h.hexdigest()


def fetch(what, pin):
    """The pinned file, downloaded unless it is here: the file's path."""
    path = os.path.join(DOWNLOADS, f"{pin['sha256'][:12]}-{os.path.basename(pin['url'])}")
    if not os.path.exists(path):
        say(f"下载 {what} {pin['version']}…")
        os.makedirs(DOWNLOADS, exist_ok=True)
        # Resumes the part an earlier try left.
        subprocess.run(["curl", "-fL", "--retry", "5", "-C", "-", "-sS", "-o", path + ".part", pin["url"]], check=True)
        os.rename(path + ".part", path)
    if sha256(path) != pin["sha256"]:
        os.remove(path)
        raise Failure(f"{what} 的 SHA-256 对不上，已删掉下载的文件：{pin['url']}")
    return path


class _NoTokenElsewhere(urllib.request.HTTPRedirectHandler):
    """The registry redirects a blob to its storage: the registry's token does not go along."""

    def redirect_request(self, *a):
        r = super().redirect_request(*a)
        if r:
            r.headers.pop("Authorization", None)
        return r


class Image:
    """The macOS image, downloaded in parts that survive an interruption: Tart's own download starts
    over after one. Each layer is checked against its SHA-256, the list of layers against `digest`."""
    PART = 32 << 20

    def __init__(self, repository, digest, into, registry="https://ghcr.io", at_once=32):
        self.repository, self.digest, self.dir, self.registry, self.at_once = repository, digest, into, registry, at_once
        self.opener = urllib.request.build_opener(_NoTokenElsewhere)
        self.lock, self.token, self.token_at, self.got, self.stop = threading.Lock(), None, 0, 0, threading.Event()
        # What ended the download, and the last thing a part is trying again after.
        self.failed, self.trouble = None, None
        os.makedirs(into, exist_ok=True)

    def _open(self, path, **headers):
        with self.lock:
            if time.time() - self.token_at > 200:
                with urllib.request.urlopen(f"{self.registry}/token?scope=repository:{self.repository}:pull", timeout=30) as r:
                    self.token, self.token_at = json.load(r)["token"], time.time()
        return self.opener.open(urllib.request.Request(f"{self.registry}/v2/{self.repository}/{path}", headers={"Authorization": f"Bearer {self.token}", **headers}), timeout=40)

    def manifest(self):
        path = os.path.join(self.dir, "manifest.json")
        if not os.path.exists(path):
            with self._open("manifests/" + self.digest, Accept="application/vnd.oci.image.manifest.v1+json") as r, open(path + ".part", "wb") as f:
                f.write(r.read())
            os.rename(path + ".part", path)
        if "sha256:" + sha256(path) != self.digest:
            os.remove(path)
            raise Failure("镜像清单的 SHA-256 对不上，已删掉")
        with open(path, "rb") as f:
            return json.load(f)

    def blob(self, digest):
        return os.path.join(self.dir, digest.split(":")[1])

    def _part(self, digest, size, i):
        """Download part `i`; one that cannot be had ends the others too."""
        try:
            self._try_part(digest, size, i)
        except (Failure, OSError) as e:
            self.failed = self.failed or e
            self.stop.set()
            raise

    def _try_part(self, digest, size, i):
        path, start = f"{self.blob(digest)}.{i}", i * self.PART
        want, refused = min(size, start + self.PART) - start, False
        while not self.stop.is_set():
            have = os.path.getsize(path) if os.path.exists(path) else 0
            if have >= want:
                return
            with open(path, "ab") as f:
                try:
                    with self._open("blobs/" + digest, Range=f"bytes={start + have}-{start + want - 1}") as r:
                        if r.status != 206:
                            raise Failure(f"镜像仓库不支持断点续传（{r.status}）")
                        refused = False
                        while not self.stop.is_set() and (block := r.read(1 << 18)):
                            self._keep(f, block)
                    continue
                except urllib.error.HTTPError as e:
                    e.close()
                    # A token run out is asked for again, once; what is refused for good says so.
                    if e.code == 401 and not refused:
                        refused, self.token_at = True, 0
                    elif e.code < 500 and e.code not in (408, 429):
                        raise Failure(f"镜像仓库不给下载（HTTP {e.code}）：{digest}") from e
                    self.trouble = f"HTTP {e.code}"
                except (OSError, http.client.HTTPException) as e:
                    self.trouble = str(e)
            # The part goes on from where it is.
            self.stop.wait(2)

    def _keep(self, f, block):
        try:
            f.write(block)
            f.flush()
        except OSError as e:
            # A full disk is not a connection to try again.
            raise Failure(f"镜像写不进磁盘：{e.strerror}") from e
        with self.lock:
            self.got += len(block)

    def _join(self, digest, size):
        parts, h = [f"{self.blob(digest)}.{i}" for i in range(-(-size // self.PART))], hashlib.sha256()
        with open(self.blob(digest) + ".whole", "wb") as out:
            for p in parts:
                with open(p, "rb") as f:
                    while block := f.read(1 << 20):
                        h.update(block)
                        out.write(block)
        for p in parts:
            os.remove(p)
        if "sha256:" + h.hexdigest() != digest:
            os.remove(self.blob(digest) + ".whole")
            raise Failure(f"镜像的一层 SHA-256 对不上，已删掉，重新运行会再下载它：{digest}")
        os.rename(self.blob(digest) + ".whole", self.blob(digest))

    def download(self):
        m = self.manifest()
        blobs = {b["digest"]: b["size"] for b in m["layers"] + [m["config"]]}
        total = sum(blobs.values())
        left = {d: s for d, s in blobs.items() if not os.path.exists(self.blob(d))}
        here = sum(os.path.getsize(os.path.join(self.dir, n)) for n in os.listdir(self.dir) if re.fullmatch(r"[0-9a-f]{64}(\.\d+)?", n))
        say(f"下载 macOS 镜像：共 {total / 1e9:.1f} GB，已有 {here / 1e9:.1f} GB（中断后重新运行会接着下）")
        began, seen = time.time(), 0

        def progress():
            nonlocal seen
            quiet = 0
            while not self.stop.wait(60):
                quiet = quiet + 1 if self.got == seen else 0
                seen = self.got
                say(f"  {(here + self.got) / 1e9:.1f} / {total / 1e9:.1f} GB，平均 {self.got / 1e6 / (time.time() - began):.1f} MB/s" + (f"，已经 {quiet} 分钟没有进展（{self.trouble}）" if quiet else ""))
        threading.Thread(target=progress, daemon=True).start()
        pool = concurrent.futures.ThreadPoolExecutor(self.at_once)
        try:
            parts = {d: [pool.submit(self._part, d, s, i) for i in range(-(-s // self.PART))] for d, s in left.items()}
            for d, s in left.items():
                for f in parts[d]:
                    f.result()
                # Stopped, its parts may not be whole: they stay for the next time.
                if self.stop.is_set():
                    raise self.failed or Failure("下载停下了")
                self._join(d, s)
        finally:
            self.stop.set()
            pool.shutdown(wait=True, cancel_futures=True)

    @contextlib.contextmanager
    def served(self, port):
        """The downloaded image as a registry on 127.0.0.1, for `tart pull --insecure`: the name it
        is pulled by. Tart checks the digest again."""
        image = self

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def do_GET(self):
                found = re.fullmatch(r"/v2/.+/(?:manifests|blobs)/(sha256:[0-9a-f]{64})", self.path)
                manifest = bool(found) and found[1] == image.digest
                path = os.path.join(image.dir, "manifest.json") if manifest else image.blob(found[1]) if found else None
                if self.path.rstrip("/") == "/v2" or not path or not os.path.exists(path):
                    self.send_response(200 if self.path.rstrip("/") == "/v2" else 404)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                size = os.path.getsize(path)
                asked = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
                start, last = (int(asked[1]), int(asked[2] or size - 1)) if asked else (0, size - 1)
                self.send_response(206 if asked else 200)
                self.send_header("Content-Type", "application/vnd.oci.image.manifest.v1+json" if manifest else "application/octet-stream")
                self.send_header("Content-Length", str(last - start + 1))
                self.send_header("Docker-Content-Digest", found[1])
                if asked:
                    self.send_header("Content-Range", f"bytes {start}-{last}/{size}")
                self.end_headers()
                with open(path, "rb") as f, contextlib.suppress(OSError):
                    # A connection Tart drops it opens again by itself.
                    f.seek(start)
                    left = last - start + 1
                    while left and (block := f.read(min(1 << 20, left))):
                        self.wfile.write(block)
                        left -= len(block)

            def log_message(self, *a):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            yield pulled_name()
        finally:
            server.shutdown()
            server.server_close()


def pulled_name():
    return f"127.0.0.1:{REGISTRY_PORT}/{IMAGE['repository']}@{IMAGE['digest']}"


def pulled():
    """Whether Tart has the image: it moves a pulled one into place whole."""
    name, _, digest = pulled_name().replace(":", "%3A", 1).partition("@")
    return os.path.isdir(os.path.join(TART_HOME, "cache", "OCIs", name, digest))


# --- Making the base.

def install_tart():
    if os.access(tart(), os.X_OK):
        return
    archive = fetch("Tart", TART)
    into = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(tart()))))
    # In place only once checked: one that is there is taken as good.
    new = into + ".new"
    shutil.rmtree(new, ignore_errors=True)
    os.makedirs(new)
    subprocess.run(["/usr/bin/tar", "-xzf", archive, "-C", new], check=True)
    # Signed by its developer and notarized by Apple.
    checked = subprocess.run(["spctl", "-a", os.path.join(new, "tart.app")], capture_output=True, text=True)
    if checked.returncode:
        shutil.rmtree(new)
        raise Failure(f"macOS 不认 Tart 的签名：{checked.stderr.strip()}")
    shutil.rmtree(into, ignore_errors=True)
    os.rename(new, into)


# Run in the new base as its administrator (the image asks for no password): $1 is the public key.
PROVISION = r"""
set -euo pipefail
umask 022
mkdir -p ~/.ssh && chmod 700 ~/.ssh
printf '%s\n' "$1" > ~/.ssh/authorized_keys
# The image's password is public: SSH takes the key only.
printf 'PasswordAuthentication no\nKbdInteractiveAuthentication no\n' | sudo tee /etc/ssh/sshd_config.d/000-janus-e2e.conf >/dev/null
# No indexing, no update checks beside the tests; the display never sleeps, so its screen never locks.
sudo mdutil -a -i off >/dev/null 2>&1
sudo softwareupdate --schedule off >/dev/null
sudo pmset -a displaysleep 0 sleep 0 disksleep 0
sudo chown -R root:wheel /tmp/tools
sudo mkdir -p /opt /Library/Developer
sudo mv /tmp/tools/clt /Library/Developer/CommandLineTools
sudo mv /tmp/tools /opt/janus-e2e
/Library/Developer/CommandLineTools/usr/bin/git --version; /Library/Developer/CommandLineTools/usr/bin/python3 --version; /opt/janus-e2e/node/bin/node --version
'/opt/janus-e2e/chrome/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing' --version
sync
"""


def provision(ip):
    """Put the tools and our key into the new base at `ip`, still open to the image's password."""
    with tempfile.TemporaryDirectory(prefix="janus-e2e-base-") as tmp:
        ask = os.path.join(tmp, "askpass")
        with open(ask, "w") as f:
            f.write(f"#!/bin/sh\necho {PASSWORD}\n")
        os.chmod(ask, 0o700)
        ssh = ["ssh", "-F", "none", "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR", "-o", "PubkeyAuthentication=no", f"{ADMIN}@{ip}"]
        env = dict(os.environ, SSH_ASKPASS=ask, SSH_ASKPASS_REQUIRE="force")
        tools = os.path.join(tmp, "tools")
        os.makedirs(os.path.join(tools, "node"))
        os.makedirs(os.path.join(tools, "chrome"))
        subprocess.run(["/usr/bin/tar", "-xzf", fetch("Node.js", NODE), "-C", os.path.join(tools, "node"), "--strip-components", "1"], check=True)
        # ditto keeps the links inside the application, which its signature covers.
        subprocess.run(["ditto", "-xk", fetch("Chrome for Testing", CHROME), os.path.join(tmp, "zip")], check=True)
        for name in os.listdir(os.path.join(tmp, "zip", "chrome-mac-arm64")):
            shutil.move(os.path.join(tmp, "zip", "chrome-mac-arm64", name), os.path.join(tools, "chrome", name))
        for name in FROM_CLT:
            to = os.path.join(tools, "clt", name)
            os.makedirs(os.path.dirname(to), exist_ok=True)
            subprocess.run(["cp", "-R", os.path.join(CLT, name), to], check=True)
        pack = subprocess.Popen(["/usr/bin/tar", "-cf", "-", "--no-xattrs", "--no-mac-metadata", "-C", tmp, "tools"], stdout=subprocess.PIPE)
        subprocess.run([*ssh, "tar -xf - -C /tmp"], stdin=pack.stdout, env=env, check=True)
        pack.stdout.close()
        if pack.wait():
            raise Failure("没能打包要放进虚拟机的工具")
        host_key = subprocess.run([*ssh, "cat /etc/ssh/ssh_host_ed25519_key.pub"], env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, check=True).stdout.split()
        with open(known_hosts(), "w") as f:
            f.write(f"janus-e2e-vm {host_key[0]} {host_key[1]}\n")
        with open(KEY + ".pub") as f:
            public = f.read().strip()
        subprocess.run([*ssh, f"bash -s -- '{public}'"], input=PROVISION, text=True, env=env, check=True)
    subprocess.run(["ssh", *ssh_options(), f"{ADMIN}@{ip}", "sudo shutdown -h now"], stdin=subprocess.DEVNULL, capture_output=True)


def lacking():
    """What a machine cannot be started without."""
    return ([f"Tart {TART['version']}"] if not os.access(tart(), os.X_OK) else []) + (["虚拟机的基础镜像"] if not os.path.isdir(vm_dir(base_name())) else [])


def setup():
    if os.uname().machine != "arm64":
        raise Failure("虚拟机只能在 Apple 芯片的 Mac 上跑")
    if not os.path.isfile(os.path.join(CLT, "usr/bin/git")):
        raise Failure("还缺命令行工具，虚拟机里的 Git 和 Python 从它来：运行 xcode-select --install")
    os.makedirs(TART_HOME, exist_ok=True)
    with open(LOCK, "a+") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            say("测试的虚拟机正在运行，排队等它结束……")
            fcntl.flock(lock, fcntl.LOCK_EX)
        if not lacking():
            say(f"虚拟机已经准备好了（{DATA}）")
            return
        install_tart()
        os.makedirs(DOWNLOADS, exist_ok=True)
        # A folder for each image: what an interrupted download of another one left is of no use.
        images = "image-" + IMAGE["digest"].split(":")[1][:12]
        for name in os.listdir(DOWNLOADS):
            if name.startswith("image") and (name != images or pulled()):
                shutil.rmtree(os.path.join(DOWNLOADS, name))
        if not pulled():
            image = Image(IMAGE["repository"], IMAGE["digest"], os.path.join(DOWNLOADS, images))
            free, here = shutil.disk_usage(DATA).free / 1e9, sum(e.stat().st_size for e in os.scandir(image.dir)) / 1e9
            if free + here < NEEDS_GB:
                raise Failure(f"磁盘只剩 {free:.0f} GB，准备过程中还要用约 {NEEDS_GB - here:.0f} GB")
            image.download()
            say("导入镜像…")
            with image.served(REGISTRY_PORT) as name:
                tart_do("pull", "--insecure", name)
            shutil.rmtree(image.dir)
        for path in (fetch("Node.js", NODE), fetch("Chrome for Testing", CHROME)):
            assert os.path.isfile(path)
        say("制作基础镜像…")
        os.makedirs(os.path.dirname(KEY), mode=0o700, exist_ok=True)
        if not os.path.exists(KEY):
            subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "janus-e2e-vm", "-f", KEY], check=True)
        sweep(NEW)
        p = None
        try:
            tart_do("clone", pulled_name(), NEW)
            with tempfile.NamedTemporaryFile(prefix="janus-e2e-tart-") as log:
                p = subprocess.Popen(tart_run(NEW), env=tart_env(), stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
                provision(wait_for(p, log.name, NEW, lambda ip: subprocess.run(["nc", "-z", "-G", "2", ip, "22"], capture_output=True).returncode == 0))
                p.wait(120)
            tart_do("rename", NEW, base_name())
        finally:
            if p and p.poll() is None:
                p.kill()
                p.wait()
            sweep(NEW)
        _drop_older()
    say(f"准备好了：{DATA}。应用测试和有页面操作的测试从现在起在虚拟机里跑")


def _drop_older():
    """Delete what earlier pins left: bases, images, versions of Tart and downloads."""
    vms = os.path.join(TART_HOME, "vms")
    for name in os.listdir(vms):
        if name.startswith(BASE) and name != base_name():
            sweep(name)
    for name in os.listdir(os.path.dirname(KEY)):
        if name.startswith(BASE) and not name.startswith(base_name()):
            os.remove(os.path.join(os.path.dirname(KEY), name))
    cache = os.path.join(TART_HOME, "cache", "OCIs")
    for folder, names, _ in os.walk(cache):
        for name in names:
            if name.startswith("sha256:") and name != IMAGE["digest"]:
                shutil.rmtree(os.path.join(folder, name), ignore_errors=True)
    for name in os.listdir(DATA):
        if name.startswith("tart-") and name != f"tart-{TART['version']}":
            shutil.rmtree(os.path.join(DATA, name))
    keep = {pin["sha256"][:12] for pin in (TART, NODE, CHROME)}
    for name in os.listdir(DOWNLOADS):
        if name[:12] not in keep and os.path.isfile(os.path.join(DOWNLOADS, name)):
            os.remove(os.path.join(DOWNLOADS, name))


def remove():
    if not os.path.isdir(DATA):
        say("没有虚拟机可以删")
        return
    with open(LOCK, "a+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if copies():
            raise Failure(f"里面还有别的应用的副本：{'、'.join(copies())}。确认都不要了，先用 python3 -I backend/e2e/macvm.py delete <名字> 逐个删掉")
        shutil.rmtree(DATA)
    say(f"已删掉 {DATA}")


def main():
    p = argparse.ArgumentParser(prog="just e2e-vm", description="应用测试和有页面操作的端到端测试用的虚拟机")
    p.add_argument("do", choices=["setup", "remove"], help="setup：下载并准备好（已经准备好时什么也不做，中断后接着来）；remove：全部删掉")
    a = p.parse_args()
    try:
        {"setup": setup, "remove": remove}[a.do]()
    except (Failure, OSError, subprocess.CalledProcessError) as e:
        sys.exit(f"✗ {e}")
    except KeyboardInterrupt:
        sys.exit("\n停下了；重新运行会接着来")


if __name__ == "__main__":
    main()
