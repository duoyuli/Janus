"""Shared pieces of the end-to-end tests.

A scratch Janus home and teams outside the checkout, a server on a free port of 127.0.0.1 (never the
person's own 7878; two test runs, for example two Janus tasks in their own worktrees, do not collide), the HTTP API the app uses, the board's MCP endpoint the agents use, the
scripted ACP agent standing in for Codex and Claude Code, and the app driven through its
snapshot command channel. Only the standard library: the scripts run with `python3 -I`.
"""

import hashlib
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
from http.client import HTTPConnection

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import system  # noqa: E402
from shell_env import undo_xcrun  # noqa: E402

# Everything the scripts start sees the environment of the terminal they were typed in, not the
# one xcrun gave this Python: cargo would compile the crates with C sources again for each.
undo_xcrun(os.environ)
ROOT = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True,
                      cwd=os.path.dirname(os.path.abspath(__file__))).stdout.strip()
def free_addr():
    """A port nothing listens on right now. The system hands out ports from its ephemeral range,
    so it is never the person's own 7878."""
    import socket
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return f"127.0.0.1:{s.getsockname()[1]}"


ADDR = free_addr()
FAKE_AGENT = os.path.join(ROOT, "backend", "testdata", "fake_acp.py")
# The npm packages Janus runs for the built-in runtimes (backend/crates/janus-agents/src/runtimes/mod.rs `RUNTIMES`).
RUNTIME_PACKAGES = {"codex": "@agentclientprotocol/codex-acp", "claude": "@agentclientprotocol/claude-agent-acp"}
STAND_IN_VERSION = "9.9.9"
# Runtimes whose version Janus fixes (`Fixed` in backend/crates/janus-agents/src/runtimes/mod.rs): the stand-in sits in the
# directory of that very version, since Janus starts nothing else.
FIXED_RUNTIMES = {"pi": ("pi-acp", "0.0.35-pi1.7.0-j4")}
# Runtimes that are the agent's own program, from npm (`Source::NpmProgram`, `Source::NpmPacked`): the package, and
# where in the version directory the program sits (`program_in`: the package for this platform, or for a packed
# program where Janus unpacked it).
PROGRAM_RUNTIMES = {"opencode": ("@opencode/cli", f"node_modules/@opencode/cli-{system.NPM_PLATFORM}/bin/{system.program('opencode')}"),
                    "grok": ("@xai-official/grok", system.program("grok"))}
# The names that may stand at the top of Janus home: `layout::TOP` in backend/crates/janus-base/src/layout/mod.rs.
HOME_TOP = {"README.md", "config.toml", "janus.pid", "bin", "data", "work", "cache", "tmp", "logs", "backups"}


def home_db(home):
    """The database of a Janus home: `data/janus.db`, or at the top in a home an older release wrote."""
    new = os.path.join(home, "data", "janus.db")
    return new if os.path.exists(new) else os.path.join(home, "janus.db")


def paths_with(home, id_):
    """Every path in a Janus home whose name holds `id_`: what is left of an object after deleting it."""
    found = []
    for root, dirs, files in os.walk(home):
        found += [os.path.join(root, n) for n in dirs + files if id_ in n]
    return found


def foreign(home):
    """What stands at the top of a Janus home that is not Janus's."""
    return sorted(set(os.listdir(home)) - HOME_TOP - {".DS_Store"})

_print = threading.Lock()


# Set for a test running in the virtual machine (vm.Machine.run_test): the folder its run writes to,
# which is copied back.
SCRATCH = "JANUS_E2E_SCRATCH"


def scratch(prefix):
    """A new folder for one run, `<tmp>/<prefix>` and mkdtemp's eight characters. Its report stays
    there for the person to look at; this kind's folders more than a day old are removed first, so
    they do not pile up (only names mkdtemp made: `janus-e2e-builds` is a cache, not a run)."""
    if os.environ.get(SCRATCH):
        os.makedirs(os.environ[SCRATCH], exist_ok=True)
        return os.environ[SCRATCH]
    base = tempfile.gettempdir()
    made = re.compile(re.escape(prefix) + r"[A-Za-z0-9_]{8}")
    cutoff = time.time() - 24 * 3600
    for name in os.listdir(base):
        path = os.path.join(base, name)
        if made.fullmatch(name) and os.path.isdir(path) and os.path.getmtime(path) < cutoff:
            shutil.rmtree(path, ignore_errors=True)
    return tempfile.mkdtemp(prefix=prefix)


def clean_commit():
    """The commit checked out here; None when there is anything in the working tree that is not in it."""
    git = lambda *args: subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout.strip()
    return None if git("status", "--porcelain", "--untracked-files=all") else git("rev-parse", "HEAD")


def say(msg):
    with _print:
        print(msg, flush=True)


def run(cmd, **kw):
    return subprocess.run(cmd, check=True, **kw)


# @project-doc docs/operations/20261031-testing.md#e2e_lock
# One end-to-end run at a time on this machine:
# runs from several worktrees at once slowed each other until scenarios timed out.
E2E_LOCK = system.lock_file("janus-e2e")
# Set while a run holds the lock, so the steps `just e2e` starts (themselves e2e entry points) run
# under their parent's lock instead of waiting for it.
E2E_LOCK_HELD = "JANUS_E2E_LOCK_HELD"
# One full `cargo test` at a time (`just test`, also step 2 of `just e2e`). A lock of its own: a
# full run inside `just e2e` waits for it while holding the e2e lock, and a `just test` run on its
# own never asks for the e2e lock, so neither can wait on the other for good.
TEST_LOCK = system.lock_file("janus-cargo-test")
TEST_LOCK_HELD = "JANUS_TEST_LOCK_HELD"
_held_lock = []


def machine_lock(what, path=E2E_LOCK, held=E2E_LOCK_HELD, kind="端到端测试"):
    """Wait until no other run of this `kind` is going on this machine (the lock at `path`), then
    hold the lock until this process ends (the system releases it however the process ends).
    `what` names this run to the ones that queue behind it, except in CI, whose log is public;
    `held` is set for the processes this one starts, which then run under it instead of waiting.
    What `let_go` takes to end it sooner; none where a process above this one holds the lock."""
    if os.environ.get(held):
        return None
    # Not opened to append: on Windows such a file cannot be emptied.
    with open(path, "a"):
        pass
    f = open(path, "r+")
    if not system.lock(f, wait=False):
        f.seek(0)
        who = "" if os.environ.get("CI") else f"（{f.read().strip() or '没有写明是谁'}）"
        say(f"另一套{kind}正在运行{who}，排队等它结束……")
        start = time.time()
        system.lock(f, wait=True)
        say(f"轮到这一套了，排队 {time.time() - start:.0f} 秒")
    f.seek(0)
    f.truncate()
    f.write(f"{what}，进程 {os.getpid()}，目录 {ROOT}，{time.strftime('%H:%M:%S')} 开始")
    f.flush()
    os.environ[held] = "1"
    _held_lock.append(f)
    return f, held


def let_go(lock):
    """End a `machine_lock` before this process does."""
    f, held = lock
    _held_lock.remove(f)
    del os.environ[held]
    f.close()


def waiting(path=E2E_LOCK, but=""):
    """The processes that wait for the lock at `path`, which this one holds: they have its file open.
    Those with `but` in their command are left out."""
    pids = {int(p) for p in subprocess.run(["lsof", "-t", path], capture_output=True, text=True).stdout.split()} - {os.getpid()}
    named = ((p, subprocess.run(["ps", "-o", "args=", "-p", str(p)], capture_output=True, text=True).stdout.strip()) for p in pids)
    return [p for p, args in named if args and not (but and but in args)]


# How many things an end-to-end run does at once:
# `--jobs N`, else this variable, else the checkout's `.env`, else `DEFAULT_JOBS`.
JOBS = "JANUS_E2E_JOBS"
DEFAULT_JOBS = 6


def _dotenv(name):
    """`name` as the `.env` of this checkout sets it, else as the main checkout's does (a
    worktree's run follows what the person set once at the repository's root). Nothing else is
    read: no other variable, no folder above the checkout."""
    common = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=ROOT,
                            capture_output=True, text=True).stdout.strip()
    for root in dict.fromkeys([ROOT] + ([os.path.dirname(common)] if common else [])):
        try:
            with open(os.path.join(root, ".env")) as f:
                lines = f.read().splitlines()
        except OSError:
            continue
        for line in lines:
            key, eq, value = line.strip().removeprefix("export ").partition("=")
            if eq and key.strip() == name:
                return value.split(" #")[0].strip().strip("'\"")
    return None


def jobs(given=None):
    """The run's number of things at once: `given` (its `--jobs`), else `JANUS_E2E_JOBS`, else
    the `.env`, else `DEFAULT_JOBS`."""
    for value, where in ((given, "--jobs"), (os.environ.get(JOBS), JOBS), (_dotenv(JOBS), f"{JOBS}（.env）")):
        if value is None or value == "":
            continue
        try:
            n = int(value)
        except ValueError:
            n = 0
        if n < 1:
            sys.exit(f"{where} 要是正整数，现在是 {value!r}")
        return n
    return DEFAULT_JOBS


def lower_priority():
    """Run this process and everything it starts at a lower priority (nice 10), so the person
    can keep using the Mac while the tests run: the tests still get every core the person leaves
    idle. Not `taskpolicy -b`: on Apple silicon that keeps a process to the efficiency cores."""
    system.lower_priority()


# Set by `just e2e` (backend/e2e/all.py) to the service it built before its steps: a test that
# finds it uses that binary and builds nothing.
SERVER_BUILT = "JANUS_SERVER_BUILT"


def build_server(**kw):
    """Build the service from this checkout (debug) and return its binary, wherever cargo puts it
    (`CARGO_TARGET_DIR` included). The one `just e2e` already built is returned as it is.
    `kw` goes to the build's subprocess."""
    built = os.environ.get(SERVER_BUILT)
    if built:
        if not os.path.isfile(built):
            raise Failure(f"{SERVER_BUILT} 指的服务不存在：{built}")
        return built
    backend = os.path.join(ROOT, "backend")
    run(["cargo", "build", "--locked", "-q"], cwd=backend, **kw)
    meta = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=backend,
                          capture_output=True, text=True, check=True).stdout
    return os.path.join(json.loads(meta)["target_directory"], "debug", system.program("janus"))


def server_files(binary):
    """What the service needs in the virtual machine (vm.Machine.push): the programs it
    starts are beside it."""
    return {f"bin/{name}": os.path.join(os.path.dirname(binary), name) for name in ("janus", "janus-code-mode", "janus-file-text")}


class Failure(Exception):
    """A check that the rest of a scenario depends on did not hold."""


class Checks:
    """The checks of one scenario: each is printed and kept for the report, with when it was made
    (`at`, seconds since the scenario began), so the report shows where a scenario's time went.
    `budget` is the seconds the scenario may take, when it has one."""

    def __init__(self, name):
        self.name, self.items, self.error, self.seconds = name, [], None, 0.0
        self.at, self.began, self.budget = [], time.time(), None

    def __call__(self, ok, what):
        ok = bool(ok)
        self.items.append((ok, what))
        self.at.append(time.time() - self.began)
        say(f"  {'✓' if ok else '✗'} [{self.name}] {what}")
        return ok

    def must(self, ok, what):
        if not self(ok, what):
            raise Failure(what)

    @property
    def passed(self):
        return self.error is None and all(ok for ok, _ in self.items)


def wait(pred, what, timeout=60.0, every=0.2):
    """Poll `pred` until it returns something truthy; that value is returned."""
    end = time.time() + timeout
    last = None
    while time.time() < end:
        try:
            v = pred()
        except (OSError, ApiError, ValueError) as e:
            # The server restarting, a request refused for now, a file half written: retried.
            last, v = e, None
        if v:
            return v
        time.sleep(every)
    raise Failure(f"等待超时（{timeout:.0f} 秒）：{what}" + (f"；最后一次出错：{last}" if last else ""))


def ask_steward(api, text, images=(), timeout=120):
    """`text` written to the steward in the app's conversation, and its reply once there (the message, as the
    conversation shows it): the request itself only keeps what is said. `api` is a server's or a scenario's."""
    said = api("POST", "/api/steward/messages", {"text": text, "images": list(images)})["id"]

    def reply():
        messages = api("GET", "/api/steward?lang=zh")["messages"]
        at = next((i for i, m in enumerate(messages) if m["id"] == said), None)
        if at is None:
            raise Failure("对话清空了，这句没有回答")
        if messages[at]["delivery"]:
            raise Failure(f"管家{messages[at]['delivery']['text']}")
        return next((m for m in messages[at + 1:] if m["kind"] == "reply"), None)
    return wait(reply, f"管家回答「{text[:40]}」", timeout, every=0.05)


class ApiError(Exception):
    """A refused request: its status, its words as one line (`message`) and the problem behind
    them (`{"error": Problem, "message": …}`)."""

    def __init__(self, code, body):
        try:
            said = json.loads(body)
        except ValueError:
            said = None
        problem = said.get("error") if isinstance(said, dict) else None
        text = said["message"] if isinstance(problem, dict) and isinstance(said.get("message"), str) else body
        super().__init__(f"{code} {text}")
        self.code, self.text, self.problem = code, text, problem


# The Janus home of the server at each address (`Server`, the Mac app's own): a request to it
# carries that home's local token, as the Mac app's and the `janus` command's do.
HOMES = {}


def local_token(home):
    """The local token of `home`, read as the app reads it; None before the server made it."""
    try:
        with open(os.path.join(home, "data", "secrets", "local-token")) as f:
            return f.read().strip() or None
    except OSError:
        return None


class Whole(HTTPConnection):
    """Sends a request in one piece. In two, as Python does, one refused for its headers is answered
    and hung up on before its body is there, and Windows then drops the answer (WinError 10053)."""

    held = None

    def endheaders(self, *args, **kw):
        self.held = []
        super().endheaders(*args, **kw)
        whole, self.held = b"".join(self.held), None
        self.send(whole)

    def send(self, data):
        if self.held is None:
            super().send(data)
        else:
            self.held.append(data)


class WholeRequests(urllib.request.HTTPHandler):
    def http_open(self, req):
        return self.do_open(Whole, req)


ASK = urllib.request.build_opener(WholeRequests)


def http(addr, method, path, body=None, timeout=30, raw=False, headers=None, local=True):
    """One request to Janus; JSON in and out unless `raw`. HTTP errors raise ApiError. It asks as
    the app on this Mac asks, with the local token of the home at `addr`, unless `local` is False
    (a page, an agent's `curl`)."""
    data = None if body is None else (body if isinstance(body, bytes) else json.dumps(body).encode())
    sent = {"Content-Type": "application/json"}
    token = local_token(HOMES[addr]) if local and addr in HOMES else None
    if token:
        sent["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(f"http://{addr}{path}", data=data, method=method, headers={**sent, **(headers or {})})
    try:
        with ASK.open(req, timeout=timeout) as r:
            out = r.read()
            if raw:
                return r.status, out, dict(r.headers)
            return json.loads(out) if out else None
    except urllib.error.HTTPError as e:
        raise ApiError(e.code, e.read().decode(errors="replace")) from None


def stand_in_shim(python):
    """The Node script the stand-in runtime package's `bin` points at: it hands stdio and
    its arguments to fake_acp.py and exits with its status, so Janus's real Node launch path runs unchanged. Asked to
    stop, it leaves that to the agent (which gets the same TERM, as one process group) and exits
    once the agent has: an agent slow to stop (`exit-hold`) holds the runtime up as well."""
    return ("// Stand-in runtime for Janus's end-to-end test: the scripted agent speaks ACP on stdio.\n"
            "process.on('SIGTERM', () => {});\n"
            "const { spawnSync } = require('child_process');\n"
            f"const r = spawnSync({json.dumps(python)}, [{json.dumps(FAKE_AGENT)}, ...process.argv.slice(2)], {{ stdio: 'inherit' }});\n"
            "process.exit(r.status === null ? 1 : r.status);\n")


class Registry:
    """A stand-in npm registry on 127.0.0.1: what the server's runtime checks read when it runs with
    `npm_config_registry` pointing here, so they never reach npm. Every package's latest version is
    the stand-in runtimes' until a scenario sets another (`latest[package]`); the packages asked
    about are recorded in `asked`. A package in `held` gets no answer until its event is set: a
    scenario stops the server's update check there, before it can install anything.

    It also serves a tarball for each version it names, built the way `stand_in_runtimes` builds
    the installed directory (a Node script handing stdio to fake_acp.py), with the `dist` hashes
    npm checks. That lets the automatic update's real `npm install` run against it."""

    def __init__(self, python=None):
        import base64
        import hashlib
        import http.server
        import io
        import tarfile
        from urllib.parse import unquote
        reg = self
        self.latest, self.asked, self.tarballs, self.held = {}, [], {}, {}
        self.python = python or sys.executable

        def tarball(name, version):
            """(file name, gzip tar bytes) of one installable package."""
            key = f"{name.replace('/', '-')}-{version}.tgz"
            if key not in reg.tarballs:
                pkg = {"name": name, "version": version, "bin": {name.split("/")[-1]: "shim.js"}}
                shim = stand_in_shim(reg.python)
                buf = io.BytesIO()
                with tarfile.open(fileobj=buf, mode="w:gz") as tar:
                    for path, text in (("package/package.json", json.dumps(pkg)), ("package/shim.js", shim)):
                        data = text.encode()
                        info = tarfile.TarInfo(path)
                        info.size, info.mode, info.mtime = len(data), 0o644, 0
                        tar.addfile(info, io.BytesIO(data))
                reg.tarballs[key] = buf.getvalue()
            return key, reg.tarballs[key]

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                path = unquote(self.path.split("?", 1)[0])
                if path.startswith("/tarballs/"):
                    data = reg.tarballs.get(path[len("/tarballs/"):])
                    if data is None:
                        self.send_error(404)
                        return
                    self.send_response(200)
                    self.send_header("Content-Type", "application/octet-stream")
                    self.send_header("Content-Length", str(len(data)))
                    self.end_headers()
                    self.wfile.write(data)
                    return
                name = path.lstrip("/")
                reg.asked.append(name)
                if name in reg.held:
                    reg.held[name].wait(120)
                latest = reg.latest.get(name, STAND_IN_VERSION)
                versions = {}
                for v in dict.fromkeys([STAND_IN_VERSION, latest]):
                    key, data = tarball(name, v)
                    versions[v] = {"name": name, "version": v, "dist": {
                        "tarball": f"{reg.url}tarballs/{key}",
                        "shasum": hashlib.sha1(data).hexdigest(),
                        "integrity": "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode(),
                    }}
                body = json.dumps({"name": name, "dist-tags": {"latest": latest}, "versions": versions,
                                   "time": {v: "2026-11-20T00:00:00.000Z" for v in versions}}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *args):
                pass

        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.httpd.server_address[1]}/"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def close(self):
        """Stop answering: a scenario uses this to make the next real `npm install` fail offline."""
        self.httpd.shutdown()
        self.httpd.server_close()


class Server:
    """A Janus server on a scratch home. The person's home folder as it sees it (本机环境,
    `JANUS_HOST_HOME`) is `host_home`, a stand-in beside `home` unless given: a test server never
    reads or writes the real one by accident (only the real-agent smoke test asks for it). Nor does it
    download OpenAI's program for operating a Mac: its feed is not there unless `env` names one."""

    def __init__(self, binary, home, log, addr=ADDR, env=None, host_home=None):
        self.binary, self.home, self.log, self.addr, self.env = binary, home, log, addr, env or {}
        HOMES[addr] = home
        if "JANUS_HOST_HOME" in self.env:
            raise Failure("给 Server 的 host_home，不要写进 env")
        self.host_home = host_home or home.rstrip("/") + "-host"
        os.makedirs(self.host_home, exist_ok=True)
        self.proc = None

    def start(self):
        env = {**os.environ, "JANUS_HOME": self.home, "JANUS_ADDR": self.addr, "JANUS_HOST_HOME": self.host_home,
               "JANUS_COMPUTER_USE_URL": "file:///nonexistent/",
               # The Artifact pages for other devices stay off the network.
               "JANUS_OTHER_DEVICES_HOST": "::1", **self.env}
        self.proc = subprocess.Popen([self.binary], env=env, stdout=open(self.log, "a"), stderr=subprocess.STDOUT)
        for _ in range(300):
            if self.proc.poll() is not None:
                raise Failure(f"{self.binary} 退出了（{self.proc.returncode}），见 {self.log}{self.tail()}")
            try:
                return http(self.addr, "GET", "/api/meta", timeout=2)
            except (OSError, ApiError):
                time.sleep(0.2)
        raise Failure(f"{self.binary} 在 {self.addr} 上没有响应，见 {self.log}{self.tail()}")

    def tail(self, n=40):
        """The log's last `n` lines, for a failure to carry: the log may be gone by the time
        someone reads the failure (the upgrade test removes its folder)."""
        try:
            with open(self.log, errors="replace") as f:
                lines = f.read().splitlines()[-n:]
        except OSError:
            return ""
        return "\n日志最后 {} 行：\n{}".format(len(lines), "\n".join(lines)) if lines else ""

    def stop(self):
        if self.proc and self.proc.poll() is None:
            system.ask_to_end(self.proc)
            try:
                self.proc.wait(15)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()


class Mcp:
    """The board's MCP endpoint as an agent reaches it: the URL Janus gave its session."""

    def __init__(self, url):
        self.url = url
        self.addr, self.path = url.split("://", 1)[1].split("/", 1)
        self.path = "/" + self.path

    def post(self, payload):
        """(HTTP status, JSON body or None)."""
        try:
            status, out, _ = http(self.addr, "POST", self.path, payload, raw=True, timeout=200)
            return status, (json.loads(out) if out else None)
        except ApiError as e:
            return e.code, None

    def tools(self):
        status, body = self.post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        if status != 200:
            raise Failure(f"tools/list 返回 {status}")
        return [t["name"] for t in body["result"]["tools"]]

    def call(self, name, args=None):
        """(text, is_error) of a tool call."""
        status, body = self.post({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                  "params": {"name": name, "arguments": args or {}}})
        if status != 200:
            raise Failure(f"{name} 返回 HTTP {status}")
        r = body["result"]
        return "".join(c.get("text", "") for c in r.get("content", [])), r.get("isError") is True


class Fake:
    """The scripted ACP agent's directory (backend/testdata/fake_acp.py, FAKE_DIR)."""

    def __init__(self, path, script=None):
        self.dir = path
        os.makedirs(path, exist_ok=True)
        self.script(script or {})

    def script(self, steps):
        with open(os.path.join(self.dir, "script.json"), "w") as f:
            json.dump(steps, f, ensure_ascii=False)

    def touch(self, name, text=""):
        """Put file `name` in place whole: the stand-in agent reads it as soon as it is there."""
        part = os.path.join(self.dir, name + ".part")
        with open(part, "w") as f:
            f.write(text)
        os.replace(part, os.path.join(self.dir, name))

    def remove(self, name):
        p = os.path.join(self.dir, name)
        if os.path.exists(p):
            os.remove(p)

    def calls(self):
        try:
            with open(os.path.join(self.dir, "calls.log"), encoding="utf-8") as f:
                return f.read()
        except FileNotFoundError:
            return ""

    def wait_call(self, text, timeout=60):
        return wait(lambda: text in self.calls(), f"calls.log 出现「{text}」", timeout)

    def urls(self, run):
        """The board URLs of every session of `run`, newest last."""
        out = []
        for line in self.calls().splitlines():
            if line.startswith("mcp "):
                for s in json.loads(line[4:]):
                    if s.get("name") != "janus-mcp-router" and re.search(rf"/mcp/(run|solo)/{re.escape(run)}/", s.get("url", "")):
                        out.append(s["url"])
        return out

    def board(self, run, who, timeout=60):
        """The newest board endpoint of `who` (`lead` or a subtask id) in `run`."""
        url = wait(lambda: next((u for u in reversed(self.urls(run)) if u.endswith("/" + who)), None),
                   f"{who} 的看板地址", timeout)
        return Mcp(url)

    def finish_lead(self, text):
        self.touch("lead-go", text)


def handed_out(board, **args):
    """What an agent hands out with its own `dispatch` on `board`: the id of the record the work became."""
    said, refused = board.call("dispatch", args)
    if refused:
        raise Failure(f"没派出去：{said}")
    return re.search(r"(?:派出去了：|Handed out: )([^，,\s]+)", said)[1]


# What the person has not committed in a scenario team's repository.
LEFT_OPEN = "left-open"


def git_repo(path, files=None):
    os.makedirs(path, exist_ok=True)
    for name, text in (files or {"README.md": "e2e\n"}).items():
        p = os.path.join(path, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as f:
            f.write(text)
    g = ["git", "-C", path, "-c", "user.name=e2e", "-c", "user.email=e2e@example.invalid"]
    run(g[:3] + ["init", "-q", "-b", "main"])
    # Accepting a run commits its result as the repository's own identity.
    run(g[:3] + ["config", "user.name", "e2e"])
    run(g[:3] + ["config", "user.email", "e2e@example.invalid"])
    run(g + ["add", "-A"])
    run(g + ["commit", "-q", "-m", "init"])
    return os.path.realpath(path)


def stand_in_runtimes(home, python):
    """Codex, Claude Code, Pi and OpenCode runtimes that run the scripted agent instead of the real one.

    Janus starts a built-in runtime as `node <bin of the npm package>` from
    `<home>/cache/runtimes/<id>/current`; here that script hands stdio to fake_acp.py, so the release
    build's own launch path (runtime lookup, Node, isolation, lead rules) runs unchanged. OpenCode's is
    its own program, which here hands over the same way. Antigravity's is not among
    them (`stand_in_antigravity`)."""
    stand_ins = {id_: (package, STAND_IN_VERSION) for id_, package in RUNTIME_PACKAGES.items()}
    programs = {id_: (package, STAND_IN_VERSION) for id_, (package, _) in PROGRAM_RUNTIMES.items()}
    for id_, (package, version) in {**stand_ins, **FIXED_RUNTIMES, **programs}.items():
        d = os.path.join(home, "cache", "runtimes", id_)
        if id_ in PROGRAM_RUNTIMES:
            system.python_program(os.path.join(d, version, PROGRAM_RUNTIMES[id_][1]), FAKE_AGENT, python)
        else:
            pkg = os.path.join(d, version, "node_modules", package)
            os.makedirs(pkg, exist_ok=True)
            with open(os.path.join(pkg, "package.json"), "w") as f:
                json.dump({"name": package, "version": version, "bin": {package.split("/")[-1]: "shim.js"}}, f)
            with open(os.path.join(pkg, "shim.js"), "w") as f:
                f.write(stand_in_shim(python))
        installed(d, id_, version, package)


def installed(d, id_, version, package):
    """Mark `version` in runtime directory `d` as Janus does after a real install, and the one it starts: a
    version without the mark is not listed and cannot be switched to."""
    with open(os.path.join(d, version, ".janus-runtime.json"), "w") as f:
        json.dump({"id": id_, "version": version, "ref": version, "package": package, "installedAt": 1}, f)
    link = os.path.join(d, "current")
    if not system.is_link(link):
        system.link_folder(version, link)


def stand_in_antigravity(home, python):
    """Antigravity's runtime as the scripted agent, put in while the server runs: an installed runtime is
    looked up at its maker's as the server starts, and Antigravity's is Google's release server, which no
    test may reach."""
    d = os.path.join(home, "cache", "runtimes", "antigravity")
    system.python_program(os.path.join(d, STAND_IN_VERSION, system.program("agy")), FAKE_AGENT, python)
    installed(d, "antigravity", STAND_IN_VERSION, None)


def real_node():
    """The node binary itself: Janus checks its version, and a shell wrapper on PATH is not one."""
    node = os.environ.get("JANUS_NODE") or shutil.which("node")
    if not node:
        raise Failure("PATH 里没有 node（ACP 运行组件需要 Node 22.19 以上）")
    return subprocess.run([node, "-p", "process.execPath"], capture_output=True, text=True, check=True).stdout.strip()


def subtask(id_, member, **extra):
    """An orchestration entry with one acceptance criterion (like flow_tests' `subtask`)."""
    t = {"id": id_, "title": id_, "description": f"{id_} 的说明", "member": member, "accept": [f"{id_} 的结果写清楚"]}
    t.update(extra)
    return t


class Ctx:
    """A running server as the tests drive it: its API, a scratch directory, and teams on it. A
    client's tests extend it with their own way of looking (the Mac app's `scenarios.Ctx`)."""

    def __init__(self, **kw):
        self.__dict__.update(kw)

    def api(self, method, path, body=None, **kw):
        return http(self.addr, method, path, body, **kw)

    def owner(self, id_):
        """Whose record `id_` is, `run` or `solo`, as the service answers for it: a goal run is
        found under `/api/runs/`, a Solo (a chat, a Loop's session, a consolidation) only under
        `/api/solos/`."""
        owners = self.__dict__.setdefault("owners", {})
        if id_ not in owners:
            if self.api_error("GET", f"/api/runs/{id_}?events=0")[0] == 200:
                owners[id_] = "run"
            elif self.api_error("GET", f"/api/solos/{id_}?events=0")[0] == 200:
                owners[id_] = "solo"
            else:
                return "run"
        return owners[id_]

    def at(self, id_):
        """Where record `id_` is read and acted on: `/api/runs/{id}` or `/api/solos/{id}`."""
        return f"/api/{'solos' if self.owner(id_) == 'solo' else 'runs'}/{id_}"

    def api_error(self, method, path, body=None, **kw):
        """The HTTP status of a request that must fail."""
        try:
            self.api(method, path, body, **kw)
        except ApiError as e:
            return e.code, e.text
        return 200, ""

    def path(self, *parts):
        p = os.path.join(self.tmp, *parts)
        os.makedirs(p, exist_ok=True)
        return p

    def run(self, run_id):
        """Run `run_id`, made elsewhere (a Loop's, a consolidation's), seen through the API."""
        return RunH(self, run_id)

    def open_chat(self, employee, opened=True, what="会话打开后等用户先说"):
        """A new conversation with `employee`, as a click on it opens one; with `opened`, once its
        session is open and waits for the person to speak first."""
        chat = self.run(self.api("POST", "/api/start", {"who": {"employee": employee}})["id"])
        if opened:
            self.wait_open(chat.id, what)
        return chat

    def wait_open(self, run_id, what="会话打开后等用户先说"):
        """Until run `run_id`'s session is open and waits for the person to speak first."""
        wait(lambda: self.run(run_id).has("member.status", data__status="waiting_for_input"), what, 60)

    def team(self, name, lead="codex", members=("m1",), script=None, files=None, shared_context="", fake_files=(), member_kind="claude",
             read_commits=False, clean=False):
        """A project and the preset its work goes to: a lead on a stand-in `lead` runtime (codex or claude) and collaborators
        on the stand-in `member_kind` runtime (Claude Code unless told), all the scripted agent
        sharing one FAKE_DIR. Employee ids are `<name>-<member>`. Its consolidations read its
        repository's commits only with `read_commits` (on, saving it starts the first consolidation):
        off, a scenario's team does only what the scenario does. The person has a file open there,
        LEFT_OPEN, not committed, so its runs work in copies of their own; `clean` leaves it out,
        and the first run works in the folder itself."""
        # Scenarios share the run's folder, a private server's too: a second team of the same name
        # would share the first one's repository and stand-in agents.
        if os.path.exists(os.path.join(self.tmp, name, "repo")):
            raise Failure(f"团队名「{name}」已经有别的场景用了，换一个（场景的团队用场景自己的名字）")
        fake = Fake(self.path(name, "fake"), script)
        for f in fake_files:
            fake.touch(f)
        repo = git_repo(self.path(name, "repo"), files)
        if not clean:
            with open(os.path.join(repo, LEFT_OPEN), "w") as f:
                f.write("half written\n")
        env = f"FAKE_DIR={fake.dir}"
        def agent(suffix, kind):
            auth = ({"auth": "apikey", "envText": env + "\nexport ANTHROPIC_AUTH_TOKEN=e2e-token"} if kind == "claude"
                    else {"auth": "apikey", "api": "openai-completions", "baseUrl": "http://127.0.0.1:9/v1",
                          "apiKey": "e2e-token", "model": "stand-in", "envText": env} if kind == "pi"
                    else {"auth": "apikey", "envText": env + "\nDEEPSEEK_API_KEY=e2e-token"} if kind == "opencode"
                    else {"auth": "apikey", "apiKey": "sk-e2e-not-a-key", "envText": env})
            return self.api("POST", "/api/setup/agents", {"id": f"{name}-{suffix}", "kind": kind,
                                                               "name": f"{name} {suffix}", **auth})
        lead_agent = agent(lead, lead)
        member_agent = agent("fake", member_kind)
        lead_employee = self.api("POST", "/api/setup/employees", {
            "id": f"{name}-lead", "name": f"{name} 负责人", "duty": "负责人", "agent": lead_agent["id"], "lead": True})
        employees = {}
        for m in members:
            employees[m] = self.api("POST", "/api/setup/employees", {
                "id": f"{name}-{m}", "name": f"{name} {m}", "duty": f"{m} 的职责", "agent": member_agent["id"]})["id"]
        lead_seat = {"employee": lead_employee["id"]}
        preset = self.api("POST", "/api/setup/presets", {
            "id": name, "name": name, "lead": lead_seat, "seats": [lead_seat] + [{"employee": r} for r in employees.values()]})
        project = self.api("POST", "/api/setup/projects", {
            "id": name, "name": name, "path": repo, "who": {"agent": lead_agent["id"]}, "sharedContext": shared_context,
            "readCommits": read_commits})
        return Team(self, name, fake, repo, project, preset, employees, lead_agent, member_agent)


class Team:
    """A project and the team preset its work is given to, both called `name`."""

    def __init__(self, ctx, name, fake, repo, project, preset, employees, lead_agent, member_agent):
        self.ctx, self.name, self.fake, self.repo, self.project, self.preset = ctx, name, fake, repo, project, preset
        self.employees, self.lead_agent, self.member_agent = employees, lead_agent, member_agent

    def member(self, m):
        """The member id (and orchestration member) of collaborator `m`."""
        return self.employees[m]

    def project_hub(self):
        """The id of 项目主控, the one whose chats hand work out, put on the Agent the collaborators are on as its
        page saves it: one to a service, so for a scenario with a service of its own."""
        now = next(e for e in self.ctx.api("GET", "/api/setup")["employees"] if e["id"] == "project-hub")
        saved = {k: v for k, v in now.items() if k != "seedUpdates"} | {"agent": self.member_agent["id"]}
        return self.ctx.api("POST", "/api/setup/employees", saved)["id"]

    def agent(self):
        """The id of the Agent the collaborators are on, once it passed its check: a chat dispatches work to an
        Agent or a team, and only to an Agent that can work."""
        id_ = self.member_agent["id"]
        phase = lambda: next(a["phase"] for a in self.ctx.api("GET", "/api/setup")["agents"] if a["id"] == id_)  # noqa: E731
        if phase() != "ok":
            self.ctx.api("POST", f"/api/agents/{id_}/check")
            wait(lambda: phase() == "ok", f"{id_} 检查通过", 90)
        return id_

    def run(self, goal, **extra):
        r = self.ctx.api("POST", "/api/start", dict({"text": goal, "project": self.project["id"], "who": {"preset": self.preset["id"]}}, **extra))
        return RunH(self.ctx, r["id"], self.fake)

    def draft(self, **extra):
        """What the page says before the team starts on something here (`/api/start/draft`)."""
        return self.ctx.api("POST", "/api/start/draft?lang=zh", dict({"project": self.project["id"], "who": {"preset": self.preset["id"]}}, **extra))


class RunH:
    """One run, seen through the API (as the app sees it) and, for a team's goal, the lead's board
    endpoint through its scripted agent's directory (`fake`)."""

    def __init__(self, ctx, id_, fake=None):
        self.ctx, self.id, self.fake = ctx, id_, fake

    def detail(self):
        return self.ctx.api("GET", self.ctx.at(self.id))

    def workdir(self):
        """Where the run works: its own worktree on a git repository, otherwise the directory."""
        return self.detail()["run"]["workdir"]

    def events(self):
        return self.detail()["events"]

    def status(self):
        return self.detail()["run"]["status"]

    def has(self, kind, **match):
        return [e for e in self.events() if e["type"] == kind and all(_match(e, k, v) for k, v in match.items())]

    def wait_event(self, kind, timeout=60, **match):
        """The first `kind` event whose fields (`subtask`, `to`, `actor`, or `data__<key>`) match."""
        return wait(lambda: self.has(kind, **match), f"{self.id} 的 {kind} {match or ''}", timeout)[0]

    def wait_status(self, status, timeout=60):
        return wait(lambda: self.status() == status, f"{self.id} 进入 {status}（现在是 {self.status()}）", timeout)

    def act(self, type_, **fields):
        return self.ctx.api("POST", f"{self.ctx.at(self.id)}/actions", dict({"type": type_}, **fields))

    def act_error(self, type_, **fields):
        return self.ctx.api_error("POST", f"{self.ctx.at(self.id)}/actions", dict({"type": type_}, **fields))

    def lead(self, timeout=60):
        """The lead's board endpoint (a new one after every restart of its session)."""
        self.fake.wait_call("goal ", timeout)
        return self.fake.board(self.id, "lead", timeout)

    def orchestrate(self, *subtasks):
        text, err = self.lead().call("orchestrate", {"subtasks": list(subtasks)})
        if err:
            raise Failure(f"编排被拒绝：{text}")
        return text

    def read_board(self, until, on=None, timeout=90):
        """The lead reads the board with `wait` until `until(text so far)`; `on(text)` may act
        on what arrived (answer, retry …). Returns everything read."""
        board, end = "", time.time() + timeout
        lead = self.lead()
        while time.time() < end:
            text, err = lead.call("wait", {"timeout_sec": 2})
            if err:
                raise Failure(f"wait 出错：{text}")
            board += text + "\n"
            if on:
                on(board)
            if until(board):
                return board
        seen = sorted({line for line in board.splitlines() if line.startswith("- [")})
        raise Failure(f"看板上等不到期望的内容，读到的消息：{' | '.join(seen)[-1500:]}")

    def answer(self, subtask, text):
        """The lead answers what `subtask` asked, by the number its state gives it: what comes back."""
        lead = self.lead()
        state, err = lead.call("status", {})
        n = next((re.search(r"#\d+", line) for line in state.splitlines() if re.match(rf"- {subtask}\b", line)), None)
        if err or not n:
            raise Failure(f"{subtask} 没有在等回答：{state}")
        text, err = lead.call("send", {"to": n[0], "text": text})
        if err:
            raise Failure(f"没有答成 {subtask} 的提问：{text}")
        return text

    def say(self, text):
        """What the person says to the lead in the conversation, once it has answered: the message's id."""
        self.act("message", member="lead", text=text)
        said = lambda: next((e for e in self.has("user.message", actor="user") if e["data"].get("text") == text), None)  # noqa: E731
        at = wait(said, f"{self.id} 收到「{text}」")
        wait(lambda: any(e["seq"] > at["seq"] and e["data"].get("status") == "waiting_for_input"
                         for e in self.has("member.status", actor="lead")), f"负责人答完「{text}」")
        return at["data"]["id"]

    def finish(self, text="目标已完成", timeout=60):
        self.fake.finish_lead(text)
        return self.wait_event("run.delivered", timeout)


def _match(e, k, v):
    if k.startswith("data__"):
        return (e.get("data") or {}).get(k[6:]) == v
    return e.get(k) == v


def read_file(path):
    with open(path) as f:
        return f.read()


def jsonl(text):
    return [json.loads(line) for line in text.splitlines() if line.strip()]
