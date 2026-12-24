"""The macOS virtual machine the tests with a user interface run in
(docs/operations/20261223-e2e_vm.md, docs/decisions/20261223-e2e_in_vm.md).

One machine at a time for the whole Mac, made for one run and gone after it: a guard process
(`guard`) clones it from the base `just e2e-vm setup` made (vm_setup.py), starts it with no window
and stops and deletes it once the process that asked for it closes the pipe between them or ends in
any other way, killed included. What the tests need is copied in over SSH and their reports are
copied out: the machine sees no folder of this Mac.

    with vm.machine() as m:                       # the run's machine, or the one `just e2e` started
        m.push("product", {"bin/janus": path})    # the checkout and these, in the step's own folder
        code = m.run_test("product", ["python3", "…"], env, into)
"""

import contextlib
import fcntl
import json
import os
import pathlib
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import threading

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

from lib import ROOT, SCRATCH, Failure, say  # noqa: E402
from vm_setup import ADMIN, CHROME_APP, CLT, LOCK, NODE_BIN, base_name, ready, ssh_options, sweep, tart_do, tart_env, tart_run, vm_dir, wait_for  # noqa: E402

# The run's machine, by one name: what an earlier guard could not delete (killed, the Mac restarted)
# is found and deleted under it before the next one starts.
NAME = "janus-e2e-run"
# Set by `just e2e` to the machine it started, for its steps: they use it and start none.
RUNNING = "JANUS_E2E_VM"
# Set in the machine: the test scripts there run what was built and copied in, and start no machine.
GUEST = "JANUS_E2E_GUEST"
# The machine's size, when the default does not suit this Mac (docs/operations/20261223-e2e_vm.md#vm_size).
CPUS, MEMORY = "JANUS_E2E_VM_CPUS", "JANUS_E2E_VM_MEMORY_GB"
# A step's folder in the machine; `out` in it is where its test writes what is copied back.
HOME = f"/Users/{ADMIN}"


def guest_dir(step, *parts):
    return "/".join([HOME, "run", step, *parts])


def size():
    """(processors, memory in GB) of the machine: at most half of this Mac's processors."""
    def given(name, default):
        value = os.environ.get(name) or str(default)
        if not re.fullmatch(r"[1-9][0-9]*", value):
            raise Failure(f"{name} 要是正整数，现在是 {value!r}")
        return int(value)
    return given(CPUS, max(4, min(8, (os.cpu_count() or 8) // 2))), given(MEMORY, 6)


class Machine:
    """A machine, reached over SSH: one starting still (`guard`), or one running at `ip`."""

    def __init__(self, ip=None, guard=None):
        self._ip, self.guard, self.starting = ip, guard, threading.Lock()

    @property
    def ip(self):
        """Its address; waits here, not before, while it starts: what comes first (a build) runs
        beside that."""
        with self.starting:
            while not self._ip:
                word, _, rest = self.guard.stdout.readline().strip().partition(" ")
                if word == "ip":
                    self._ip = rest
                elif word == "wait":
                    say(rest)
                else:
                    raise Failure(f"虚拟机没能启动：{rest or '看管它的进程退出了'}")
            return self._ip

    def _ssh(self, command):
        return ["ssh", *ssh_options(), f"{ADMIN}@{self.ip}", command]

    def ssh(self, command, **kw):
        kw.setdefault("stdin", subprocess.DEVNULL)
        return subprocess.run(self._ssh(command), **kw)

    def push(self, step, entries):
        """Make `step`'s folder in the machine: `repo`, the checkout as it stands (what Git tracks
        or would), and each of `entries`, {path in the folder: path here}."""
        with tempfile.TemporaryDirectory(prefix="janus-e2e-push-") as tmp:
            files = subprocess.run(["git", "ls-files", "-coz", "--exclude-standard"], cwd=ROOT,
                                   capture_output=True, check=True).stdout.split(b"\0")
            listed = os.path.join(tmp, "files")
            with open(listed, "wb") as f:
                f.write(b"\0".join(p for p in files if p and os.path.lexists(os.path.join(ROOT.encode(), p))))
            stage = os.path.join(tmp, "stage")
            os.makedirs(stage)
            for dest, src in entries.items():
                to = os.path.join(stage, dest)
                os.makedirs(os.path.dirname(to), exist_ok=True)
                # `-c`: a clone, which takes neither time nor space on one volume.
                subprocess.run(["cp", "-cR", os.path.realpath(src), to], check=True)
            there = shlex.quote(guest_dir(step))
            # `-n`: only what is listed. Git names another repository inside the checkout as one
            # folder, which would go in with all it ignores.
            self._copy_in(["-n", "-C", ROOT, "--null", "-T", listed], f"mkdir -p {there}/repo {there}/out && tar -xf - -C {there}/repo && git init -q {there}/repo")
            self._copy_in(["-C", stage, "."], f"tar -xf - -C {there}")

    def _copy_in(self, what, command):
        pack = subprocess.Popen(["/usr/bin/tar", "-cf", "-", "--no-xattrs", "--no-mac-metadata", *what], stdout=subprocess.PIPE)
        there = subprocess.run(self._ssh(command), stdin=pack.stdout, capture_output=True, text=True)
        pack.stdout.close()
        if there.returncode or pack.wait():
            raise Failure(f"没能把测试要用的文件放进虚拟机：{there.stderr.strip()[-500:]}")

    def pull(self, step, name, into):
        """Copy `name` of the step's folder out, into the folder `into`."""
        os.makedirs(into, exist_ok=True)
        pack = subprocess.Popen(self._ssh(f"tar -cf - --no-xattrs --no-mac-metadata -C {shlex.quote(guest_dir(step, name))} ."), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        # Without -P, tar writes nothing outside `into`, whatever the archive says.
        unpack = subprocess.run(["/usr/bin/tar", "-xf", "-", "-C", into], stdin=pack.stdout, capture_output=True, text=True)
        pack.stdout.close()
        if pack.wait() or unpack.returncode:
            raise Failure(f"没能从虚拟机取回 {name}：{unpack.stderr.strip()[-500:]}")

    def run(self, step, argv, env=None, cwd="repo", line=say):
        """Run `argv` in the step's folder, in the login session at the machine's screen
        (vm_guest.py): each line it prints goes to `line`; its exit code."""
        spec = {"step": step, "argv": argv, "cwd": guest_dir(step, cwd), "log": guest_dir(step, "log"),
                "env": {"PATH": f"{CLT}/usr/bin:{NODE_BIN}:/usr/bin:/bin:/usr/sbin:/sbin", "LANG": "en_US.UTF-8", GUEST: "1", **(env or {})}}
        p = subprocess.Popen(self._ssh(f"{CLT}/usr/bin/python3 -I {shlex.quote(guest_dir(step, 'repo', 'backend', 'e2e', 'vm_guest.py'))}"),
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, errors="replace")
        with p.stdin:
            p.stdin.write(json.dumps(spec))
        for text in p.stdout:
            line(text.rstrip("\n"))
        if p.wait() == 255:
            raise Failure("和虚拟机的连接断了：它中途退出，或者没有响应")
        return p.returncode

    def run_test(self, step, argv, env, into):
        """Run a test script (`argv`, in the checkout) that writes under `lib.scratch`: its lines are
        printed and what it wrote is copied into `into`, whether it passed or not, with the paths
        named in both the lines and the texts of `report/` changed to `into`. Its exit code."""
        there = guest_dir(step, "out")
        try:
            code = self.run(step, argv, {SCRATCH: there, **env}, line=lambda text: say(text.replace(there, into)))
        except BaseException:
            with contextlib.suppress(Failure, OSError):
                self._take_out(step, into)
            raise
        self._take_out(step, into)
        return code

    def _take_out(self, step, into):
        """`run_test`'s copy: made ready in a folder of its own first, for scenarios of this Mac's
        may still be writing into `into`."""
        with tempfile.TemporaryDirectory(prefix="janus-e2e-pull-") as tmp:
            self.pull(step, "out", tmp)
            for path in pathlib.Path(tmp, "report").rglob("*"):
                if path.suffix in (".md", ".json", ".log") and path.is_file():
                    path.write_bytes(path.read_bytes().replace(guest_dir(step, "out").encode(), into.encode()))
            for name in os.listdir(tmp):
                to = os.path.join(into, name)
                if name == "report":
                    shutil.copytree(os.path.join(tmp, name), to, dirs_exist_ok=True, copy_function=os.replace)
                else:
                    # Kept with --keep; beside this Mac's own of that name.
                    os.rename(os.path.join(tmp, name), to + "-vm" if os.path.lexists(to) else to)

    def close(self):
        """Stop the machine and wait until it is gone; nothing for one that `just e2e` started."""
        if self.guard:
            with contextlib.suppress(BrokenPipeError):
                self.guard.stdin.close()
            self.guard.wait()


def start():
    """A machine of this process's own, once no other runs on this Mac. It ends with
    `Machine.close`, or with this process."""
    ready()
    return Machine(guard=subprocess.Popen([sys.executable, "-I", os.path.join(HERE, "vm.py"), *map(str, size())], stdin=subprocess.PIPE,
                                          stdout=subprocess.PIPE, text=True, start_new_session=True))


@contextlib.contextmanager
def machine():
    """The machine for a test script: the one `just e2e` started for its steps, else its own."""
    ip = os.environ.get(RUNNING)
    m = Machine(ip) if ip else start()
    try:
        yield m
    finally:
        m.close()


# --- The guard: owns the machine, ends it when whoever asked for it is gone.

def _desktop(ip):
    """Someone is logged in at the machine's screen: the Dock runs."""
    return Machine(ip).ssh("pgrep -xq Dock", capture_output=True, timeout=15).returncode == 0


def _lower():
    """The process that runs the machine's processors, at a lower priority like every test
    (lib.lower_priority): the system starts it, so it does not inherit this one's."""
    out = subprocess.run(["lsof", "-t", os.path.join(vm_dir(NAME), "disk.img")], capture_output=True, text=True).stdout
    for pid in out.split():
        with contextlib.suppress(OSError):
            os.setpriority(os.PRIO_PROCESS, int(pid), 10)


def guard(cpus, memory):
    """Start the machine, print `ip <address>`, and end it once standard input closes: the process
    that asked holds the other end, which the system closes however that process ends."""
    def tell(text):
        with contextlib.suppress(OSError):
            print(" ".join(text.split()), flush=True)

    # Ctrl-C in the terminal reaches whoever asked, which closes the pipe; ending this process
    # politely ends the machine too.
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    ended = threading.Event()
    signal.signal(signal.SIGTERM, lambda *_: ended.set())
    threading.Thread(target=lambda: (sys.stdin.buffer.read(), ended.set()), daemon=True).start()

    lock = open(LOCK, "a+")
    queued = False
    while True:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except BlockingIOError:
            if not queued:
                tell("wait 测试的虚拟机正在运行，这台 Mac 上同时只开一台，排队等它结束……")
                queued = True
            if ended.wait(0.5):
                return
    p = None
    try:
        sweep(NAME)
        tart_do("clone", base_name(), NAME)
        # 1920x1200 at twice the pixels, in pixels: given in points it takes the density of this Mac's
        # screen, and none once that sleeps, which draws everything at half the size.
        tart_do("set", NAME, "--cpu", str(cpus), "--memory", str(memory * 1024), "--display", "3840x2400px@226")
        with tempfile.NamedTemporaryFile(prefix="janus-e2e-tart-") as log:
            # `caffeinate -i`: the Mac does not fall asleep under the tests while nobody is at it.
            # Its display may, and its screen may lock.
            p = subprocess.Popen(["caffeinate", "-i", *tart_run(NAME)], env=tart_env(), stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
            ip = wait_for(p, log.name, NAME, _desktop, ended)
        if ip:
            _lower()
            tell(f"ip {ip}")
        # A machine that ends by itself fails the tests' connection; nothing is left to guard.
        while not ended.wait(0.5) and p.poll() is None:
            pass
    except Failure as e:
        tell(f"failed {e}")
    finally:
        # Nothing in it is kept: it is not asked to shut down.
        if p and p.poll() is None:
            p.kill()
            p.wait()
        sweep(NAME)


if __name__ == "__main__":
    guard(int(sys.argv[1]), int(sys.argv[2]))
