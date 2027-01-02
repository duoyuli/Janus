"""把量出来的写成一份报告：先写变了的，再写全部，最后写离下限多远。"""

import math
import statistics

import judge
from judge import Kind

# 一帧最多这么久：屏幕每秒刷新 120 次。
FRAME_MS = 1000 / 120


def number(x):
    """三位有效数字，大的写成万、亿。"""
    if x is None:
        return "没有"
    for size, unit in ((1e8, " 亿"), (1e4, " 万")):
        if abs(x) >= size:
            return f"{x / size:.3g}{unit}"
    return f"{x:.3g}" if abs(x) < 1000 else f"{x:.0f}"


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


def growth(sizes):
    """{规模: 花掉的} 从最后两种规模看，规模翻一倍花多少倍：2 是跟着长，4 是平方。"""
    known = sorted((n, x) for n, x in sizes.items() if x)
    if len(known) < 2:
        return None
    (a, x), (b, y) = known[-2:]
    return 2 ** (math.log(y / x) / math.log(b / a))


def floors(measured, floor_of):
    """离下限多远。`measured` 是 {场景: {指标: [数]}}，`floor_of` 是 {场景: 它的下限场景}。"""
    lines = ["| 场景 | 每帧 | 占一帧（120Hz） | 下限 | 是下限的几倍 |", "| --- | --- | --- | --- | --- |"]
    for name, metrics in measured.items():
        mine, least = (statistics.median(x) if (x := [v for v in (of or {}).get("work50", []) if v is not None]) else None for of in (metrics, measured.get(floor_of.get(name))))
        if name not in floor_of or mine is None:
            continue
        lines.append(f"| {name} | {number(mine)} ms | {mine / FRAME_MS:.0%} | {'没有' if least is None else f'{number(least)} ms'} | {f'{mine / least:.1f}' if least else '没有'} |")
    return "\n".join(lines) + "\n"
