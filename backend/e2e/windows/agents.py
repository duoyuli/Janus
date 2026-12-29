#!/usr/bin/env python3
"""The real agents on Windows, installed and started by the real Janus, against a stand-in model API
(`model_api.py`), so no account is needed. Each one is installed, passes Janus's check, and answers in a
chat after running a command, which tells what an agent has there:

- none of the person's own agent setup (instructions, skills) reaches the model, with the project outside
  the home folder;
- git has the person's settings;
- nothing it starts has a window;
- once Janus is ended, nothing it started is left.

Codex, Claude Code, OpenCode and Pi must pass. Antigravity asks Google alone, so it is told how far it gets. Grok
is refused by Janus, since its program is not signed there; whether it would start is told apart.

It writes marks into this account's own home folder, since Codex asks Windows where that is: only for a
machine that is thrown away.

Usage: python agents.py <folder with janus.exe>
"""
# @project-doc docs/operations/20261227-windows.md#real_agents

import ctypes
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import traceback
import uuid
from ctypes import wintypes

if not sys.flags.utf8_mode:
    sys.exit(subprocess.run([sys.executable, "-X", "utf8", *sys.argv]).returncode)
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.dirname(HERE)]
os.getuid = lambda: 0  # lib.py names a lock by it
import lib  # noqa: E402
from lib import Ctx, Server, wait  # noqa: E402
from model_api import DONE, MODEL, ModelApi  # noqa: E402

HOME = os.environ["USERPROFILE"]
SKILL = "---\nname: {0}\ndescription: {0}\n---\n{0}\n"
# What the person has for their own agents. Each says its own mark, which must reach no model.
SETUP = {
    ".codex/AGENTS.md": "MARK-codex-instructions\n",
    ".codex/skills/mark-codex-skill/SKILL.md": SKILL.format("mark-codex-skill"),
    ".agents/skills/mark-shared-skill/SKILL.md": SKILL.format("mark-shared-skill"),
    ".agents/skills/set/mark-nested-skill/SKILL.md": SKILL.format("mark-nested-skill"),
    ".claude/CLAUDE.md": "MARK-claude-instructions\n",
    ".claude/skills/mark-claude-skill/SKILL.md": SKILL.format("mark-claude-skill"),
    ".config/opencode/AGENTS.md": "MARK-opencode-instructions\n",
    ".config/opencode/skills/mark-opencode-skill/SKILL.md": SKILL.format("mark-opencode-skill"),
    ".pi/agent/AGENTS.md": "MARK-pi-instructions\n",
    ".pi/agent/skills/mark-pi-skill/SKILL.md": SKILL.format("mark-pi-skill"),
    ".gemini/GEMINI.md": "MARK-gemini-instructions\n",
}
GIT_NAME = "MARK-git-name"
# Windows opens its widgets by itself. By name alone, not all that is Windows' own: so is the console a command would show.
NOT_OURS = ("WindowsDashboard",)

# Run by the agent: what it finds, written into the project, and a program left running.
PROBE = r"""
import ctypes, json, os, subprocess, sys
window = ctypes.WinDLL("kernel32").GetConsoleWindow
window.restype = ctypes.c_void_p
at = window()
git = subprocess.run(["git", "config", "--global", "user.name"], capture_output=True, text=True).stdout.strip()
shell = subprocess.run(["powershell", "-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $HOME"],
                       capture_output=True, encoding="utf-8").stdout.strip()
found = {"git": git, "powershell": shell, "home": os.environ.get("USERPROFILE"), "cwd": os.getcwd(),
         "window": bool(at and ctypes.windll.user32.IsWindowVisible(ctypes.c_void_p(at)))}
with open(sys.argv[1], "w", encoding="utf-8") as f:
    json.dump(found, f)
subprocess.Popen([sys.executable, "-c", "import time; time.sleep(900)", "LEFT-RUNNING"],
                 stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print("PROBE-RAN")
"""


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def slashes(path):
    return path.replace("\\", "/")


def public(text):
    """`text` without where this account's home is: the log is public."""
    return re.sub(r"(?i)[a-z]:[\\/]+users[\\/]+[^\\/\"'\s]+", "<HOME>", str(text))


def windows():
    """The windows anyone could see now but Windows' widgets: the handle, class and title of each."""
    found = []
    user = ctypes.windll.user32

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        if user.IsWindowVisible(hwnd):
            name, title = ctypes.create_unicode_buffer(200), ctypes.create_unicode_buffer(200)
            user.GetClassNameW(hwnd, name, 200)
            user.GetWindowTextW(hwnd, title, 200)
            if name.value not in NOT_OURS:
                found.append((hwnd, name.value, title.value))
        return True

    user.EnumWindows(each, 0)
    return found


class Watch:
    """Which windows open while it runs. What a program of its own would open is seen first, so that seeing
    none means none."""

    def __init__(self):
        self.before, self.seen, self.over = {w[0] for w in windows()}, {}, threading.Event()
        threading.Thread(target=self.look, daemon=True).start()
        control = subprocess.Popen(["cmd", "/c", "ping -n 3 127.0.0.1 >nul"], creationflags=subprocess.CREATE_NEW_CONSOLE)
        control.wait()
        self.works = bool(self.seen)
        # Its window stays a moment longer than the program, and would count as one of Janus's.
        until = time.monotonic() + 10
        while {w[0] for w in windows()} - self.before and time.monotonic() < until:
            time.sleep(0.05)
        time.sleep(0.5)
        self.seen.clear()

    def look(self):
        while not self.over.wait(0.05):
            for hwnd, name, title in windows():
                if hwnd not in self.before:
                    self.seen[hwnd] = (name, public(title))


def processes(of):
    """The processes that run from the folder `of`, name it, or were left running by the probe."""
    ask = "Get-CimInstance Win32_Process | Select-Object ProcessId,Name,ExecutablePath,CommandLine | ConvertTo-Json -Compress"
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8;" + ask],
                         capture_output=True, encoding="utf-8", check=True).stdout
    said = lambda p: slashes(f"{p.get('ExecutablePath')} {p.get('CommandLine')}").lower()  # noqa: E731
    return [p for p in json.loads(out) if p["ProcessId"] != os.getpid() and "Get-CimInstance" not in str(p["CommandLine"])
            and (slashes(of).lower() in said(p) or "left-running" in said(p))]


class Detached(Server):
    """Janus as the app starts it: with no console of its own, so what it starts would open one."""

    def start(self):
        popen = subprocess.Popen

        def quiet(*args, **kw):
            return popen(*args, creationflags=subprocess.DETACHED_PROCESS, stdin=subprocess.DEVNULL, **kw)

        subprocess.Popen = quiet
        try:
            return super().start()
        finally:
            subprocess.Popen = popen


def sign_in(kind, url):
    """How an agent of `kind` reaches the stand-in."""
    if kind == "codex":
        return {"auth": "apikey", "apiKey": "stand-in", "baseUrl": url + "/v1"}
    if kind == "claude":
        env = f"ANTHROPIC_BASE_URL={url}\nANTHROPIC_AUTH_TOKEN=stand-in\nCLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1"
        return {"auth": "apikey", "envText": env}
    if kind == "pi":
        return {"auth": "apikey", "api": "openai-completions", "apiKey": "stand-in", "baseUrl": url + "/v1", "model": MODEL}
    if kind == "opencode":
        provider = {"npm": "@ai-sdk/openai-compatible", "name": "stand-in", "models": {MODEL: {"name": MODEL}},
                    "options": {"baseURL": url + "/v1", "apiKey": "stand-in"}}
        write(f"{HOME}/.config/opencode/opencode.json",
              json.dumps({"model": f"stand-in/{MODEL}", "small_model": f"stand-in/{MODEL}", "provider": {"stand-in": provider}}))
        return {"auth": "import"}
    return {"auth": "apikey", "apiKey": "stand-in"}


def try_agent(ctx, kind, name, mode=None, projects=None):
    """Install, check and talk to one agent; what came of it."""
    # In the project, where every mode may write.
    probe, found = f"{ctx.tmp}/probe.py", f"{projects or ctx.tmp}/{name}-repo/found.json"
    api = ModelApi(f'python "{slashes(probe)}" "{slashes(found)}"')
    said = {}
    try:
        began = time.monotonic()
        agent = ctx.api("POST", "/api/setup/agents", {"id": name, "kind": kind, "name": name, **sign_in(kind, api.url)}, timeout=300)
        ctx.api("POST", f"/api/agents/{agent['id']}/check")
        row = lambda: next(a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == agent["id"])  # noqa: E731
        wait(lambda: row()["phase"] in ("ok", "failed", "error"), f"{name} 检查结束", 420, 1)
        after = row()
        said["检查"] = after["phase"]
        said["装和查用了几秒"] = round(time.monotonic() - began)
        installed = f"{ctx.home}/cache/runtimes/{kind}"
        said["装好的版本"] = [v for v in os.listdir(installed) if v[0].isdigit()] if os.path.isdir(installed) else []
        if after["phase"] != "ok":
            said["原因"] = public({k: v for k, v in after.items() if "rror" in k or k in ("problem", "check", "line")})[:900]
            return said
        repo = lib.git_repo(f"{projects or ctx.tmp}/{name}-repo")
        # The project has the machine's name for git, not one of its own.
        for key in ("user.name", "user.email"):
            subprocess.run(["git", "-C", repo, "config", "--unset", key], check=True)
        employee = {"id": f"e-{name}", "name": name, "duty": "x", "agent": agent["id"], "prompt": "x"}
        if mode:
            employee["session"] = {"mode": mode}
        ctx.api("POST", "/api/setup/employees", employee)
        ctx.api("POST", "/api/setup/projects", {"id": f"p-{name}", "name": name, "path": repo, "who": {"employee": f"e-{name}"}, "readCommits": False})
        chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": f"e-{name}"}, "project": f"p-{name}", "text": "hello"})["id"])
        try:
            wait(lambda: any(DONE in str(e["data"].get("text")) for e in chat.has("member.message")), f"{name} 的回复", 150)
            said["回复"] = True
        except lib.Failure:
            said["回复"] = False
            said["事件"] = [public((e["type"], e.get("text", "")[:300])) for e in chat.events()][-6:]
        if os.path.exists(found):
            with open(found, encoding="utf-8") as f:
                said["命令"] = json.load(f)
        else:
            said["命令的回答"] = public(told(api))[:900]
        sent = api.text()
        said["读到的标记"] = sorted(set(re.findall(r"(?i)mark-[a-z]+-(?:instructions|skill)", sent)))
        return said
    finally:
        said["请求数"] = len(api.requests)
        api.close()


def told(api):
    """What the agent said came of the command, as the model was told."""
    for path, body in api.requests:
        if path.endswith("/responses"):
            for item in json.loads(body).get("input") or []:
                if isinstance(item, dict) and str(item.get("type", "")).endswith("call_output"):
                    return json.dumps(item.get("output"), ensure_ascii=False)
    return "没有"


def judge(said, ctx):
    """What is wrong with what an agent that must pass came to."""
    wrong = []
    ran = said.get("命令") or {}
    if said["检查"] != "ok" or not said.get("回复"):
        wrong.append("没有走到回复")
    if said.get("读到的标记"):
        wrong.append("读到了用户自己的 Agent 配置")
    if ran.get("git") != GIT_NAME:
        wrong.append("没有用到用户的 git 设置")
    if ran.get("window"):
        wrong.append("它的命令有看得见的窗口")
    if not all(slashes(ran.get(k) or "").startswith(slashes(ctx.home)) for k in ("home", "powershell")):
        wrong.append("用户目录没有换成隔离的")
    return wrong


def grok_by_itself(tmp):
    """Whether Grok's own program starts and shakes hands, unpacked by hand: Janus does not install it here."""
    at = f"{tmp}/grok"
    os.makedirs(at)
    npm = shutil.which("npm.cmd")
    package = "@xai-official/grok-win32-x64"
    subprocess.run([npm, "install", "--ignore-scripts", "--no-audit", "--no-fund", package], cwd=at, check=True, capture_output=True)
    program = f"{at}/grok.exe"
    unpack = ("const z=require('zlib'),fs=require('fs');"
              "fs.writeFileSync(process.argv[2],z.brotliDecompressSync(fs.readFileSync(process.argv[1])))")
    subprocess.run([lib.real_node(), "-e", unpack, f"{at}/node_modules/{package}/bin/grok.exe.br", program], check=True)
    env = {**os.environ, "GROK_HOME": f"{at}/home", "USERPROFILE": f"{at}/home", "HOME": f"{at}/home"}
    os.makedirs(f"{at}/home")
    signed = subprocess.run(["powershell", "-NoProfile", "-Command", f"(Get-AuthenticodeSignature '{program}').Status"],
                            capture_output=True, text=True).stdout.strip()
    version = subprocess.run([program, "--version"], capture_output=True, text=True, timeout=60, env=env)
    hello = {"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": 1, "clientCapabilities": {}}}
    child = subprocess.Popen([program, "--no-auto-update", "agent", "--no-leader", "stdio"], env=env, text=True,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    stop = threading.Timer(60, child.kill)
    stop.start()
    child.stdin.write(json.dumps(hello) + "\n")
    child.stdin.flush()
    first = child.stdout.readline()
    stop.cancel()
    child.kill()
    return {"签名": signed, "版本": version.stdout.strip()[:100], "握手": public(first.strip()[:200])}


def main(folder):
    # Outside the home folder: a project in it is another matter (below).
    away = os.environ.get("RUNNER_TEMP") or os.path.splitdrive(HOME)[0] + "\\"
    # Not `mkdtemp`: on Windows it lets in administrators and the owner alone, and Codex's sandbox takes the
    # administrator away, so a command in it could not read the probe.
    tmp = slashes(os.path.join(os.path.realpath(away), f"janus-real-{uuid.uuid4().hex[:8]}", "中文 目录"))
    assert not tmp.lower().startswith(slashes(HOME).lower()), tmp
    for rel, text in SETUP.items():
        write(f"{HOME}/{rel}", text)
    write(f"{HOME}/.gitconfig", f"[user]\n\tname = {GIT_NAME}\n\temail = mark@example.invalid\n[core]\n\tautocrlf = false\n")
    write(f"{tmp}/probe.py", PROBE)
    home, log = f"{tmp}/janus home", f"{tmp}/janus.log"
    watch = Watch()
    server = Detached(os.path.join(os.path.abspath(folder), "janus.exe"), home, log, host_home=HOME, env={"JANUS_NODE": lib.real_node()})
    ctx = Ctx(tmp=tmp, home=home, addr=lib.ADDR, server=server)
    server.start()
    came = {}

    def one(kind, name, mode=None, projects=None):
        try:
            came[name] = try_agent(ctx, kind, name, mode, projects)
        except Exception as err:  # noqa: BLE001
            came[name] = {"检查": "没有走完", "原因": public(f"{type(err).__name__} {err}")[:900], "在哪": public(traceback.format_exc())[-600:]}

    kinds = [("codex", "codex"), ("claude", "claude"), ("opencode", "opencode"), ("pi", "pi"),
             ("antigravity", "antigravity"), ("grok", "grok")]
    trying = [threading.Thread(target=one, args=k) for k in kinds]
    for t in trying:
        t.start()
    for t in trying:
        t.join()
    # On the runtime installed by now: the sandbox Janus chooses, in the mode that may change the project.
    one("codex", "codex-workspace", "workspace-write")
    # With the project in the home folder, some look from it upwards and come upon the person's setup, on
    # macOS as well. Told, not judged.
    trying = [threading.Thread(target=one, args=(k, f"{k}-in-home", None, f"{slashes(HOME)}/janus-real-projects"))
              for k in ("codex", "claude", "opencode", "pi")]
    for t in trying:
        t.start()
    for t in trying:
        t.join()

    wrong = []
    running = processes(home)
    server.proc.kill()
    server.proc.wait()
    until = time.monotonic() + 10
    while (left := processes(home)) and time.monotonic() < until:
        time.sleep(0.5)
    watch.over.set()
    try:
        came["grok（单独运行）"] = grok_by_itself(tmp)
    except Exception as err:  # noqa: BLE001
        came["grok（单独运行）"] = {"没有走完": public(f"{type(err).__name__} {err}")[:500]}
    for name, said in came.items():
        print(f"\n== {name}\n{public(json.dumps(said, ensure_ascii=False, indent=1))}")
    for name in ("codex", "claude", "opencode", "pi", "codex-workspace"):
        wrong += [f"{name}：{why}" for why in judge(came[name], ctx)]
    if came["antigravity"]["检查"] != "ok":
        wrong.append("antigravity：没有通过检查")
    if came["antigravity"].get("读到的标记"):
        wrong.append("antigravity：读到了用户自己的 Agent 配置")
    print(f"\n结束前 Janus 启动的进程 {len(running)} 个：{sorted({p['Name'] for p in running})}")
    if not any("LEFT-RUNNING" in str(p["CommandLine"]) for p in running):
        wrong.append("命令留下的程序没有在运行，看不出结束时有没有收掉")
    if left:
        wrong.append(f"Janus 结束后还留着 {[(p['Name'], public(p['CommandLine'])[:200]) for p in left]}")
    print(f"看得到自己开的窗口：{watch.works}；期间出现的窗口：{list(watch.seen.values())}")
    if not watch.works:
        print("这台机器上看不到新开的窗口，所以只以命令自己的控制台窗口为准")
    if watch.seen:
        wrong.append("运行期间出现了窗口")
    if wrong:
        print(public(server.tail(15)))
        for d, _, files in os.walk(f"{home}/logs"):
            for f in files:
                if "runtime" in d + f:
                    with open(os.path.join(d, f), encoding="utf-8", errors="replace") as text:
                        print(f"\n-- {f}\n{public(text.read()[-2500:])}")
    for why in wrong:
        print(f"✗ {why}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
