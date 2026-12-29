#!/usr/bin/env python3
"""在 Windows 虚拟机里编译一个提交，跑发版要跑的、要启动整个产品的测试，把报告和截图取回来。跑哪些场景、要不要试安装，由 release_scope.py 定，
开始时写明。Clippy、后端测试和应用的单元测试由 GitHub 的 CI 跑，这里点名才跑。

    just e2e-windows setup            # 第一次，或工具换了版本：在副本 `janus` 里装好工具，预先编译依赖
    just e2e-windows run [提交]       # 默认是当前提交；没提交的改动不带进去
    just e2e-windows run --all        # 场景全跑，也试安装、更新和卸载
    just e2e-windows run --only window --only scenarios:service-restart   # 只跑几组，冒号后面只跑其中一项
    just e2e-windows run --only backend     # CI 跑过的，在中文的 Windows 上再跑一遍

每次从装好工具的样子开始，结束时停掉并还原。编译出的是 x64 程序，和发布的一样；虚拟机是 Arm 的，它们靠转译运行。
"""
# @project-doc docs/operations/20261228-windows_vm.md#tests

import argparse
import concurrent.futures
import contextlib
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent), str(HERE.parents[2] / "frontend" / "windows" / "scripts")]

import fetch  # noqa: E402
import lib  # noqa: E402
import package  # noqa: E402
import release_scope  # noqa: E402
import winvm  # noqa: E402

ROOT = HERE.parents[2]
COPY = "janus"
# 编译和几组测试同时跑，比手动看界面时要得多；本机忙的时候可以用 --memory 少给一点。
MEMORY_GB, CPUS = 16, 12
RUN = "C:/janus-run"
# 打安装包用的另一份检出：同一份里编译应用的那几步会和它抢中间文件。
PACKING = f"{RUN}/packing"
REPO, TARGET, OUT = f"{RUN}/repo", f"{RUN}/repo/backend/target", f"{RUN}/out"
X64 = "x86_64-pc-windows-msvc"
DEBUG = f"{TARGET}/{X64}/debug"
PYTHON = "C:/dev/python/python.exe"
# 试安装的版本，和更新到的下一版：比哪一天都晚。
PACKED, NEXT = "2000.01.02", "2999.01.01"

# 名字 → (地址, SHA-256)。.NET、Python、Node.js 和 rustup 的摘要和各自官方公布的核对过；Visual Studio 的在它自己的地址里，签名另在虚拟机里查。
TOOLS = {
    "vs_BuildTools.exe": (
        "https://download.visualstudio.microsoft.com/download/pr/818333a1-5ddd-4c7f-90ab-8c5c9d9fe944/83fd908a87523ed6430a7ab69473ff075ee55f04b69d7c6ee0cee1b9a30aa2f0/vs_BuildTools.exe",
        "83fd908a87523ed6430a7ab69473ff075ee55f04b69d7c6ee0cee1b9a30aa2f0",
    ),
    "dotnet.zip": (
        "https://builds.dotnet.microsoft.com/dotnet/Sdk/10.0.405/dotnet-sdk-10.0.405-win-arm64.zip",
        "bd6299210afa1a9147ae8c06b4f26e0abde0b86f9dda5810aecab24a7f6ac990",
    ),
    "python.exe": (
        "https://www.python.org/ftp/python/3.14.6/python-3.14.6-arm64.exe",
        "517412448c44f0583c994723640e208ca82723e340b0cb6a667696ba2eea63fc",
    ),
    # Janus 自带的也是 x64 的。
    "node.zip": (
        "https://nodejs.org/dist/v24.22.0/node-v24.22.0-win-x64.zip",
        "f9683a19877e12a9b167305c8db71040d812876359de21f0d2e97c3f321f80c3",
    ),
    # 产品场景在用户可能有的每种命令行里各跑一遍，PowerShell 7 是其中一种，Windows 不自带。
    "pwsh.zip": (
        "https://github.com/PowerShell/PowerShell/releases/download/v7.7.1/PowerShell-7.7.1-win-arm64.zip",
        "b0717912547d5ec7c1cf02ab61543fe1034ac6d1e91a4bba96d317cab5b9fe42",
    ),
    "rustup-init.exe": (
        "https://static.rust-lang.org/rustup/archive/1.29.4/aarch64-pc-windows-msvc/rustup-init.exe",
        "0d1c9c7694cc96d5d578fbc014b0dad3ee9672759a8647e2db36198ba9fa8297",
    ),
}
# RunAsInvoker：名字里带 setup 的测试程序（janus_setup）会被 Windows 当成安装程序，普通用户启动时要求提升权限。
ENV = {"__COMPAT_LAYER": "RunAsInvoker", "CI": "true", "PYTHONUTF8": "1", "CARGO_INCREMENTAL": "0", "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_TERM_COLOR": "never", "CARGO_BUILD_TARGET": X64}

TOOLCHAIN = [(["rustup", "toolchain", "install", "--no-self-update"], "backend"), (["rustup", "target", "add", X64], "backend")]


@dataclass
class Step:
    """一步：`commands` 依次执行，每条是 (命令, 在仓库的哪个目录)；`after` 里的都通过才跑；`window` 的会打开窗口、按键，或者看有没有窗口打开，一次只跑一步。"""
    name: str
    title: str
    commands: list
    after: tuple = ()
    group: str = ""
    limit: int = 30 * 60
    env: dict = field(default_factory=dict)
    admin: bool = False
    window: bool = False


def steps(only=()):
    """要跑的各步，`only` 是空的时候是 `IN_CI` 以外的各组，场景全跑。`only` 是组名，可以带一项：`backend:1/40`、`scenarios:名字`、`window:名字`。"""
    chosen = {}
    for asked in only:
        group, _, one = asked.partition(":")
        if group not in GROUPS or (one and group not in ("backend", "scenarios", "window")):
            raise SystemExit(f"没有这一组：{asked}；可以选 {'、'.join(GROUPS)}，其中 backend、scenarios、window 后面可以带一项")
        chosen.setdefault(group, []).extend([one] if one else [])

    def ones(group):
        return chosen.get(group, [])
    parts = ones("backend")
    if len(parts) > 1:
        raise SystemExit("backend 一次只能选一份")
    all_steps = [
        Step("service", "编译服务和后端测试", [*TOOLCHAIN, (["cargo", "build", "--locked", "--bins"], "backend"),
             ([PYTHON, "e2e/windows/tests.py", "--build"], "backend"), ([PYTHON, "backend/e2e/windows/tests.py", "--only-prepare-python"], "")]),
        Step("app", "编译应用", [(["dotnet", "build", "Janus.slnx", "-c", "Release"], "frontend/windows"),
             (["dotnet", "publish", "src/Janus", "-c", "Release", "-o", "bin/app"], "frontend/windows")]),
        Step("app-tests", "应用的单元测试", [(["dotnet", "test", "--solution", "Janus.slnx", "-c", "Release", "--no-build"], "frontend/windows")], ("app",), "app"),
        Step("start", "启动服务，核对别的账户读不到数据", [([PYTHON, "backend/e2e/windows/start.py", DEBUG], ""),
             ([PYTHON, "backend/e2e/windows/other_account.py", DEBUG], "")], ("service",), "scenarios", 300, admin=True),
        Step("backend", "后端测试", [([PYTHON, "backend/e2e/windows/tests.py", "--built", *(["--part", parts[0]] if parts else [])], "")], ("service",), "backend"),
        Step("scenarios", "不开界面的场景", [([PYTHON, "backend/e2e/windows/run_scenarios.py", DEBUG, "--report", f"{OUT}/scenarios",
             *[x for name in ones("scenarios") for x in ("--only", name)]], "")], ("service",), "scenarios"),
        Step("upgrade", "旧版本数据的升级", [([PYTHON, "backend/e2e/upgrade.py", "--packed", "backend/testdata/upgrade/v152.json"], "")], ("service",), "scenarios",
             env={"JANUS_SERVER_BUILT": f"{DEBUG}/janus.exe"}),
        Step("window", "界面场景", [([PYTHON, "frontend/windows/e2e/product.py", "--out", f"{OUT}/window", "--beside", "3", *(["--only", *ones("window")] if ones("window") else [])], "")],
             ("service", "app"), "window", 60 * 60, {"JANUS_APP_BUILT": f"{REPO}/frontend/windows/bin/app/Janus.exe", "JANUS_SERVER_BUILT": f"{DEBUG}/janus.exe"}, window=True),
        # 每次都是装好就卸，但用户的数据会留下，下一个安装包要在没有它的电脑上试。
        Step("pack", "打安装包", packing(), limit=60 * 60),
        Step("install", "安装、打开、更新、卸载", [*trying("trial"), (["cmd", "/c", "rmdir /s /q %USERPROFILE%\\.janus"], ""), *trying("official", "--official")],
             ("pack",), "install", env={"__COMPAT_LAYER": ""}, window=True),
        Step("agents", "真实 Agent 接本机的替身模型", [([PYTHON, "backend/e2e/windows/agents.py", DEBUG], "")], ("service",), "agents", window=True),
        Step("lint", "Clippy", [*TOOLCHAIN, (["cargo", "clippy", "--all-targets", "--locked", "--", "-D", "warnings"], "backend")], (), "lint",
             env={"CARGO_TARGET_DIR": f"{RUN}/clippy"}),
    ]
    wanted = [s for s in all_steps if s.group and (s.group in chosen if chosen else s.group not in IN_CI)]
    needed = {name for s in wanted for name in s.after}
    chosen_steps = [s for s in all_steps if s in wanted or s.name in needed]
    # 同时下载同一个工具链会撞上，Clippy 和打包都排在编译后面；它们编译的东西和测试的不共用。
    for s in chosen_steps:
        if s.name in ("lint", "pack") and "service" in needed:
            s.after = ("service",)
    return chosen_steps


GROUPS = ("lint", "app", "backend", "scenarios", "window", "install", "agents")
# 推送后 CI 已经查过，发布前不再跑：打标记时核对它通过了（mark_tested.py）。
IN_CI = ("lint", "app", "backend")


def packing():
    """打三个安装包：给人用的那种公钥的，和用测试钥匙的两个版本，后一个用来试更新。前两个版本号相同，服务只编译一次。"""
    keys = f"{RUN}/keys"
    command = [PYTHON, "frontend/windows/scripts/package.py", "--version"]
    trial = f"{PACKING}/dist/trial"
    return [*((argv, f"../packing/{cwd}") for argv, cwd in TOOLCHAIN), *(([*argv], "../packing") for argv in (
        [PYTHON, "frontend/windows/scripts/update_signing.py", "trial", keys],
        [*command, PACKED, "--trial", keys, "--out", trial], [*command, PACKED, "--out", f"{PACKING}/dist/official"],
        [*command, NEXT, "--trial", keys, "--previous", trial, "--out", f"{PACKING}/dist/next"]))]


def trying(which, *more):
    return [([PYTHON, "frontend/windows/e2e/install.py", "--package", f"{PACKING}/dist/{which}", "--version", PACKED, "--next", f"{PACKING}/dist/next",
              "--next-version", NEXT, "--out", f"{OUT}/install-{which}", *more], "")]


# ---- 虚拟机 ----

def vm(*arguments):
    done = subprocess.run([sys.executable, "-I", str(HERE / "winvm.py"), "--copy", COPY, *arguments])
    if done.returncode:
        raise SystemExit(done.returncode)


@contextlib.contextmanager
def machine(memory, *stop, holder="Janus 的 Windows 测试"):
    """开着的虚拟机，怎样结束都停掉。"""
    vm("start", "--wait", "--for", holder, "--memory", str(memory), "--cpus", str(CPUS))
    try:
        yield
    except BaseException:
        vm("stop", "--force", "--reset")
        raise
    vm("stop", *stop)


def put_checkout(commit):
    """把这个提交的文件放进虚拟机，成为一个只有一次提交的仓库；上次编译的依赖留着用。"""
    with tempfile.TemporaryDirectory(prefix="janus-windows-") as tmp:
        archive = Path(tmp, "repo.tar")
        subprocess.run(["git", "-C", str(ROOT), "archive", "-o", str(archive), commit], check=True)
        winvm.scp(winvm.USER, archive, f"{RUN}/repo.tar")
        winvm.scp(winvm.USER, HERE / "guest.py", f"{RUN}/guest.py")
    # -m：文件的时间是现在。用提交的时间，cargo 会把比上次编译旧的改动当成没变。
    winvm.powershell(winvm.USER, f"""Set-Location {RUN}
        if (Test-Path repo) {{ Remove-Item -Recurse -Force repo }}; New-Item -ItemType Directory repo, steps, out -Force | Out-Null
        tar -xmf repo.tar -C repo; if ($LASTEXITCODE) {{ throw 'tar' }}; Remove-Item repo.tar
        if (Test-Path target) {{ Move-Item target repo/backend/target }}
        Set-Location repo; git init -q; git add -A; git -c user.name=test -c user.email=test@example.invalid commit -qm checkout
        if ($LASTEXITCODE) {{ throw 'git' }}""")


def put_packing():
    """打包用的检出，和打包要下载的东西：新的 Windows 里，Python 认不得有的网站的证书，所以在这里下好。"""
    cache = ROOT / "dist" / "cache"
    package.fetch_node(cache)
    package.fetch_vpk(cache)
    winvm.powershell(winvm.USER, f"git clone -q {REPO} {PACKING}; if ($LASTEXITCODE) {{ throw 'git' }}; New-Item -ItemType Directory {PACKING}/dist | Out-Null")
    winvm.scp(winvm.USER, cache, f"{PACKING}/dist/cache")


NPM_CACHE, NPM_CACHE_LIMIT = winvm.DOWNLOADS / "janus-npm-cache.tar", 3 * 1024**3


def put_npm_cache():
    """上几次装真实 Agent 时 npm 下载的包，放回它自己的缓存：装的时候照样问 npm 最新版，包按 npm 给的校验值取用，没有或对不上就下载。"""
    if NPM_CACHE.exists():
        try:
            winvm.scp(winvm.USER, NPM_CACHE, f"{RUN}/npm.tar")
            winvm.powershell(winvm.USER, f"tar -xf {RUN}/npm.tar -C $env:LOCALAPPDATA; if ($LASTEXITCODE) {{ throw 'tar' }}; Remove-Item {RUN}/npm.tar")
        except SystemExit as e:
            print(f"npm 的缓存没有放进去，这次重新下载：{e}", file=sys.stderr)


def keep_npm_cache():
    """取回缓存，还原虚拟机之前。只给这一步的测试用，打包不用它。旧版本的包会越攒越多，太大就从头来。"""
    try:
        winvm.powershell(winvm.USER, f"tar -cf {RUN}/npm.tar -C $env:LOCALAPPDATA npm-cache/_cacache; if ($LASTEXITCODE) {{ throw 'tar' }}")
        fresh = NPM_CACHE.with_suffix(".new")
        winvm.copy(f"{winvm.USER}@127.0.0.1:{RUN}/npm.tar", str(fresh))
        if fresh.stat().st_size > NPM_CACHE_LIMIT:
            fresh.unlink()
            NPM_CACHE.unlink(missing_ok=True)
        else:
            fresh.replace(NPM_CACHE)
    except (SystemExit, OSError) as e:
        print(f"npm 的缓存没有取回，下次重新下载：{e}", file=sys.stderr)


def keep_dumps():
    """让 Windows 在 Janus 崩溃时留下整个内存，随报告取回；WinUI 结束应用（0xC000027B）的原因只在里面。还原虚拟机后就没有了。"""
    winvm.powershell(winvm.ADMIN, f"""New-Item {OUT}/dumps -ItemType Directory -Force | Out-Null; icacls {backslashed(OUT)}\\dumps /grant 'tester:(OI)(CI)M' /Q | Out-Null
        foreach ($program in 'Janus.exe', 'janus-server.exe') {{
            $key = "HKLM:\\SOFTWARE\\Microsoft\\Windows\\Windows Error Reporting\\LocalDumps\\$program"
            New-Item $key -Force | Out-Null
            Set-ItemProperty $key DumpFolder '{backslashed(OUT)}\\dumps' -Type ExpandString
            Set-ItemProperty $key DumpCount 2 -Type DWord; Set-ItemProperty $key DumpType 2 -Type DWord
        }}""")


OPENING = threading.Lock()


def backslashed(path):
    # cmd 把开头的斜杠当选项。
    return path.replace("/", "\\")


def run_step(step):
    """跑一步，等它结束：(退出码, 秒数)。"""
    at = f"{RUN}/steps/{step.name}"
    spec = {"commands": [{"argv": argv, "cwd": f"{REPO}/{cwd}".rstrip("/")} for argv, cwd in step.commands], "env": {**ENV, **step.env}, "limit": step.limit, "window": step.window}
    if step.admin:
        # 不看界面、要管理员的，直接经 SSH 跑。
        began = time.monotonic()
        with tempfile.NamedTemporaryFile() as log:
            code = 0
            for command in spec["commands"]:
                line = f"cd /d {backslashed(command['cwd'])} && set PYTHONUTF8=1&& {backslashed(' '.join(command['argv']))}"
                code = winvm.ssh(winvm.ADMIN, line, stdin=subprocess.DEVNULL, stdout=log, stderr=log).returncode
                if code:
                    break
            winvm.scp(winvm.USER, log.name, f"{at}.log")
        return code, time.monotonic() - began
    with tempfile.TemporaryDirectory(prefix="janus-windows-") as tmp:
        written = Path(tmp, f"{step.name}.json")
        written.write_text(json.dumps(spec, ensure_ascii=False), encoding="utf-8")
        # 一次一步：两条同时连上去，虚拟机会断开其中一条；在桌面上打开用的也是同一个任务名。
        with OPENING:
            winvm.scp(winvm.USER, written, f"{at}.json")
            winvm.on_desktop("C:/dev/python/pythonw.exe", f"{RUN}/guest.py", step.name)
    # 虚拟机里自己有时限；再多等一会儿还没有结果，就是它没有响应。
    end = time.monotonic() + step.limit + 120
    while time.monotonic() < end:
        with contextlib.suppress(subprocess.TimeoutExpired):
            done = winvm.ssh(winvm.USER, "type", f"{backslashed(at)}.done", capture_output=True, text=True, errors="replace", timeout=30)
            if done.returncode == 0:
                said = json.loads(done.stdout)
                return said["code"], said["seconds"]
            if not winvm.alive("qemu"):
                raise SystemExit("虚拟机中途退出了")
        time.sleep(3)
    return 125, step.limit + 120


def run_all(todo, run=run_step, say=print):
    """按 `after` 的先后跑，互不相干的同时跑，会打开窗口的除外：{名字: (退出码, 秒数)}，前面没通过、没有跑的是 None。"""
    came, left, running = {}, list(todo), {}
    shown = lambda step: step.window and any(other.window for other in running.values())  # noqa: E731
    pool = concurrent.futures.ThreadPoolExecutor(max(1, len(left)))
    try:
        while left or running:
            waiting = len(left)
            for step in list(left):
                if any(came.get(name, (0,)) is None or came.get(name, (0,))[0] for name in step.after):
                    came[step.name] = None
                    say(f"－ {step.title}：没跑，前面的没通过")
                    left.remove(step)
                elif all(name in came for name in step.after) and not shown(step):
                    say(f"… {step.title}")
                    running[pool.submit(run, step)] = step
                    left.remove(step)
            if not running:
                if len(left) == waiting:
                    raise SystemExit("有步骤永远等不到前面的：" + "；".join(f"{s.name} 等 {'、'.join(name for name in s.after if name not in came)}" for s in left))
                continue
            for done in concurrent.futures.wait(running, return_when=concurrent.futures.FIRST_COMPLETED).done:
                step = running.pop(done)
                came[step.name] = done.result()
                code, seconds = came[step.name]
                say(f"{'✗' if code else '✓'} {step.title}：{lasted(seconds)}" + (f"，退出码 {code}" if code else ""))
    finally:
        # 中断时不等正在跑的：接下来虚拟机停掉，它们发现以后自己结束。
        pool.shutdown(wait=False, cancel_futures=True)
    return came


def lasted(seconds):
    return f"{int(seconds) // 60} 分 {int(seconds) % 60} 秒"


def summary(commit, todo, came, seconds, listed, out):
    """写 `summary.md`；全部通过才是 True。"""
    said = {None: "没跑"}
    lines = [f"# Windows 测试：{commit}", "", f"总用时 {lasted(seconds)}（含启动和传文件；各步有同时跑的，加起来会更多）", "", "| 步骤 | 结果 | 用时 | 日志 |", "| --- | --- | --- | --- |"]
    for step in todo:
        at = came[step.name]
        result = said.get(at) or ("通过" if at[0] == 0 else f"没通过（{at[0]}）")
        lines.append(f"| {step.title} | {result} | {lasted(at[1]) if at else ''} | {f'steps/{step.name}.log' if at else ''} |")
    lines += ["", f"清单里还过不了、没算进结果的：{len(listed)} 项" if listed else "没有列为「还过不了」的测试或场景", *(f"- {one['name']}：{one['why']}" for one in listed)]
    (out / "summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return all(at and at[0] == 0 for at in came.values())


# ---- 命令 ----

def known(commit):
    """这个提交里写着还过不了的测试和场景：它们没有通过也不算红，所以要在报告里列出来。"""
    found = []
    for name, key in (("known_failures.toml", "tests"), ("known_scenarios.toml", "scenarios")):
        text = subprocess.run(["git", "-C", str(ROOT), "show", f"{commit}:backend/e2e/windows/{name}"], capture_output=True, text=True, check=True).stdout
        for group in tomllib.loads(text).get("group", []):
            listed = group[key]
            found += [{"name": one, "why": group["why"], **({"checks": listed[one]} if key == "scenarios" else {})} for one in listed]
    return found


def what_ran(todo, came, out):
    """真的跑了哪些：步骤，和取回的报告里有结果的场景。"""
    def reported(*at):
        try:
            return [r["name"] for r in json.loads(out.joinpath("report", *at, "report.json").read_text(encoding="utf-8"))["scenarios"]]
        except (OSError, ValueError):
            return []
    return {"steps": [s.name for s in todo if came[s.name] is not None], "scenarios": reported("scenarios", "report"), "window": reported("window")}


def write_json(tested, args, todo, came, seconds, listed, out):
    """`summary.json`，和 `just e2e` 的一样，打测过的标记时读它。`tested` 不能算数时是 None。"""
    asked = [*(["--all"] if args.all else []), *(x for one in args.only for x in ("--only", one))]
    builds = [s for s in todo if not s.group]
    ran = [s for s in todo if s.group]
    (out / "summary.json").write_text(json.dumps({
        "system": "windows", "commit": tested,
        "ran": what_ran(todo, came, out),
        "args": asked, "command": " ".join(["just e2e-windows run", *asked]), "seconds": round(seconds, 1),
        "passed": all(at is not None and at[0] == 0 for at in came.values()),
        # 两边同时编译，用时是长的那个。
        "build": {"seconds": round(max((came[s.name][1] for s in builds if came[s.name]), default=0), 1)},
        "steps": [{"name": s.title, "command": " && ".join(" ".join(argv) for argv, _ in s.commands), "seconds": round(came[s.name][1], 1) if came[s.name] else 0,
                   "passed": came[s.name] is not None and came[s.name][0] == 0} for s in ran],
        "known": listed}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def tools_now():
    """装的是哪些工具、怎样装的：变了就要重装。"""
    return hashlib.sha256((json.dumps(TOOLS) + (HERE / "tools.ps1").read_text(encoding="utf-8")).encode()).hexdigest()


def setup(args):
    began, mark = time.monotonic(), winvm.COPIES / COPY / "tools"
    # 工具装好就先存一次：后面编译依赖时断了，不用重装。
    if not (mark.exists() and mark.read_text() == tools_now()):
        install_tools(args.memory)
        mark.write_text(tools_now())
    warm(args.memory)
    print(f"准备好了，用了 {lasted(time.monotonic() - began)}")


def install_tools(memory):
    downloads = winvm.DOWNLOADS / "janus-tools"
    downloads.mkdir(parents=True, exist_ok=True)
    for name, (url, expected) in TOOLS.items():
        fetch.download(url, downloads / name, expected)
    if COPY in winvm.copies():
        vm("remove")
    vm("new")
    with machine(memory):
        winvm.powershell(winvm.ADMIN, "New-Item C:/dev/downloads -ItemType Directory -Force | Out-Null")
        for name in TOOLS:
            winvm.scp(winvm.ADMIN, downloads / name, f"C:/dev/downloads/{name}")
        with tempfile.TemporaryDirectory(prefix="janus-windows-") as tmp:
            # PowerShell 5 要有 BOM 才按 UTF-8 读。
            script = Path(tmp, "tools.ps1")
            script.write_text((HERE / "tools.ps1").read_text(encoding="utf-8"), encoding="utf-8-sig")
            winvm.scp(winvm.ADMIN, script, "C:/dev/tools.ps1")
        print("装 Visual Studio 的编译器、.NET、Rust、Python 和 Node.js，约 10 分钟", flush=True)
        done = winvm.ssh(winvm.ADMIN, "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r"C:\dev\tools.ps1", capture_output=True, text=True, errors="replace")
        if "tools-ready" not in done.stdout:
            raise SystemExit(f"工具没有装好：{done.stdout[-2000:]}{done.stderr[-2000:]}")
    vm("save")


def warm(memory):
    """编译一遍，只存下别人的包编译出来的。"""
    with machine(memory):
        put_checkout("HEAD")
        print("预先编译依赖", flush=True)
        todo = [s for s in steps(GROUPS) if s.name in ("service", "app", "lint")]
        came = run_all(todo)
        if any(at is None or at[0] for at in came.values()):
            out = Path(tempfile.mkdtemp(prefix="janus-windows-setup-"))
            collect(out)
            raise SystemExit(f"依赖没有编译好，日志在 {out}")
        # 只留别人的包编译出来的：Janus 自己的每次都重新编译。
        winvm.powershell(winvm.USER, f"""Set-Location {RUN}; Move-Item repo/backend/target target -Force; Remove-Item -Recurse -Force repo, steps, out
            Get-ChildItem target, clippy -Recurse -Filter '*janus*' | Sort-Object {{ $_.FullName.Length }} -Descending | Remove-Item -Recurse -Force""")
    vm("save")


def collect(out):
    """取回日志、报告和截图；取不回来的说出来，不影响已经有的结果。"""
    for name in ("steps", "out"):
        try:
            winvm.copy(f"{winvm.USER}@127.0.0.1:{RUN}/{name}", str(out / ("report" if name == "out" else name)))
        except SystemExit as e:
            print(f"✗ {e}", file=sys.stderr)


def choose():
    if not shutil.which("qemu-system-aarch64") or not winvm.CLEAN.exists():
        raise SystemExit("还没有 Windows 虚拟机，见 docs/operations/20261228-windows_vm.md#setup")
    winvm.choose(COPY)


def has_tools():
    if not (winvm.COPIES / COPY / "saved").exists():
        raise SystemExit("还没有装好工具的副本，先运行 just e2e-windows setup")


def run(args):
    if args.all and args.only:
        raise SystemExit("--all 和 --only 只能选一个")
    todo = steps(args.only)
    found = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--verify", "--quiet", args.commit + "^{commit}"], capture_output=True, text=True)
    if found.returncode:
        raise SystemExit(f"没有这个提交：{args.commit}")
    has_tools()
    commit = found.stdout.strip()
    if not args.only:
        scope = release_scope.plan(commit, args.all)
        todo = steps(scope.windows())
        print(release_scope.told(scope, "windows"))
    out = (args.out or Path(tempfile.mkdtemp(prefix="janus-windows-e2e-"))).resolve()
    if out.exists() and any(out.iterdir()):
        raise SystemExit(f"{out} 不是空的：里面的旧报告会被当成这一次的")
    out.mkdir(parents=True, exist_ok=True)
    listed, before = known(commit), lib.clean_commit()
    with machine(args.memory, "--force", "--reset"):
        began = time.monotonic()
        put_checkout(commit)
        keep_dumps()
        if any(s.name == "pack" for s in todo):
            put_packing()
        agents = any(s.name == "agents" for s in todo)
        if agents:
            put_npm_cache()
        came = run_all(todo)
        if agents and came["agents"] and came["agents"][0] == 0:
            keep_npm_cache()
        collect(out)
        seconds = time.monotonic() - began
    fine = summary(commit, todo, came, seconds, listed, out)
    # 虚拟机里的是这个提交，但开虚拟机、判断结果的脚本是检出的：两边要是同一个，测的时候也没有变过。
    tested = commit if before == commit == lib.clean_commit() else None
    write_json(tested, args, todo, came, seconds, listed, out)
    print("\n" + (out / "summary.md").read_text(encoding="utf-8"))
    for step in todo:
        log = out / "steps" / f"{step.name}.log"
        if came[step.name] and came[step.name][0] and log.exists():
            print(f"--- {step.title}\n" + "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-40:]) + "\n")
    print(f"{'全部通过' if fine else '没有全部通过'}；日志在 {out / 'steps'}，报告和截图在 {out / 'report'}")
    if fine and tested and not args.only:
        print(f"要用这个提交发版，打测过的标记时连这份一起给：just mark-tested <just e2e 的 summary.json> {out / 'summary.json'}")
    return 0 if fine else 1


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser(prog="just e2e-windows", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True)
    first = commands.add_parser("setup")
    first.set_defaults(do=setup)
    test = commands.add_parser("run")
    test.add_argument("commit", nargs="?", default="HEAD")
    test.add_argument("--only", action="append", default=[], metavar="组[:一项]", help=f"只跑这几组（可以写多次）：{'、'.join(GROUPS)}")
    test.add_argument("--all", action="store_true", help="场景全跑，也试安装、更新和卸载，不看改了什么")
    test.add_argument("--out", type=Path, help="报告放在这个目录，要是空的；默认是一个新的临时目录")
    test.set_defaults(do=run)
    for command in (first, test):
        command.add_argument("--memory", type=int, default=MEMORY_GB, help=f"虚拟机的内存，GB，默认 {MEMORY_GB}")
    args = parser.parse_args()
    choose()
    raise SystemExit(args.do(args))


if __name__ == "__main__":
    main()
