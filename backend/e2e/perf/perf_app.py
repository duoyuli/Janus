#!/usr/bin/env python3
"""产品场景：真实的应用和服务装满数据，滑动、开关、打字、边写边显示，量每一件花多少，和旧版交替着比。窗口只开在虚拟机里。

    just perf-app                      # Mac 虚拟机，和这个分支从 main 分出来的地方比
    just perf-app --windows            # Windows 虚拟机
    just perf-app --against v2027.01.01
    just perf-app --only 改动 --sample  # 只量名字里有这个词的，再列出时间花在哪些函数上
    just perf-app --alone              # 只量现在的，开三次应用
    just perf-app --all                # 不常用的页面也量
    just perf-app --blank              # 两边都用现在的代码：应该一处变化都没有

变慢和变快的会自动采样。`--here` 在这台 Windows 上直接构建、直接跑，给 GitHub 用：它会打开窗口。
"""
# @project-doc docs/operations/20261031-testing.md#running_tests

import argparse
import concurrent.futures
import contextlib
import os
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.dont_write_bytecode = True
if not hasattr(os, "getuid"):
    os.getuid = lambda: 0
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.dirname(HERE)]

import versions  # noqa: E402
from inside import Rounds  # noqa: E402
from lib import Failure, let_go, machine_lock, say, scratch, waiting  # noqa: E402
from versions import MAC, NOW, THEN, WINDOWS  # noqa: E402

# 测试用的虚拟机要给用户让路，优先级最低；量速度时不行：别的会话一编译，同一件事能差一倍。所以按平常的优先级跑，处理器只占这几个。
CPUS = 4
INSIDE = "backend/e2e/perf/inside.py"
# 仓库的代码规范不管盖上去的测量代码，旧版的规范也可能不同。
PUBLISH = ["dotnet", "publish", "src/Janus", "-c", "Release", "-o", "bin/app", "-p:RunAnalyzers=false", "-p:TreatWarningsAsErrors=false"]


def built(version, commit):
    """Mac 上构建一个版本：(源码在哪, 服务的各个程序, 应用)。服务和应用都是发布用的优化。"""
    at = versions.checkout(version, commit)
    with concurrent.futures.ThreadPoolExecutor() as pool:
        server, app = pool.submit(versions.cargo, at), pool.submit(versions.swift, at, "Janus")
        return at, server.result(), app.result()


def on_mac(commits, flags, out):
    """构建在本机，窗口开在虚拟机里。"""
    sys.path.insert(0, os.path.join(versions.ROOT, MAC, "e2e"))
    import vm
    from app import app_files
    from lib import lower_priority
    building = versions.hold()
    lower_priority()
    say("构建（第一次要几分钟，以后只编译改过的）…")
    began = time.time()
    with concurrent.futures.ThreadPoolExecutor() as pool:
        made = dict(zip(commits, pool.map(lambda v: built(v, commits[v]), commits)))
    say(f"  构建好了（{time.time() - began:.0f} 秒）")
    with tempfile.TemporaryDirectory(prefix="janus-perf-push-") as tmp:
        entries, sides = {}, []
        for version, (_, programs, app) in made.items():
            repo = os.path.join(tmp, version, "repo")
            os.makedirs(repo)
            packed = versions.git("archive", commits[version], text=False)
            subprocess.run(["tar", "-xf", "-", "-C", repo], input=packed, check=True)
            # 测试脚本从 Git 认出仓库在哪。
            subprocess.run(["git", "init", "-q", repo], check=True)
            entries[f"{version}/repo"] = repo
            # 服务带着哪几个程序，各个版本不一样：构建出什么就带什么。
            for to, at in {**{f"bin/{name}": at for name, at in programs.items()}, **app_files(app)}.items():
                entries[f"{version}/{to}"] = kept = os.path.join(tmp, version, "built", to)
                os.makedirs(os.path.dirname(kept), exist_ok=True)
                # 同一份数据，不占地方：构建目录就能马上还给别人。
                subprocess.run(["cp", "-cR", at, kept], check=True)
            sides += [f"--{version}", *(vm.guest_dir("perf", version, *p) for p in (("repo",), ("bin", "janus"), ("app", "Janus")))]
        if building:
            let_go(building)
        argv = [f"{vm.CLT}/usr/bin/python3", "-I", vm.guest_dir("perf", NOW, "repo", *INSIDE.split("/")), *sides, "--out", vm.guest_dir("perf", "out"), *flags]
        # 先构建，再排队：占着测试的锁编译，别人只能干等。还没开始时让一次，以后每次轮到都至少量完一轮。
        lock = machine_lock("just perf-app")
        if lock and tests_wait():
            give_way(lock)
            lock = machine_lock("just perf-app")
        while True:
            code = one_turn(vm, entries, argv, out, lock)
            if code != Rounds.CODE:
                return code
            kept = os.path.join(tmp, Rounds.FILE)
            os.replace(os.path.join(out, Rounds.FILE), kept)
            shutil.rmtree(out)
            os.makedirs(out)
            if Rounds.FILE not in entries:
                argv += ["--resume", vm.guest_dir("perf", Rounds.FILE)]
            entries[Rounds.FILE] = kept
            give_way(lock)
            lock = machine_lock("just perf-app")


def tests_wait():
    """有功能测试在等虚拟机；别的性能测量不算，免得互相让来让去。"""
    return waiting(but=os.path.basename(__file__))


def give_way(lock):
    say("功能测试在等虚拟机，先让给它；它用完接着量。")
    let_go(lock)
    # 等它拿到锁，再排到后面。
    time.sleep(5)


def one_turn(vm, entries, argv, out, lock):
    """开一台虚拟机来量，量完就关；中途有功能测试来等，量完那一轮就停，返回 `Rounds.CODE`。"""
    with contextlib.closing(vm.start(holder="Janus 的性能测量", cpus=CPUS, first=True)) as machine:
        machine.push("perf", entries)
        over = threading.Event()

        def watch():
            while not over.wait(10):
                if tests_wait() and not machine.ssh(f"touch {shlex.quote(vm.guest_dir('perf', 'out', Rounds.ASKED))}", capture_output=True).returncode:
                    return
        if lock:
            threading.Thread(target=watch, daemon=True).start()
        try:
            return machine.run_test("perf", argv, {}, out)
        finally:
            over.set()


def on_windows(commits, flags, out):
    """构建和窗口都在 Windows 虚拟机里。"""
    sys.path.insert(0, os.path.join(versions.ROOT, "backend", "e2e", "windows_vm"))
    import janus_tests as tests
    import winvm
    tests.choose()
    tests.has_tools()
    dirs = {NOW: tests.REPO, THEN: f"{tests.RUN}/then"}
    todo, before = [], ()
    for version in reversed(list(commits)):
        # 两个版本先后用同一个输出目录，别人的包只编译一次；编完把程序挪开。
        kept = f"{tests.RUN}/{version}-server"
        at = os.path.relpath(dirs[version], tests.REPO).replace(os.sep, "/")
        todo += [tests.Step(f"service-{version}", f"编译{'旧版' if version == THEN else '新版'}的服务", [
                    *(tests.TOOLCHAIN if version == NOW else []), (["cargo", "build", "--locked", "--bins"], f"{at}/backend"),
                    ([tests.PYTHON, "-c", f"import glob, os, shutil; os.makedirs({kept!r}); [shutil.copy(f, {kept!r}) for f in glob.glob({tests.DEBUG + '/*.exe'!r})]"], "")],
                    before, env={"CARGO_TARGET_DIR": tests.TARGET}),
                 tests.Step(f"app-{version}", f"编译{'旧版' if version == THEN else '新版'}的应用", [(PUBLISH, f"{at}/{WINDOWS}")])]
        before = (f"service-{version}",)
    sides = [x for v in commits for x in (f"--{v}", dirs[v], f"{tests.RUN}/{v}-server/janus.exe", f"{dirs[v]}/{WINDOWS}/bin/app/Janus.exe")]
    todo.append(tests.Step("perf", "量", [([tests.PYTHON, INSIDE, *sides, "--out", f"{tests.OUT}/perf", *flags], "")], tuple(s.name for s in todo), limit=90 * 60, window=True))
    # 两种虚拟机各排各的队；同时开着，谁也量不准。
    machine_lock("just perf-app --windows")
    with tests.machine(tests.MEMORY_GB, "--force", "--reset", holder="Janus 的性能测量", cpus=CPUS):
        tests.put_checkout(commits[NOW])
        if THEN in commits:
            with tempfile.TemporaryDirectory(prefix="janus-perf-push-") as tmp:
                packed = os.path.join(tmp, "then.tar")
                versions.git("archive", "-o", packed, commits[THEN])
                winvm.scp(winvm.USER, packed, f"{tests.RUN}/then.tar")
            winvm.powershell(winvm.USER, f"Set-Location {tests.RUN}; New-Item -ItemType Directory then | Out-Null; tar -xmf then.tar -C then; if ($LASTEXITCODE) {{ throw 'tar' }}; Remove-Item then.tar; git init -q then")
        came = tests.run_all(todo)
        tests.collect(Path(out))
    # 和 Mac 的放在同样的地方。
    at = os.path.join(out, "report", "perf")
    if os.path.isdir(at):
        for name in os.listdir(at):
            shutil.move(os.path.join(at, name), os.path.join(out, name))
    failed = [s for s in todo if came[s.name] is None or came[s.name][0]]
    for step in failed:
        log = Path(out, "steps", f"{step.name}.log")
        if log.exists():
            say(f"--- {step.title}\n" + "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-40:]))
    return 1 if failed else 0


def here(commits, flags, out):
    """就在这台 Windows 上，给 GitHub 用。"""
    if sys.platform != "win32" or not os.environ.get("CI"):
        raise Failure("--here 会打开窗口，只在 GitHub 的 Windows 上用")
    sides = []
    for version, commit in commits.items():
        at = versions.checkout(version, commit)
        # 两个版本先后用同一个输出目录，别人的包只编译一次。
        target, kept = os.path.join(versions.BUILDS, "target"), os.path.join(versions.BUILDS, f"{version}-server")
        subprocess.run(["cargo", "build", "--locked", "--bins"], cwd=os.path.join(at, "backend"), env={**os.environ, "CARGO_TARGET_DIR": target}, check=True)
        os.makedirs(kept, exist_ok=True)
        for program in Path(target, "debug").glob("*.exe"):
            shutil.copy(program, kept)
        subprocess.run(PUBLISH, cwd=os.path.join(at, WINDOWS), check=True)
        sides += [f"--{version}", at, os.path.join(kept, "janus.exe"), os.path.join(at, WINDOWS, "bin", "app", "Janus.exe")]
    return subprocess.run([sys.executable, os.path.join(versions.ROOT, INSIDE), *sides, "--out", out, *flags]).returncode


def main():
    sys.stdout.reconfigure(line_buffering=True)
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--windows", action="store_true", help="在 Windows 虚拟机里量 Windows 应用")
    p.add_argument("--here", action="store_true", help="就在这台 Windows 上（GitHub 用）")
    p.add_argument("--against", metavar="版本", help="和哪个提交、分支或标签比；不写是这个分支从 main 分出来的地方")
    p.add_argument("--only", action="append", default=[], metavar="词")
    p.add_argument("--all", action="store_true", help="不常用的页面也量")
    p.add_argument("--alone", action="store_true", help="只量现在的")
    p.add_argument("--blank", action="store_true", help="两边都用现在的代码，看量法自己会不会误报")
    p.add_argument("--sample", action="store_true", help="每个场景都列出花在哪些函数上；不写只列变了的")
    a = p.parse_args()
    overlay = versions.windows_app() if a.windows or a.here else versions.mac_app()
    against = None if a.alone or a.blank else a.against or versions.fork()
    commits = {} if a.alone else {THEN: versions.laid(against, overlay)}
    commits[NOW] = versions.laid(None, overlay)
    title = "只量了工作区现在的样子。" if a.alone else "两边都是工作区现在的样子。" if a.blank else f"旧版是 {versions.git('describe', '--always', '--tags', against)}，新版是工作区现在的样子。"
    flags = [*(x for w in a.only for x in ("--only", w)), *(["--all"] if a.all else []), *(["--sample"] if a.sample else []), *(["--blank"] if a.blank else []), "--title", title]
    out = scratch("janus-perf-")
    try:
        code = (here if a.here else on_windows if a.windows else on_mac)(commits, flags, out)
    except versions.Broken as e:
        raise Failure(f"编译不过，比不了：\n{e}") from None
    if os.path.exists(os.path.join(out, "report.md")) and a.windows:
        with open(os.path.join(out, "report.md"), encoding="utf-8") as f:
            say("\n" + f.read())
    say(f"\n报告：{out}")
    return code


if __name__ == "__main__":
    # 被叫停时也走完 `finally`：关掉虚拟机和连着它的 ssh。
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    try:
        sys.exit(main())
    except Failure as e:
        sys.exit(f"✗ {e}")
