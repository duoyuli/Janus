#!/usr/bin/env python3
"""在有桌面的那台机器里（虚拟机，或 GitHub 的 Windows）：两个版本各起一个进程（`scenes.py`），交替着量，下结论，给变慢的采样，写报告。

    inside.py --now 源码 服务 应用 [--then 源码 服务 应用] --out 目录 [--only 词 …] [--all] [--sample] [--blank]

每个版本给它的源码在哪，和构建好的两个程序。没有 `--then` 就只量现在的。
"""

import argparse
import concurrent.futures
import json
import os
import statistics
import subprocess
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.dirname(HERE)]

import compare  # noqa: E402
import report  # noqa: E402
import scenes  # noqa: E402
import stacks  # noqa: E402
from compare import NOW, THEN  # noqa: E402
from judge import Kind  # noqa: E402


def say(text):
    print(text, flush=True)


class Side:
    """管一个版本的那个进程。"""

    def __init__(self, version, at, out):
        repo, server, app = at
        self.version, self.failed, self.seen = version, {}, {}
        os.makedirs(out, exist_ok=True)
        self.log = os.path.join(out, f"{version}.log")
        self.proc = subprocess.Popen([sys.executable, "-u", os.path.join(HERE, "scenes.py"), "--version", version, "--repo", repo, "--server", server,
                                      "--app", app, "--out", os.path.join(out, version)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(self.log, "w", encoding="utf-8"),
                                     text=True, encoding="utf-8", env={**os.environ, "PYTHONUTF8": "1"})

    def ask(self, **what):
        try:
            self.proc.stdin.write(json.dumps(what) + "\n")
            self.proc.stdin.flush()
            for line in self.proc.stdout:
                if line.startswith("@@"):
                    return json.loads(line[2:])
        except BrokenPipeError:
            pass
        with open(self.log, encoding="utf-8", errors="replace") as f:
            raise SystemExit(f"✗ {title(self.version)}的进程退出了：\n{f.read()[-3000:]}")

    def took(self, got):
        """记下一轮说的，返回量到的。"""
        for name, why in got.get("failed", {}).items():
            if name not in self.failed:
                say(f"  ✗ {title(self.version)} {name}：{why[:300]}")
            self.failed.setdefault(name, why)
        for name, said in got.get("seen", {}).items():
            self.seen.setdefault(name, []).append(said)
        return got.get("metrics", {})

    def close(self):
        if self.proc.poll() is None:
            self.proc.stdin.close()
            self.proc.stdout.read()
            self.proc.wait(60)


class Awake:
    """处理器闲下来就降速，打字、流式这种断断续续的活同一件能差两三倍。量的时候每个核上有一个最低优先级的空转，不让它降速；有正事时它让开。"""

    def __enter__(self):
        code = "import os\nif hasattr(os, 'nice'): os.nice(20)\nwhile True: pass"
        flags = {"creationflags": subprocess.IDLE_PRIORITY_CLASS} if sys.platform == "win32" else {}
        self.spinning = [subprocess.Popen([sys.executable, "-I", "-c", code], **flags) for _ in range(os.cpu_count() or 1)]

    def __exit__(self, *_):
        for one in self.spinning:
            one.kill()
            one.wait()


def title(version):
    return "旧版" if version == THEN else "新版"


# 每个场景和哪个比才公平：滚动比空的，开关比空面板。Windows 上只有改动是一行一行现做的，别的比的是一整页空的。
def floor_of():
    found = {}
    for scene in scenes.scenes():
        if scene.how.startswith("scroll"):
            found[scene.name] = "空页面-滑动" if scenes.WINDOWS and not scene.name.startswith("改动") else "空列表-滑动"
        elif scene.how.startswith("do"):
            found.update(zip(scene.names, ("空面板-打开", "空面板-关闭")))
    return found


def chosen(only, every):
    """要量的场景，它们要的数据，和它们的下限。"""
    # 有了 Agent，应用才算启动完，所以总要有一个团队。
    names, need = [], ["team"]
    if not only or any(w in scenes.START for w in only):
        names.append(scenes.START)
    here = [s for s in scenes.scenes() if not s.only or s.only == sys.platform]
    # 一个词先找平时就量的；平时不量的，要么加 `--all`，要么只有它们叫这个名字。
    usual = {w for w in only if any(w in n for s in here if s.core for n in s.names)}
    for scene in here:
        wanted = [n for n in scene.names if (any(w in n and (every or scene.core or w not in usual) for w in only) if only else scene.core or every and not scene.floor)]
        names += wanted
        need += [p for p in scene.parts if wanted and p not in need]
    # 有下限的，下限也要量。
    return names, need, [f for f in dict.fromkeys(floor_of().get(n) for n in names) if f and f not in names]


class LetGo(Exception):
    """有人在等这台机器：量到这一轮为止，下次接着量。每次来至少量完一轮新的，不然总有人等时永远量不完。"""


class Rounds:
    """量过的每一轮，按先后记着。让出机器以后重新来时，同样的比较从头走一遍，量过的直接拿来用。"""
    FILE, ASKED = "rounds.json", "let-go"
    # 让出机器时的退出码。
    CODE = 75

    def __init__(self, sides, out, before=None):
        self.sides, self.out, self.done, self.at, self.new = sides, out, [], 0, 0
        if before:
            with open(before, encoding="utf-8") as f:
                self.done = json.load(f)

    def measure(self, version, names):
        side, asked = self.sides[version], sorted(names)
        if self.at < len(self.done):
            *was, got = self.done[self.at]
            if was != [version, asked]:
                raise SystemExit("✗ 接不上以前量的：要量的场景变了")
        elif self.new and os.path.exists(os.path.join(self.out, self.ASKED)):
            with open(os.path.join(self.out, self.FILE), "w", encoding="utf-8") as f:
                json.dump(self.done, f, ensure_ascii=False)
            raise LetGo
        else:
            t, got = time.time(), side.ask(do="round", names=asked)
            self.done.append([version, asked, got])
            self.new += 1
            say(f"  第 {len(self.done)} 次打开，{title(version)}，{len(got.get('metrics', {}))} 个场景（{time.time() - t:.0f} 秒）")
        self.at += 1
        return side.took(got)


def sampled(sides, name, into):
    """`name` 花在哪些函数上，每做一次多少毫秒；采不到的写原因。"""
    spent, notes = {}, []
    for version, side in sides.items():
        got = side.ask(do="sample", name=name, into=into)
        if "error" in got:
            notes.append(f"{title(version)}没有采到：{got['error']}")
            continue
        try:
            with open(got["file"], "rb") as f:
                data = f.read()
            found = stacks.nettrace(data, got["between"]) if scenes.WINDOWS else stacks.sample(data.decode(errors="replace"))
        except Exception as e:  # noqa: BLE001
            # 采样只是锦上添花，读不出来也要有报告。
            notes.append(f"{title(version)}的采样读不出来：{e}")
            continue
        # 说好每毫秒一个样本，机器慢时采不到那么多：按这段时间里实际采了多少折成毫秒。等着的时候不算。
        each = (got["between"][1] - got["between"][0]) / 1e6 / max(1, sum(n for n, _ in found)) / got["times"]
        spent[version] = {f: n * each for f, n in stacks.spent(stacks.busy(found)).items()}
    both = next(s.names for s in scenes.scenes() if name in s.names)
    text = f"\n### {name}\n\n" + (f"{both[0]}和{both[1]}轮着做，合在一起算。\n\n" if len(both) > 1 else "") + "".join(f"- {n}\n" for n in notes)
    if NOW in spent:
        text += report.functions(spent.get(THEN), spent[NOW], " ms")
    return text


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--now", nargs=3, required=True)
    p.add_argument("--then", nargs=3)
    p.add_argument("--out", required=True)
    p.add_argument("--only", action="append", default=[])
    p.add_argument("--all", action="store_true")
    p.add_argument("--sample", action="store_true")
    p.add_argument("--blank", action="store_true")
    p.add_argument("--title", default="")
    p.add_argument("--resume", help="让出机器以前量过的那些轮")
    a = p.parse_args()
    a.out = os.path.abspath(a.out)
    names, need, floors = chosen(a.only, a.all)
    if a.only and not [n for n in names if any(w in n for w in a.only)]:
        raise SystemExit(f"没有这样的场景；可以选 {'、'.join(n for s in scenes.scenes() for n in s.names)}")
    began = time.time()
    sides = {v: Side(v, at, a.out) for v, at in ((THEN, a.then), (NOW, a.now)) if at}
    try:
        say(f"装数据：{'、'.join(need) or '不用'}…")
        with concurrent.futures.ThreadPoolExecutor() as pool:
            for side, got in zip(sides.values(), pool.map(lambda s: s.ask(do="fill", parts=need), sides.values())):
                if "error" in got:
                    raise SystemExit(f"✗ {title(side.version)}装不进数据：{got['error']}")
        say(f"  装好了（{time.time() - began:.0f} 秒）。量 {len(names)} 个场景…")
        measure = Rounds(sides, a.out, a.resume).measure
        with Awake():
            # 先各空开一次：程序刚装好时要从磁盘读，第一次打开慢几倍。
            for side in sides.values():
                side.ask(do="round", names=[])
            least = measure(NOW, floors) if floors else {}
            if a.then:
                found, first, again = compare.compare(measure, names, say)
            else:
                found, again, first = {}, {}, {}
                for got in [measure(NOW, set(names)) for _ in range(3)]:
                    for name, metrics in got.items():
                        for metric, x in metrics.items():
                            first.setdefault((name, metric), ([], []))[1].append(x)
        now = {}
        for (name, metric), sidesof in first.items():
            now.setdefault(name, {})[metric] = [x for x in sidesof[1] if x is not None]
        now.update({name: {metric: [x] for metric, x in metrics.items()} for name, metrics in least.items()})
        text = f"# 产品场景\n\n{a.title}\n\n"
        text += report.comparison(found) if found else report.numbers({n: now[n] for n in names if n in now})
        wrong = {}
        for v, side in sides.items():
            for name, why in side.failed.items():
                wrong.setdefault((v, why), []).append(name)
        notes = [f"{title(v)} {'、'.join(names_)}：{why}" for (v, why), names_ in wrong.items()]
        if a.blank:
            text += "\n## 多大的变化报得出来\n\n" + report.smallest({key: first[key] for key in found})
        text += ("\n## 没做成的\n\n" + "".join(f"- {n}\n" for n in notes) if notes else "") + "\n## 离下限多远\n\n" + report.floors(now, floor_of())
        with open(os.path.join(a.out, "numbers.json"), "w", encoding="utf-8") as f:
            json.dump({"numbers": [{"name": n, "metric": m, "then": s[0], "now": s[1], "batch": batch} for batch, of in (("first", first), ("again", again)) for (n, m), s in of.items()],
                       "seen": {v: side.seen for v, side in sides.items()}}, f, ensure_ascii=False)
        slower = list(dict.fromkeys(name for (name, _), v in found.items() if v.kind in (Kind.SLOWER, Kind.FASTER)))
        look = [n for n in (names if a.sample else slower) if n not in (scenes.START, "内存", "空闲") and not n.startswith("空")]
        # 一开一关是一起采的。
        look = list({next(s.name for s in scenes.scenes() if n in s.names): n for n in reversed(look)}.values())[::-1]
        if look:
            say(f"采样：{'、'.join(look)}…")
            text += "\n## 花在哪些函数上\n\n每做一次的毫秒数，算在最里面的那个 Janus 函数上，包括它引起的系统的活。「系统：」开头的，栈里没有 Janus 的函数，按系统在做什么分。\n" + "".join(sampled(sides, n, a.out) for n in look)
    except LetGo:
        return Rounds.CODE
    finally:
        for side in sides.values():
            side.close()
    with open(os.path.join(a.out, "report.md"), "w", encoding="utf-8") as f:
        f.write(text)
    say(f"\n{text}\n用了 {time.time() - began:.0f} 秒。")
    # 快慢不算失败，没量到算。
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
