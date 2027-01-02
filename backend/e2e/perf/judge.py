"""两个版本量出来的数，哪里变慢、哪里变快，哪里看不出来。

机器忙闲不定，一次的数说明不了什么；指标一多，碰巧差开的也多。所以分两步：交替跑几轮，挑出可疑的；只给可疑的重新跑，用新跑的数下结论，
不和第一批混在一起。第二步要多严，由这份报告判断了多少个指标定：两个版本完全一样时，整份报告里出现任何一处误报的机会不超过 `FALSE_ALARM`。
两步中途都看一眼，已经清楚的不再跑。第一步里提前停的只会是「看不出来」；第二步看两次，每次只用一半的误报机会，所以停得早不会多出误报。
比的是名次，不是平均数：个别一轮被别的任务打断，或者数值分成两堆，都不会算成变化。
"""

# Mac 虚拟机里的 Python 是 3.9：写在字段后面的类型不求值。
from __future__ import annotations

import functools
import math
import random
import statistics
from dataclasses import dataclass
from enum import Enum

FALSE_ALARM = 0.01
# 第一步每个版本几轮，第二步再加几轮；跑到 `LOOK`、`SOON` 轮时先看一眼，没有迹象的、已经定了的到此为止。
LOOK, FIRST = 4, 6
SOON, AGAIN = 6, 10
# 试着加上多少，看哪一档开始总能报出来。
STEPS = (0.01, 0.02, 0.03, 0.05, 0.07, 0.1, 0.15, 0.2, 0.3, 0.5, 1)
# 第一步：36 对里最多几对可以和整体的方向相反，还算可疑。6 对，就是容得下一轮被别的任务打断。
LOOSE = 6
# 先看的那一眼：16 对里有这么多对以内和整体的方向相反，就还要再跑。
QUIET = 4


@dataclass(frozen=True)
class Metric:
    """一个指标：差别至少要到多少才值得说，比例和绝对值都要到。都是越小越好。"""
    title: str
    unit: str
    share: float
    least: float = 0
    # 可以真的是 0。别的读出 0 就是没读到：做了事不会一点也不花。
    zero: bool = False


# 写在这里的才下结论，其他的只列出来。
JUDGED = {
    # 同一份代码构建两次，得到的程序也会差 0.5%；经过窗口的，连没有 Janus 代码的空列表也差 1% 左右。
    "instructions": Metric("指令数", "", 0.01),
    "shown": Metric("指令数", "", 0.015),
    "cpuNs": Metric("CPU 时间", "ns", 0.03),
    "ready": Metric("到能用", "ms", 0.05, 30),
    "process": Metric("整个应用的 CPU", "ms", 0.03, 10),
    "idle": Metric("空闲时每秒的 CPU", "ms", 0.1, 1, zero=True),
    "cpu": Metric("主线程 CPU", "ms", 0.03, 1),
    "step": Metric("每步", "µs", 0.03, 10),
    "work50": Metric("每帧", "ms", 0.03, 0.1, zero=True),
    "work95": Metric("每帧 95%", "ms", 0.05, 0.3, zero=True),
    # 差不到一帧（120 Hz）的看不见，而且多半只是两件小事碰巧连着做。
    "longest": Metric("最长卡住", "ms", 0.05, 8, zero=True),
    "dwm": Metric("桌面合成", "ms", 0.05, 1, zero=True),
    "memory": Metric("内存", "MB", 0.02, 2),
}


class Kind(Enum):
    SLOWER = "变慢"
    FASTER = "变快"
    UNCLEAR = "看不出来"
    MISSING = "没有"


@dataclass(frozen=True)
class Verdict:
    kind: Kind
    then: float | None = None
    now: float | None = None
    # 新版是旧版的几倍，和它大致在哪个范围里。
    ratio: float | None = None
    between: tuple[float, float] | None = None
    note: str = ""


@functools.cache
def _ways(a, b, u):
    """a 个和 b 个数混在一起排，恰好有 u 对「前一组的比后一组的大」的排法有几种。"""
    if u < 0 or a < 0 or b < 0:
        return 0
    if a == 0 or b == 0:
        return int(u == 0)
    return _ways(a - 1, b, u - b) + _ways(a, b - 1, u)


@functools.cache
def chance(a, b, u):
    """两组其实一样时，相反的对数不超过 u 的机会（只看一个方向）。"""
    return sum(_ways(a, b, k) for k in range(u + 1)) / math.comb(a + b, a)


def against(low, high):
    """有几对不是 low 里的小。相等的也算在内：分不出大小，就不能当证据。"""
    return sum(x >= y for x in low for y in high)


def ratios(then, now):
    """每一对的新旧之比，从小到大。中间那个就是变化的大小，不受个别一轮影响。"""
    return sorted(y / x if x else (1.0 if y == x else math.inf) for x in then for y in now)


def between(then, now):
    """变化大致在哪个范围（约 95%）。"""
    all_ = ratios(then, now)
    k = 0
    while 2 * chance(len(then), len(now), k) <= 0.05 and k < len(all_) // 2:
        k += 1
    k = max(k - 1, 0)
    return all_[k], all_[-1 - k]


def matters(metric, then, now):
    ratio = statistics.median(ratios(then, now))
    return abs(ratio - 1) >= metric.share and abs(statistics.median(now) - statistics.median(then)) >= metric.least


def suspect(metric, then, now):
    """第一步：像是变慢（1）、变快（-1），还是没有迹象（0）。"""
    if not matters(metric, then, now):
        return 0
    if against(then, now) <= LOOSE:
        return 1
    return -1 if against(now, then) <= LOOSE else 0


def quiet(metric, first):
    """第一步看了 `LOOK` 轮，朝哪边都没有迹象。"""
    then, now = (read(metric, side) for side in first)
    return min(len(then), len(now)) < LOOK or not matters(metric, then, now) or min(against(then, now), against(now, then)) > QUIET


def suspected(metric, first):
    """要不要重跑。有一轮没读到的不重跑：它的结论是「没有」。"""
    then, now = (read(metric, side) for side in first)
    return min(len(then), len(now)) >= FIRST and suspect(metric, then, now) != 0


def strictness(judged):
    """第二步要多严：`judged` 个指标都过了第一步的机会先算进去，再把整份报告的误报压到 `FALSE_ALARM` 以内。"""
    first = 2 * chance(FIRST, FIRST, LOOSE)
    return min(0.05, FALSE_ALARM / (max(judged, 1) * first))


def confirmed(metric, way, again, strict):
    """第二步：新跑的这些里，也朝同一个方向变了（True）；没有再出现（False）；还要接着跑（None）。"""
    for rounds in (SOON, AGAIN):
        then, now = (read(metric, side[:rounds]) for side in again)
        if min(len(then), len(now)) < rounds:
            return None
        low, high = (then, now) if way > 0 else (now, then)
        other = against(low, high)
        same = (statistics.median(ratios(then, now)) > 1) == (way > 0) and matters(metric, then, now)
        if same and chance(len(low), len(high), other) <= strict / 2:
            return True
        # 有三分之一是反的，再跑也定不下来。
        if not same or other > len(low) * len(high) / 3:
            return False
    return False


def humps(values):
    """数值分成了两堆，中间空着：多半是量法有问题（比如正赶上脚本来问状态），不是同一件事的快慢。"""
    v = sorted(values)
    if len(v) < 6 or not v[0]:
        return False
    gap, at = max((y - x, i) for i, (x, y) in enumerate(zip(v, v[1:]), 1))
    low, high = v[:at], v[at:]
    return min(len(low), len(high)) >= 2 and gap > 0.1 * v[0] and gap > 2 * max(low[-1] - low[0], high[-1] - high[0])


def read(metric, side):
    """真的读到的那些。"""
    return [x for x in side if x is not None and (x or metric.zero)]


def verdict(metric, first, again, strict):
    """一个指标的结论。`first` 和 `again` 是（旧版的数，新版的数），没有重跑时 `again` 是 None。读不到的那一轮是 None，不是 0。"""
    (then, now), missing = (read(metric, side) for side in first), ""
    asked = max(LOOK, *map(len, first))
    for title, side in (("旧版", then), ("新版", now)):
        if len(side) < asked:
            missing += f"{title}只有 {len(side)} 轮；"
    if missing:
        return Verdict(Kind.MISSING, *(statistics.median(x) if x else None for x in (then, now)), note=missing.rstrip("；"))
    way, kind, notes = suspect(metric, then, now) if asked >= FIRST else 0, Kind.UNCLEAR, []
    if way and again:
        fresh = [read(metric, side) for side in again]
        sure = confirmed(metric, way, again, strict)
        if sure is None:
            notes.append("像是变了，重跑没跑完")
        elif sure:
            kind = Kind.SLOWER if way > 0 else Kind.FASTER
        else:
            notes.append("第一批像是变了，重跑没有再出现")
        # 第一批是因为差得远才挑出来的，变化的大小只按重跑的算。
        if sure is not None:
            then, now = fresh
    elif way:
        notes.append("像是变了，还没有重跑")
    if humps(then) or humps(now):
        notes.append("数值分成两堆，先查量法")
    return Verdict(kind, statistics.median(then), statistics.median(now), statistics.median(ratios(then, now)), between(then, now), "；".join(notes))


def smallest(metric, values, strict, tries=100):
    """至少慢多少才报得出来（100 次里 95 次）：`values` 是同一个版本量出来的数，从里面抽，给新版乘上去，照样走两步。翻倍也报不出来的是 None。"""
    values, dice = read(metric, values), random.Random(0)
    if len(values) < FIRST:
        return None

    def caught(more):
        then, now, then_again, now_again = (dice.choices(values, k=k) for k in (FIRST, FIRST, AGAIN, AGAIN))
        first, again = ((a, [x * (1 + more) for x in b]) for a, b in ((then, now), (then_again, now_again)))
        return not quiet(metric, tuple(side[:LOOK] for side in first)) and verdict(metric, first, again, strict).kind is Kind.SLOWER
    return next((more for more in STEPS if sum(caught(more) for _ in range(tries)) >= 0.95 * tries), None)
