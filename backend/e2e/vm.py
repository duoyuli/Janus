# @project-doc docs/operations/20261223-e2e_vm.md#vm_run
"""The macOS virtual machine all Swift tests and the tests with a user interface run in.

One machine at a time for the whole Mac, made for one run and gone after it: a guard process
(`guard`) clones it from the base `just e2e-vm setup` made (vm_setup.py), starts it with no window
and stops and deletes it once the process that asked for it closes the pipe between them or ends in
any other way, killed included. What the tests need is copied in over SSH and their reports are
copied out: the machine sees no folder of this Mac. Credentials go in only as `Given`, for the one
step that needs them.

    with vm.machine() as m:                       # the run's machine, or the one `just e2e` started
        m.push("product", {"bin/janus": path})    # the checkout and these, in the step's own folder
        code = m.run_test("product", ["python3", "…"], env, into)
"""

import contextlib
import fcntl
import io
import json
import os
import pathlib
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import threading
import urllib.parse

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

from lib import ROOT, SCRATCH, Failure, say  # noqa: E402
from vm_setup import ADMIN, CHROME_APP, CLT, DATA, LOCK, NODE_BIN, base_name, ready, ssh_options, sweep, tart_do, tart_env, tart_run, vm_dir, wait_for  # noqa: E402

# The run's machine, by one name: what an earlier guard could not delete (killed, the Mac restarted)
# is found and deleted under it before the next one starts.
NAME = "janus-e2e-run"
# Set by `just e2e` to the machine it started, for its steps: they use it and start none.
RUNNING = "JANUS_E2E_VM"
# Set in the machine: the test scripts there run what was built and copied in, and start no machine.
GUEST = "JANUS_E2E_GUEST"
# Written by the guard while its machine runs: the address, and who uses it.
RUNNING_NOW = os.path.join(DATA, "running.json")
# The machine's size, when the default does not suit this Mac.
CPUS, MEMORY = "JANUS_E2E_VM_CPUS", "JANUS_E2E_VM_MEMORY_GB"
# A step's folder in the machine; `out` in it is where its test writes what is copied back.
HOME = f"/Users/{ADMIN}"
# The folder in a step's folder that the credentials of `Given` are put in.
GIVEN = "given"


def running():
    """What the guard says of the machine that runs (`RUNNING_NOW`); nothing when none does. One that was
    killed leaves it behind: the lock is what counts."""
    try:
        with open(RUNNING_NOW, encoding="utf-8") as f, open(LOCK, "a+") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return {}
            except BlockingIOError:
                return json.load(f)
    except (FileNotFoundError, ValueError):
        return {}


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


# A name whose value is a credential: of a header, a URL's parameter, a cookie, a field in JSON.
NAMED = re.compile(r"(key|token|secret|password|passwd|pwd|pass|auth|authorization|cookie|credentials?|signature|sig|session|sessionid|sid)$", re.I)
# What looks like one whatever its name: letters and digits mixed at length. A version, a date or
# words joined by hyphens do not.
LOOKS = re.compile(r"(?=[A-Za-z]*[0-9])(?=[0-9]*[A-Za-z])[A-Za-z0-9]{16}")
HOST = re.compile(r"[\w-]+(\.[\w-]+)*\.[a-z]{2,24}")


def embedded(value):
    """The credentials inside a longer `value`, each as it would be printed on its own: in lines of
    headers, a URL (its password, its parameters), `name=value` pairs, or JSON. What stands around
    them (names, hosts, ordinary words) is not among them."""
    with contextlib.suppress(ValueError):
        held = json.loads(value)
        if isinstance(held, (dict, list)):
            return {part for name, text in fields(held) for part in _of(name, text) | embedded(text)}
    found = set()
    for line in value.splitlines():
        header = re.match(r"\s*([A-Za-z][\w-]*)\s*:(?!//)\s*(.+)", line)
        if header:
            found |= _of(*header.groups())
        # The value may hold pairs of its own: each `name=` is looked at.
        for name, text in re.findall(r"([\w.-]+)=(?=([^\s&#\"']+))", line):
            found |= _of(name, text) | _of(name, re.split("[,;]", text)[0])
        for scheme in re.finditer(r"\bbearer(?:\s|%20|\+)+([^\s,;&\"']+)", line, re.I):
            found |= _of("token", scheme[1])
        for user in re.findall(r"://([^/?#\s]*)@", line):
            name, _, password = user.partition(":")
            found |= _of("user", name) | _of("password", password)
        for word in re.split(r"[\s,;&=?#\"'<>(){}\[\]/:@|]+", re.sub(r"://[^/?#\s]*", " ", line)):
            found |= _of("", word)
    return found


def fields(value, name=""):
    """Each text in a JSON value, with the name of its field (of its list's, in a list)."""
    if isinstance(value, dict):
        return [pair for key, v in value.items() for pair in fields(v, key)]
    if isinstance(value, list):
        return [pair for v in value for pair in fields(v, name)]
    return [(name, value)] if isinstance(value, str) else []


def _of(name, text):
    """`text` when it is a credential, by its `name` or its looks: as it stands, without the scheme
    before it (`Bearer …`), and as a URL encodes it."""
    text = text.strip(" \t\"'")
    if NAMED.search(name):
        plain = urllib.parse.unquote(text)
        scheme = re.match(r"[\w-]+\s+(\S.*)", plain) if re.search(r"auth(orization)?$", name, re.I) else None
        return {text, plain} | ({scheme[1]} if scheme else set())
    return {text, urllib.parse.unquote(text)} if LOOKS.search(text) and not re.search(r"[\s/=:,;]", text) and not HOST.fullmatch(text) else set()


class Given:
    """Credentials a step takes along. `files`, {path: bytes}, are put into the step's folder
    `GIVEN` over the connection alone, never on this Mac's disk or a command line; `secrets` are the
    values in them, looked for whole and by the credentials inside them (`embedded`); `left`, paths
    in the step's `out`, is where its test keeps copies: they stay in the machine. Everything that
    comes back passes through `line` or `copy` before it is printed or written; `leaked` names where
    a value was found. `private` are values overwritten the same way that are no credentials (the
    address of a model): finding one is no leak."""

    # What a value found in the output is overwritten with, as long as it was: the archive the
    # files come in, and a database in it, stay readable. Shorter values are not looked for.
    MASK, PRIVATE, SHORTEST = b"[secret]", b"[hidden]", 8

    def __init__(self, files, secrets, left=(), private=()):
        self.files, self.left, self.leaked = files, list(left), []
        self.secrets = self._forms({s for value in secrets for s in {value} | embedded(value)})
        self.values = sorted({*self.secrets, *self._forms(private)}, key=len, reverse=True)

    def _forms(self, values):
        # Also as they stand in JSON, a value itself in a text of JSON included.
        forms = {form for s in values for once in (s, json.dumps(s)[1:-1], json.dumps(s, ensure_ascii=False)[1:-1])
                 for form in (once, json.dumps(once)[1:-1])}
        return sorted((f.encode() for f in forms if len(f.encode()) >= self.SHORTEST), key=len, reverse=True)

    def spans(self, data):
        """Where values stand in `data`, [start, end] in order; those that overlap are one."""
        each = []
        for v in self.values:
            at = data.find(v)
            while at >= 0:
                each.append([at, at + len(v)])
                at = data.find(v, at + 1)
        merged = []
        for start, end in sorted(each):
            if merged and start < merged[-1][1]:
                merged[-1][1] = max(end, merged[-1][1])
            else:
                merged.append([start, end])
        return merged

    def mask(self, data):
        return self._mask(data, self.spans(data))

    def _mask(self, data, spans):
        out, at = [], 0
        for start, end in spans:
            out += [data[at:start], self.over(data[start:end])]
            at = end
        return b"".join([*out, data[at:]])

    def over(self, value):
        return (self.MASK if any(s in value for s in self.secrets) else self.PRIVATE).ljust(len(value), b"*")

    def found(self, data):
        return any(self.over(v) in data for v in self.secrets)

    def line(self, text):
        raw = text.encode()
        masked = self.mask(raw).decode()
        if any(s in raw for s in self.secrets) and "输出" not in self.leaked:
            self.leaked.append("输出")
        return masked

    def copy(self, source, to):
        """Copy the stream `source` into `to`, masked, also where a value lies across two reads."""
        keep, held = max(map(len, self.values), default=1) - 1, b""
        while block := source.read(1 << 20):
            held += block
            # The end may be the beginning of a value: it waits for the next block, unmasked, for a
            # value may hold a shorter one that is already whole.
            done, spans = max(0, len(held) - keep), []
            for start, end in self.spans(held):
                if start < done:
                    spans.append([start, end])
                    done = max(done, end)
            to.write(self._mask(held[:done], spans))
            held = held[done:]
        to.write(self.mask(held))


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

    def give(self, step, given):
        """Put the files of `given` into the step's folder `GIVEN`, for its user alone."""
        packed = io.BytesIO()
        with tarfile.open(fileobj=packed, mode="w") as tar:
            for path, data in given.files.items():
                info = tarfile.TarInfo(path)
                info.size, info.mode = len(data), 0o600
                tar.addfile(info, io.BytesIO(data))
        there = shlex.quote(guest_dir(step, GIVEN))
        # What it says on failing is not passed on: this archive is no text to print.
        if self.ssh(f"umask 077 && rm -rf {there} && mkdir -p {there} && tar -xf - -C {there}", stdin=None, input=packed.getvalue(), capture_output=True).returncode:
            raise Failure("没能把测试要用的凭据放进虚拟机")

    def pull(self, step, name, into, given=None):
        """Copy `name` of the step's folder out, into the folder `into`; with `given`, without what
        it leaves in the machine and masked on the way."""
        os.makedirs(into, exist_ok=True)
        leave = "".join(f" --exclude {shlex.quote('./' + path)}" for path in (given.left if given else ()))
        pack = subprocess.Popen(self._ssh(f"tar -cf - --no-xattrs --no-mac-metadata{leave} -C {shlex.quote(guest_dir(step, name))} ."), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        with tempfile.TemporaryFile("w+") as said:
            # Without -P, tar writes nothing outside `into`, whatever the archive says.
            unpack = subprocess.Popen(["/usr/bin/tar", "-xf", "-", "-C", into], stdin=subprocess.PIPE if given else pack.stdout, stdout=said, stderr=said)
            if given:
                with contextlib.suppress(BrokenPipeError), unpack.stdin:
                    given.copy(pack.stdout, unpack.stdin)
            pack.stdout.close()
            if pack.wait() or unpack.wait():
                said.seek(0)
                raise Failure(f"没能从虚拟机取回 {name}：{said.read().strip()[-500:]}")

    def run(self, step, argv, env=None, cwd="repo", line=say):
        """Run `argv` in the step's folder, in the login session at the machine's screen
        (vm_guest.py): each line it prints goes to `line`; its exit code."""
        spec = {"step": step, "argv": argv, "cwd": guest_dir(step, cwd), "log": guest_dir(step, "log"),
                "env": {"PATH": f"{CLT}/usr/bin:{NODE_BIN}:/usr/bin:/bin:/usr/sbin:/sbin", "LANG": "en_US.UTF-8", GUEST: "1", **(env or {})}}
        p = subprocess.Popen(self._ssh(f"{CLT}/usr/bin/python3 -I {shlex.quote(guest_dir(step, 'repo', 'backend', 'e2e', 'vm_guest.py'))}"),
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, errors="replace")
        try:
            with p.stdin:
                p.stdin.write(json.dumps(spec))
            for text in p.stdout:
                line(text.rstrip("\n"))
            p.wait()
        finally:
            # Interrupted: the connection would stay, and go on writing to wherever this was printing.
            if p.poll() is None:
                p.kill()
                p.wait()
            p.stdout.close()
        if p.returncode == 255:
            raise Failure("和虚拟机的连接断了：它中途退出，或者没有响应")
        return p.returncode

    def run_test(self, step, argv, env, into, given=None):
        """Run a test script (`argv`, in the checkout) that writes under `lib.scratch`: its lines are
        printed and what it wrote is copied into `into`, whether it passed or not, with the paths
        named in both the lines and the texts of `report/` changed to `into`. Its exit code.
        `given` is in the machine only meanwhile."""
        there = guest_dir(step, "out")
        try:
            if given:
                self.give(step, given)
            code = self.run(step, argv, {SCRATCH: there, **env},
                            line=lambda text: say((given.line(text) if given else text).replace(there, into)))
        except BaseException:
            with contextlib.suppress(Failure, OSError):
                self._take_out(step, into, given)
            raise
        finally:
            if given:
                # The other steps of `just e2e` go on in this machine. One that no longer answers is
                # deleted with it.
                with contextlib.suppress(Failure, OSError):
                    self.ssh(f"rm -rf {shlex.quote(guest_dir(step, GIVEN))}", capture_output=True)
        self._take_out(step, into, given)
        return code

    def _take_out(self, step, into, given=None):
        """`run_test`'s copy: made ready in a folder of its own first, for scenarios of this Mac's
        may still be writing into `into`."""
        with tempfile.TemporaryDirectory(prefix="janus-e2e-pull-") as tmp:
            self.pull(step, "out", tmp, given)
            if given:
                given.leaked += [str(p.relative_to(tmp)) for p in sorted(pathlib.Path(tmp).rglob("*"))
                                 if p.is_file() and not p.is_symlink() and given.found(p.read_bytes())]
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

    def close(self, keep=None):
        """Stop the machine and wait until it is gone; nothing for one that `just e2e` started. With `keep`,
        it is shut down in order and stays as the machine of that name, in place of an earlier one."""
        if self.guard:
            with contextlib.suppress(BrokenPipeError):
                if keep:
                    self.guard.stdin.write(f"keep {keep}\n")
                self.guard.stdin.close()
            said = self.guard.stdout.read()
            self.guard.wait()
            if keep and "kept" not in said.split("\n"):
                raise Failure(f"没有存下来：{said.strip() or '看管它的进程退出了'}")


def start(source=None, holder="Janus 的测试", cpus=None, first=False):
    """A machine of this process's own, once no other runs on this Mac: a clone of the base, or of `source`
    (the machine of a copy, macvm.py). It ends with `Machine.close`, or with this process. `holder` is who
    uses it, for whoever waits. With `first` it gets the processors as soon as anything else here does, for
    measuring how fast something is; a test waits for what the person leaves."""
    ready()
    many, memory = size()
    return Machine(guard=subprocess.Popen([sys.executable, "-I", os.path.join(HERE, "vm.py"), str(cpus or many), str(memory), source or base_name(), holder, *(["first"] if first else [])], stdin=subprocess.PIPE,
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


def _keep(p, ip, name):
    """Shut the machine down in order and give it the name `name`, in place of an earlier one."""
    Machine(ip).ssh("sudo shutdown -h now", capture_output=True)
    try:
        p.wait(120)
    except subprocess.TimeoutExpired:
        raise Failure("虚拟机 120 秒内没有关机") from None
    sweep(name)
    tart_do("rename", NAME, name)


def guard(cpus, memory, source, holder, first=""):
    """Start the machine, a clone of `source`, print `ip <address>`, and end it once standard input
    closes: the process that asked holds the other end, which the system closes however that process
    ends. `keep <name>`, said before that, keeps it (`_keep`)."""
    def tell(text):
        with contextlib.suppress(OSError):
            print(" ".join(text.split()), flush=True)

    # Ctrl-C in the terminal reaches whoever asked, which closes the pipe; ending this process
    # politely ends the machine too.
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
    ended = threading.Event()
    signal.signal(signal.SIGTERM, lambda *_: ended.set())
    said = []

    def hear():
        # The descriptor, not `sys.stdin`: Python aborts when it exits with a thread reading that.
        said.append(b"".join(iter(lambda: os.read(0, 4096), b"")).decode())
        ended.set()

    threading.Thread(target=hear, daemon=True).start()

    lock = open(LOCK, "a+")
    queued = False
    while True:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except BlockingIOError:
            if not queued:
                user = running().get("for")
                tell(f"wait 测试的虚拟机正在运行{f'（{user}在用）' if user else ''}，这台 Mac 上同时只开一台，排队等它结束……")
                queued = True
            if ended.wait(0.5):
                return
    p = None
    try:
        sweep(NAME)
        tart_do("clone", source, NAME)
        # 1920x1200 at twice the pixels, in pixels: given in points it takes the density of this Mac's
        # screen, and none once that sleeps, which draws everything at half the size.
        tart_do("set", NAME, "--cpu", str(cpus), "--memory", str(memory * 1024), "--display", "3840x2400px@226")
        with tempfile.NamedTemporaryFile(prefix="janus-e2e-tart-") as log:
            # `caffeinate -i`: the Mac does not fall asleep under the tests while nobody is at it.
            # Its display may, and its screen may lock.
            p = subprocess.Popen(["caffeinate", "-i", *tart_run(NAME)], env=tart_env(), stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
            ip = wait_for(p, log.name, NAME, _desktop, ended)
        if ip:
            if not first:
                _lower()
            with open(RUNNING_NOW, "w", encoding="utf-8") as f:
                json.dump({"ip": ip, "for": holder}, f, ensure_ascii=False)
            tell(f"ip {ip}")
        # A machine that ends by itself fails the tests' connection; nothing is left to guard.
        while not ended.wait(0.5) and p.poll() is None:
            pass
        if ip and said and said[0].startswith("keep "):
            _keep(p, ip, said[0].split()[1])
            tell("kept")
    except Failure as e:
        tell(f"failed {e}")
    finally:
        # Nothing in it is kept: it is not asked to shut down.
        if p and p.poll() is None:
            p.kill()
            p.wait()
        sweep(NAME)
        with contextlib.suppress(FileNotFoundError):
            os.remove(RUNNING_NOW)


if __name__ == "__main__":
    guard(int(sys.argv[1]), int(sys.argv[2]), *sys.argv[3:6])
