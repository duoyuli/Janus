#!/usr/bin/env python3
"""小基准：不开窗口能跑的热点花多少条指令，服务和 Mac 应用各几个，每个几种规模。在本机跑，不影响用户正在用的 Janus。

    just perf                          # 和这个分支从 main 分出来的地方比
    just perf --against v2027.01.01    # 和这个版本比
    just perf --alone                  # 只量现在的，不构建旧版
    just perf --only diff --only chat  # 只量名字里有这个词的
    just perf --only chat.open --sample     # 再列出时间花在哪些函数上，两个版本各多少
    just perf --blank                  # 两边都用现在的代码：应该一处变化都没有
"""
# @project-doc docs/operations/20261031-testing.md#running_tests

import argparse
import concurrent.futures
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.dirname(HERE)]

import compare  # noqa: E402
import report  # noqa: E402
import stacks  # noqa: E402
import versions  # noqa: E402
from lib import Failure, scratch, say  # noqa: E402
from versions import NOW, THEN  # noqa: E402

# 同时跑几轮：指令数几乎不受影响，CPU 时间只在读不到指令数时才看。
AT_ONCE = 4


def programs(version, ref):
    """{哪边的: 小基准的程序}，和编译不过的说明。一组编译不过，去掉那一组再来，别的照量。"""
    found, missing = {}, []

    def service(at):
        try:
            found["服务"] = versions.cargo(at, "-p", "janus-bench", "--bench", "hot")["hot"]
        except versions.Broken as e:
            missing.append(f"服务的小基准在{title(version)}上编译不过，比不了：{first(e)}")

    def mac(at, without=frozenset()):
        try:
            found["Mac"] = versions.swift(at, "JanusBench", "--product", "JanusBench")
            return
        except versions.Broken as e:
            groups = {f.rpartition("Cases+")[2].removesuffix(".swift") for f in e.files if "Cases+" in f} | {m[1] for f in e.files if (m := re.search(r"/Measured(\w+)\.swift$", f))}
            if not groups - without:
                missing.append(f"Mac 的小基准在{title(version)}上编译不过，比不了：{first(e)}")
                return
            missing.append(f"{'、'.join(sorted(groups))} 这几组在{title(version)}上编译不过，比不了：{first(e)}")
            without |= groups
        mac(versions.checkout(version, versions.laid(ref, versions.service_bench() + versions.mac_bench(without)), "bench"), without)
    at = versions.checkout(version, versions.laid(ref, versions.service_bench() + versions.mac_bench()), "bench")
    # 一组编译不过时 `mac` 会换掉源码，服务要先编完。
    service(at)
    mac(at)
    return found, missing


def first(e):
    return str(e).splitlines()[0][:300]


def title(version):
    return "旧版" if version == THEN else "新版"


def measured(program, names, *flags):
    """{「名字/规模」: 各项数}。`names` 是 None 时全量。"""
    if names is not None:
        names = {n.rpartition("/")[0] for n in names}
        if not names:
            return {}
    done = subprocess.run([program, *(x for n in sorted(names or ()) for x in ("--only", n)), *flags], capture_output=True, text=True)
    if done.returncode:
        raise Failure(f"{os.path.basename(program)}：{done.stderr.strip()[-800:]}")
    return {f"{r['name']}/{r['size']}": r for r in map(json.loads, done.stdout.splitlines())}


def sampled(program, name):
    """一边做 `name` 一边采样：系统的 `sample`，每毫秒一次。"""
    what, _, size = name.rpartition("/")
    with tempfile.TemporaryDirectory(prefix="janus-perf-sample-") as tmp:
        out = os.path.join(tmp, "stacks.txt")
        work = subprocess.Popen([program, "--only", what, "--size", size, "--for", "6"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            time.sleep(1)
            subprocess.run(["sample", str(work.pid), "4", "1", "-file", out], capture_output=True, check=True)
        finally:
            work.kill()
            work.wait()
        with open(out, encoding="utf-8", errors="replace") as f:
            return stacks.sample(f.read())


def main():
    sys.stdout.reconfigure(line_buffering=True)
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--against", metavar="版本", help="和哪个提交、分支或标签比；不写是这个分支从 main 分出来的地方")
    p.add_argument("--only", action="append", default=[], metavar="词")
    p.add_argument("--alone", action="store_true", help="只量现在的")
    p.add_argument("--blank", action="store_true", help="两边都用现在的代码，看量法自己会不会误报")
    p.add_argument("--sample", action="store_true", help="列出花在哪些函数上")
    a = p.parse_args()
    if sys.platform != "darwin":
        raise Failure("小基准数的是指令，只有 Mac 本机读得到")
    against = None if a.alone or a.blank else a.against or versions.fork()
    versions.hold()
    sides = {NOW: None} if a.alone else {THEN: against, NOW: None}
    say("构建（第一次要几分钟，以后只编译改过的）…")
    began = time.time()
    with concurrent.futures.ThreadPoolExecutor() as pool:
        made = dict(zip(sides, pool.map(lambda v: programs(v, sides[v]), sides)))
    say(f"  构建好了（{time.time() - began:.0f} 秒）")
    notes = [note for _, missing in made.values() for note in missing]
    began = time.time()

    def measure(version, names):
        got = {}
        with concurrent.futures.ThreadPoolExecutor() as pool:
            for one in pool.map(lambda program: measured(program, names), made[version][0].values()):
                got.update({name: {"shown" if r.get("shown") else "instructions": r.get("instructions"), "cpuNs": r.get("cpuNs")} for name, r in one.items()})
        return got

    listed = {name: program for _, program in sorted(made[NOW][0].items()) for name in measured(program, None, "--list")}
    names = [n for n in listed if not a.only or any(w in n for w in a.only)]
    # 有下限的，下限也要量。
    names += [n for n in listed if n not in names and n.rpartition("/")[0] in {report.LEAST.get(x.rpartition("/")[0]) for x in names}]
    if not names:
        raise Failure(f"没有这样的小基准；可以选 {'、'.join(sorted({n.rpartition('/')[0] for n in listed}))}" + "".join(f"\n{n}" for n in notes))
    out = scratch("janus-perf-")
    if a.alone:
        # 三轮取最少的：多出来的都是别的任务带来的。
        every = [measure(NOW, names) for _ in range(3)]
        now = {n: {k: min((r[n][k] for r in every if r[n][k] is not None), default=None) for k in every[0][n]} for n in names}
        text, first_, again = "", {}, {}
    else:
        found, first_, again = compare.compare(measure, names, say, AT_ONCE)
        found = {key: v for key, v in found.items() if key[0] in names}
        smallest = report.smallest({key: first_[key] for key in found}) if a.blank else ""
        text = ("两边都是工作区现在的样子。" if a.blank else f"旧版是 {versions.git('describe', '--always', '--tags', against)}，新版是工作区现在的样子。") + "\n\n" + report.comparison(found) + (f"\n## 多大的变化报得出来\n\n{smallest}" if smallest else "")
        now = {n: {} for n in names}
        for (n, k), (_, x) in first_.items():
            if n in now:
                now[n][k] = statistics.median(v) if (v := [v for v in x if v is not None]) else None
    text = "# 小基准\n\n" + text + ("\n## 比不了的\n\n" + "".join(f"- {n}\n" for n in notes) if notes else "") + "\n## 规模\n\n" + report.sizes(now)
    if least := report.least(now):
        text += f"\n## 离下限多远\n\n{least}"
    if a.sample:
        text += "\n## 花在哪些函数上\n\n每个只采最大的规模。\n"
        for name in {n.rpartition("/")[0]: n for n in names}.values():
            got, waited = {}, ""
            for version in sides:
                program = next((p_ for where, p_ in made[version][0].items() if (where == "Mac") == ("JanusBench" in listed[name])), None)
                if program and (x := measured(program, [name]).get(name)):
                    every = sampled(program, name)
                    busy = stacks.busy(every)
                    got[version] = stacks.spent(busy, x["instructions"] or x["cpuNs"])
                    waits = 1 - sum(n for n, _ in busy) / max(1, sum(n for n, _ in every))
                    if waits > 0.05:
                        waited += f"{title(version)}有 {waits:.0%} 的时间在等系统的别的进程，不在指令数里。\n\n"
            text += f"\n### {name}\n\n{waited}" + report.functions(got.get(THEN), got.get(NOW, {}))
    path = os.path.join(out, "report.md")
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)
    with open(os.path.join(out, "numbers.json"), "w", encoding="utf-8") as f:
        json.dump([{"name": n, "metric": m, "then": s[0], "now": s[1], "batch": batch} for batch, of in (("first", first_), ("again", again)) for (n, m), s in of.items()], f)
    say("\n" + text + f"\n量了 {time.time() - began:.0f} 秒。报告：{path}")


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"✗ {e}")
