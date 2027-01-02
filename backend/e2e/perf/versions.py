"""要比较的两个版本：各自的源码加上同一份测量代码，构建在系统的临时目录里。

正式的应用里没有测量代码。量的时候，把 `frontend/macos/perf/`、`frontend/windows/perf/` 里的文件放进两个版本的源码，再在驱动里接上几行，
所以旧版新版用的是同一份量法。盖好的样子是一个没有名字的 Git 提交（不动分支、暂存区和工作区），虚拟机和 GitHub 也从它取源码。
构建目录留着，下次只编译改过的；都在系统的临时目录，久不用由系统清掉。
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.dirname(HERE)]

from lib import ROOT, Failure, machine_lock  # noqa: E402
import system  # noqa: E402

THEN, NOW = "then", "now"
BUILDS = os.path.join(tempfile.gettempdir(), "janus-perf-builds")
MAC, WINDOWS = "frontend/macos", "frontend/windows"
BENCH = f"{MAC}/Sources/JanusBench"


@dataclass
class Overlay:
    """放进源码的：`files` 是 {放到哪: 本仓库里的哪个文件}；`texts` 是 {放到哪: 内容}；`edits` 是 {哪个文件: [(正则, 换成什么, 要换几处)]}，几处是 None 时有几处换几处。"""
    files: dict = field(default_factory=dict)
    texts: dict = field(default_factory=dict)
    edits: dict = field(default_factory=dict)

    def __add__(self, other):
        return Overlay({**self.files, **other.files}, {**self.texts, **other.texts}, {**self.edits, **other.edits})


def mac_app():
    """应用的驱动多一个命令 `smooth`，启动时计时，命令来了马上读、做完一条只停一下（一轮里几十条，平常的停顿加起来比量的时间还长）；测试自己的探针只留「点按钮」要用的，别的会拖慢滚动，用户那里没有。"""
    driver = f"{MAC}/Sources/JanusDriver"
    return Overlay({f"{driver}/Smooth.swift": f"{MAC}/perf/Smooth.swift"}, edits={
        f"{driver}/Snapshots.swift": [
            (r'(?m)^( +)(case "swipe", "wheel":)', r'\1case "smooth": await smooth(arg, in: target, store: store) { await run($0, model: model, dir: dir) }\n\1\2', 1),
            (r"(package func start\(_ model: AppModel\) \{\n)", r"\1        timeStart { model.stores?.root.agents.isEmpty == false }\n", 1),
            (r"(while true \{\n +try\? await Task\.sleep\(nanoseconds: )100_000_000\)", r"\g<1>20_000_000)", 1),
            (r"900_000_000 : 200_000_000", "900_000_000 : 50_000_000", 1)],
        f"{MAC}/Sources/JanusDesign/Probes.swift": [
            (r"(private struct Probed(?!Button)\w+: ViewModifier \{[^}]*?)@Environment\(\\\.probes\) private var probes\n", r"\1private let probes: (any Probes)? = nil\n", None),
            (r"\n *\.onScrollVisibilityChange\(threshold: 0\.5\) \{ probes\.button\(label, id: id, inView: \$0\) \}", "", 1)]})


# 量页面里面的那几组，各要从哪个模块递出来（`perf/<组>.swift` 盖进去）。
INSIDE = {"Diff": "JanusSession", "Document": "JanusSession", "Shell": "JanusShell"}


def mac_bench(without=()):
    """不开窗口的小基准，一个只在这里有的程序。`without` 里的几组在这个版本上编译不过。"""
    here = os.path.join(ROOT, MAC, "perf", "JanusBench")
    groups = {m[1]: name for name in sorted(os.listdir(here)) if (m := re.fullmatch(r"Cases\+(\w+)\.swift", name)) and m[1] not in without}
    files = {f"{BENCH}/{name}": f"{MAC}/perf/JanusBench/{name}" for name in os.listdir(here) if "+" not in name or name in groups.values()}
    files |= {f"{MAC}/Sources/{module}/Measured{group}.swift": f"{MAC}/perf/{group}.swift" for group, module in INSIDE.items() if group in groups}
    target = ('\npackage.targets.append(.executableTarget(name: "JanusBench", dependencies: [' + ", ".join(
        f'"Janus{m}"' for m in ("Base", "Design", "Platform", "Session", "Settings", "Shell", "State", "Steward", "Wire")) + "]))\n")
    return Overlay(files, {f"{BENCH}/All.swift": f"@MainActor let cases = {' + '.join(f'{g[0].lower()}{g[1:]}Cases' for g in groups)}\n"},
                   {f"{MAC}/Package.swift": [(r"\Z", target.replace("\\", r"\\"), 1)]})


def service_bench():
    crate = "backend/crates/janus-bench"
    listed = git("ls-files", "-co", "--exclude-standard", crate).splitlines()
    return Overlay({path: path for path in listed})


def windows_app():
    driver = f"{WINDOWS}/src/Janus.Driver"
    return Overlay({f"{driver}/Smooth.cs": f"{WINDOWS}/perf/Smooth.cs"}, edits={f"{driver}/Snapshots.cs": [
        (r'(?m)^( +)(case "sidebar": )', r'\1case "smooth": await Measure(stores, arg); break;\n\1\2', 1),
        (r"(\(model, window\) = \(driven, shown\);\r?\n)", r"\1        _ = TimeStart();\n", 1)]})


def git(*args, env=None, text=True, ok=(0,), **kw):
    done = subprocess.run(["git", *args], cwd=ROOT, env={**os.environ, **(env or {})}, capture_output=True, text=text, **kw)
    if done.returncode not in ok:
        raise Failure(f"git {' '.join(args[:3])}：{(done.stderr if text else done.stderr.decode(errors='replace')).strip()}")
    return done.stdout.strip() if text else done.stdout


def fork():
    """这个分支从 main 分出来的地方；就在 main 上时，是上一个提交。"""
    base = git("merge-base", "HEAD", "main" if exists("main") else "origin/main")
    return base if base != git("rev-parse", "HEAD") or git("status", "--porcelain") else git("rev-parse", "HEAD~1")


def exists(ref):
    return subprocess.run(["git", "rev-parse", "-q", "--verify", ref + "^{commit}"], cwd=ROOT, capture_output=True).returncode == 0


def laid(ref, overlay):
    """`ref`（None 是工作区现在的样子，没提交的也算）加上 `overlay`，成为一个没有名字的提交，返回它的 id。"""
    with tempfile.TemporaryDirectory(prefix="janus-perf-index-") as tmp:
        index = {"GIT_INDEX_FILE": os.path.join(tmp, "index")}
        if ref is None:
            shutil.copy(git("rev-parse", "--path-format=absolute", "--git-path", "index"), index["GIT_INDEX_FILE"])
            changed = git("ls-files", "-mdo", "--exclude-standard", "-z", env=index, text=False)
            git("update-index", "--add", "--remove", "-z", "--stdin", env=index, text=False, input=changed)
        else:
            git("read-tree", ref, env=index)

        def put(path, data):
            blob = git("hash-object", "-w", "--stdin", text=False, input=data).decode().strip()
            git("update-index", "--add", "--cacheinfo", f"100644,{blob},{path}", env=index)
        for path, source in overlay.files.items():
            with open(os.path.join(ROOT, source), "rb") as f:
                put(path, f.read())
        for path, text in overlay.texts.items():
            put(path, text.encode())
        for path, edits in overlay.edits.items():
            text = git("show", f":{path}", env=index, text=False).decode()
            for pattern, to, times in edits:
                text, n = re.subn(pattern, to, text)
                if n != times and (times is not None or not n):
                    raise Failure(f"{path} 里找不到接测量代码的地方（{pattern}）：改一下 backend/e2e/perf/versions.py")
            put(path, text.encode())
        who = {f"GIT_{role}_{what}": value for role in ("AUTHOR", "COMMITTER") for what, value in (("NAME", "perf"), ("EMAIL", "perf@example.invalid"), ("DATE", "2000-01-01T00:00:00Z"))}
        return git("commit-tree", git("write-tree", env=index), "-m", "perf", env=who)


def checkout(version, commit, what="app"):
    """`commit` 的源码，在留着构建结果的目录里；只有变了的文件是新的，所以只重新编译它们。`what` 是拿来构建什么：盖上去的文件不同，各用各的目录，免得来回重新编译。"""
    at = os.path.join(BUILDS, f"{what}-{version}")
    if not os.path.isdir(os.path.join(at, ".git")):
        os.makedirs(BUILDS, exist_ok=True)
        shutil.rmtree(at, ignore_errors=True)
        # 共用本仓库的对象，不复制。
        git("clone", "-q", "--shared", "--no-checkout", git("rev-parse", "--path-format=absolute", "--git-common-dir"), at)
    for args in (["checkout", "-qf", "--detach", commit], ["clean", "-qfd"]):
        done = subprocess.run(["git", "-C", at, *args], capture_output=True, text=True)
        if done.returncode:
            raise Failure(f"{at}：{done.stderr.strip()}")
    return at


def hold():
    """构建目录一次只给一个人用。返回的交给 `let_go`。"""
    os.makedirs(BUILDS, exist_ok=True)
    return machine_lock("just perf", system.lock_file("janus-perf"), "JANUS_PERF_LOCK_HELD", "性能测量")


class Broken(Exception):
    """编译不过；`files` 是出错的文件。"""

    def __init__(self, text, files=()):
        super().__init__(text)
        self.files = set(files)


def build(argv, cwd):
    done = subprocess.run(argv, cwd=cwd, capture_output=True, text=True, errors="replace")
    if done.returncode:
        said = re.sub(r"\x1b\[[0-9;]*m", "", done.stdout + done.stderr)
        # 写明文件和行号的在前，「Build failed」这样的在后。
        lines = sorted(dict.fromkeys(line for line in said.splitlines() if re.search(r"(^|: )error(\[\w+\])?: ", line)), key=lambda line: not line.startswith("/"))
        raise Broken("\n".join(lines) or said[-2000:], [m[1] for line in lines if (m := re.match(r"(/.+?):\d+:\d+: ", line))])


def swift(at, product, *flags):
    mac = os.path.join(at, MAC)
    build(["swift", "build", "-c", "release", *flags], mac)
    return os.path.join(subprocess.run(["swift", "build", "-c", "release", "--show-bin-path"], cwd=mac, capture_output=True, text=True, check=True).stdout.strip(), product)


def cargo(at, *args):
    """在 `at` 里构建，返回要找的那个程序。旧版的锁文件里没有小基准，所以不带 `--locked`；用到的包都已经下载过，不上网。"""
    back = os.path.join(at, "backend")
    build(["cargo", "build", "--release", "--offline", "-q", *args], back)
    done = subprocess.run(["cargo", "build", "--release", "--offline", "-q", "--message-format", "json", *args], cwd=back, capture_output=True, text=True, check=True)
    made = [json.loads(line) for line in done.stdout.splitlines() if line.startswith("{")]
    return {m["target"]["name"]: m["executable"] for m in made if m.get("executable")}
