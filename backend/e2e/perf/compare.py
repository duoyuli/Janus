"""两个版本交替着量，判断每个场景的每个指标。怎样构建、怎样量由 `measure` 管。"""

import concurrent.futures
import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path[:0] = [str(Path(__file__).resolve().parent)]

import judge  # noqa: E402

THEN, NOW = "then", "now"


def rounds(measure, names, count, began=0, at_once=1):
    """{(场景, 指标): (旧版的数, 新版的数)}。先后轮换：机器越跑越热，不能总让同一个版本先跑。`at_once` 是同时跑几轮，只给不受影响的指标用。"""
    names = set(names)

    def one(n):
        return {version: measure(version, names) for version in ((THEN, NOW) if n % 2 == 0 else (NOW, THEN))}
    with concurrent.futures.ThreadPoolExecutor(at_once) as pool:
        every = list(pool.map(one, range(began, began + count)))
    keys = {(name, metric) for got in every for side in got.values() for name, metrics in side.items() for metric in metrics}
    return {(name, metric): tuple([got[v].get(name, {}).get(metric) for got in every] for v in (THEN, NOW)) for name, metric in keys}


def extend(numbers, names, count, more):
    """`names` 又跑了 `count` 轮，接在原来的后面。这几轮里一次也没量到的，写成没读到。"""
    for key in {*(key for key in numbers if key[0] in names), *more}:
        before, after = numbers.get(key, ([], [])), more.get(key, ([None] * count, [None] * count))
        numbers[key] = tuple(a + b for a, b in zip(before, after))


def judged(numbers):
    """要下结论的那些。有指令数就不看 CPU 时间：同一件事，它受别的任务影响大得多。"""
    counted = {name for (name, metric), sides in numbers.items() if metric in ("instructions", "shown") and all(any(x is not None for x in side) for side in sides)}
    return [key for key in numbers if key[1] in judge.JUDGED and not (key[1] == "cpuNs" and key[0] in counted)]


def compare(measure, names, say=lambda text: None, at_once=1):
    """`measure(版本, 场景名的集合)` 量一轮，返回 {场景: {指标: 数或 None}}，量不了的场景不在里面。

    返回 (每个指标的结论, 第一批的数, 重跑的数)。
    """
    first = rounds(measure, names, judge.LOOK, at_once=at_once)
    asked = judged(first)
    strict = judge.strictness(len(asked))
    # 一个场景里有一个指标还有迹象，就再跑：几个指标是一起量出来的。
    left = {key[0] for key in asked if not judge.quiet(judge.JUDGED[key[1]], first[key])}
    if left:
        extend(first, left, judge.FIRST - judge.LOOK, rounds(measure, left, judge.FIRST - judge.LOOK, judge.LOOK, at_once))
    odd = {key for key in asked if key[0] in left and judge.suspected(judge.JUDGED[key[1]], first[key])}
    again, left, done = {}, set(odd), 0
    for count in (judge.SOON, judge.AGAIN):
        if not left:
            break
        names = {name for name, _ in left}
        say(f"可疑的 {len(left)} 项，{'再' if done else ''}重跑 {count - done} 轮：{'、'.join(sorted(names))}")
        extend(again, names, count - done, rounds(measure, names, count - done, judge.FIRST + done, at_once))
        done = count
        left = {key for key in left if judge.confirmed(judge.JUDGED[key[1]], judge.suspect(judge.JUDGED[key[1]], *(judge.read(judge.JUDGED[key[1]], side) for side in first[key])), again[key], strict) is None}
    found = {key: judge.verdict(judge.JUDGED[key[1]], first[key], again.get(key) if key in odd else None, strict) for key in asked}
    return found, first, again
