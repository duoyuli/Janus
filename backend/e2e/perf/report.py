"""把量出来的写成一份报告：先写变了的，再写全部，最后写离下限多远。"""

import math
import statistics

import judge
import stacks
from judge import Kind

# 一帧最多这么久：屏幕每秒刷新 120 次。
FRAME_MS = 1000 / 120


def number(x):
    """三位有效数字，大的写成万、亿。"""
    if x is None:
        return "没有"
    for size, unit in ((1e8, " 亿"), (1e4, " 万"), (1, "")):
        if abs(x) >= size or size == 1:
            return (f"{x / size:.3g}" if abs(x / size) < 1000 else f"{x / size:.0f}") + unit


def value(metric, x):
    return number(x) + (f" {metric.unit}" if metric.unit and x is not None else "")


def percent(ratio):
    return f"{(ratio - 1) * 100:+.1f}%" if math.isfinite(ratio) else "从 0 变来"


def row(key, v):
    metric = judge.JUDGED[key[1]]
    change = percent(v.ratio) if v.ratio is not None else ""
    within = f"{percent(v.between[0])} ～ {percent(v.between[1])}" if v.between else ""
    return f"| {key[0]} | {metric.title} | {value(metric, v.then)} | {value(metric, v.now)} | {change} | {within} | {v.kind.value}{'：' + v.note if v.note else ''} |"


HEAD = ["| 场景 | 指标 | 旧版 | 新版 | 变化 | 大致范围 | 结论 |", "| --- | --- | --- | --- | --- | --- | --- |"]


def comparison(found):
    """{(场景, 指标): 结论} 写成的报告。"""
    changed = sorted((key for key, v in found.items() if v.kind in (Kind.SLOWER, Kind.FASTER)), key=lambda k: -abs(math.log(found[k].ratio or 1)))
    counts = {kind: sum(v.kind is kind for v in found.values()) for kind in Kind}
    lines = [f"判断了 {len(found)} 个指标：" + "，".join(f"{kind.value} {n}" for kind, n in counts.items() if n) + "。", ""]
    if changed:
        lines += ["## 变了的", "", *HEAD, *(row(key, found[key]) for key in changed), ""]
    lines += ["## 全部", "", "「大致范围」说明「看不出来」时最多可能变了多少；范围很宽，就是这台机器太忙，量不准。", "", *HEAD, *(row(key, found[key]) for key in sorted(found))]
    return "\n".join(lines) + "\n"


def smallest(first):
    """空对比才有：每个指标至少慢多少才报得出来。`first` 是 {(场景, 指标): (旧版的数, 新版的数)}，两边其实是同一个版本。"""
    strict = judge.strictness(len(first))
    lines = ["| 场景 | 指标 | 至少慢多少才报得出来 |", "| --- | --- | --- |"]
    for (name, key), sides in sorted(first.items()):
        if key in judge.JUDGED:
            least = judge.smallest(judge.JUDGED[key], [*sides[0], *sides[1]], strict)
            lines.append(f"| {name} | {judge.JUDGED[key].title} | {'翻倍也报不出来' if least is None else f'{least:.0%}'} |")
    return "\n".join(lines) + "\n"


def growth(sizes):
    """{规模: 花掉的} 从最后两种规模看，规模翻一倍花多少倍：2 是跟着长，4 是平方。"""
    known = sorted((n, x) for n, x in sizes.items() if x)
    if len(known) < 2:
        return None
    (a, x), (b, y) = known[-2:]
    return 2 ** (math.log(y / x) / math.log(b / a))


def sizes(measured):
    """每个小基准在几种规模下花多少，翻一倍花几倍。`measured` 是 {「名字/规模」: {指标: 数}}。"""
    of = {}
    for name, metrics in measured.items():
        what, _, size = name.rpartition("/")
        of.setdefault(what, {})[int(size)] = metrics
    lines = ["| 做什么 | 各规模的指令数 | 各规模的 CPU 时间 | 规模翻一倍，指令数是几倍 |", "| --- | --- | --- | --- |"]
    for what, by in of.items():
        counts = {n: m.get("instructions") or m.get("shown") for n, m in by.items()}
        grows = growth(counts)
        each = [" / ".join(number(counts[n]) for n in sorted(by)), " / ".join("没有" if m.get("cpuNs") is None else f"{number(m['cpuNs'] / 1e6)} ms" for _, m in sorted(by.items()))]
        lines.append(f"| {what}（{' / '.join(map(str, sorted(by)))}） | {each[0]} | {each[1]} | {'没有' if grows is None else f'{grows:.2f}'} |")
    return "\n".join(lines) + "\n"


# 小基准和哪个比才公平：滚动比空的列表，排版比同样的字一行一个 `Text`。
LEAST = {"chat.scroll": "list.floor", "sidebar.scroll": "list.floor", "diff.scroll": "list.floor", "document.scroll": "list.floor", "markdown.layout": "markdown.floor"}


def least(measured):
    """小基准离下限多远，都取最大的规模。没有量下限的不列。"""
    of = {}
    for name, metrics in measured.items():
        what, _, size = name.rpartition("/")
        of.setdefault(what, {})[int(size)] = metrics.get("instructions") or metrics.get("shown")
    most = {what: by[max(by)] for what, by in of.items()}
    rows = [f"| {what} | {number(most[what])} | {number(most[floor])}（{floor}） | {most[what] / most[floor]:.1f} |" for what, floor in LEAST.items() if most.get(what) and most.get(floor)]
    return "\n".join(["| 做什么 | 指令数 | 下限 | 是下限的几倍 |", "| --- | --- | --- | --- |", *rows]) + "\n" if rows else ""


def functions(then, now, unit="", most=12):
    """时间花在哪些 Janus 函数上（系统的算在叫它的那个函数上）。有旧版时差得最多的在前，没有时花得最多的在前。"""
    if then is None:
        rows = [f"| `{f}` | {number(x)}{unit} |" for f, x in sorted(now.items(), key=lambda p: -p[1])[:most]]
        return "\n".join(["| 函数 | 花掉的 |", "| --- | --- |", *rows]) + "\n"
    rows = [f"| `{f}` | {number(a)}{unit} | {number(b)}{unit} | {'+' if b >= a else '−'}{number(abs(b - a))}{unit} |" for f, a, b in stacks.difference(then, now, most)]
    return "\n".join(["| 函数 | 旧版 | 新版 | 差 |", "| --- | --- | --- | --- |", *rows]) + "\n"


def numbers(measured):
    """只量一个版本时：每个指标的中位数，和最小、最大。`measured` 是 {场景: {指标: [数]}}。"""
    lines = ["| 场景 | 指标 | 中位数 | 最小 ～ 最大 |", "| --- | --- | --- | --- |"]
    for name, metrics in measured.items():
        for key, x in metrics.items():
            metric = judge.JUDGED[key]
            lines.append(f"| {name} | {metric.title} | {value(metric, statistics.median(x) if x else None)} | {f'{number(min(x))} ～ {number(max(x))}' if x else ''} |")
    return "\n".join(lines) + "\n"


def floors(measured, floor_of):
    """离下限多远。滚动看每一步或每一帧，开关看主线程一共忙多久和最长卡住多久。`measured` 是 {场景: {指标: [数]}}，`floor_of` 是 {场景: 它的下限场景}。"""
    def middle(name, metric):
        return statistics.median(x) if (x := [v for v in measured.get(name, {}).get(metric, []) if v is not None]) else None
    lines = ["| 场景 | 看什么 | 花多少 | 占一帧（120Hz） | 下限 | 是下限的几倍 |", "| --- | --- | --- | --- | --- | --- |"]
    for name, floor in floor_of.items():
        for metric in [next((m for m in ("step", "work50") if middle(name, m) is not None), None)] if middle(name, "longest") is None else ["cpu", "longest"]:
            if metric is None:
                continue
            what, mine, least = judge.JUDGED[metric], middle(name, metric), middle(floor, metric)
            ms = mine / 1000 if what.unit == "µs" else mine
            lines.append(f"| {name} | {what.title} | {value(what, mine)} | {ms / FRAME_MS:.0%} | {value(what, least)} | {f'{mine / least:.1f}' if least else '没有'} |")
    return "\n".join(lines) + "\n"
