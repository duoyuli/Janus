#!/usr/bin/env python3
"""性能比较怎样下结论：不构建、不启动产品。Run: `python3 -I backend/e2e/test_perf.py`."""

import os
import random
import statistics
import struct
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "perf"))
import compare  # noqa: E402
import inside  # noqa: E402
import judge  # noqa: E402
import report  # noqa: E402
import scenes  # noqa: E402
import stacks  # noqa: E402
import versions  # noqa: E402
from judge import Kind  # noqa: E402

CPU, COUNT, LONGEST = (judge.JUDGED[k] for k in ("cpu", "instructions", "longest"))
STRICT = judge.strictness(100)
# 第一批：完全不重叠。
LOW, HIGH = [100, 101, 102, 103, 104, 105], [120, 121, 122, 123, 124, 125]


def noisy(rng, middle, spread):
    return middle * rng.lognormvariate(0, spread)


def two_heaps(rng, low, high, often):
    """多数时候是一个数，有时是另一个：脚本正好来问状态的那一轮。"""
    return noisy(rng, high if rng.random() < often else low, 0.02)


class Machine:
    """一台忙闲不定的机器：`slower` 是 {(场景, 指标): 新版慢了几倍}，`measure` 的样子和真的一样。"""

    def __init__(self, seed, scenes=40, slower=None, heaps=False, missing=()):
        self.rng, self.slower, self.heaps, self.missing = random.Random(seed), slower or {}, heaps, missing
        self.names = {f"场景{n}" for n in range(scenes)}
        self.heat, self.runs = 1.0, []

    def measure(self, version, names):
        self.runs.append((version, frozenset(names)))
        # 越跑越热，后面的都慢一点。
        self.heat *= 1.004
        got = {}
        for name in sorted(names):
            if (version, name) in self.missing:
                continue
            one = {"cpu": noisy(self.rng, 200, 0.06) * self.heat, "work50": noisy(self.rng, 4, 0.04) * self.heat,
                   "longest": two_heaps(self.rng, 40, 90, 0.4) if self.heaps else noisy(self.rng, 50, 0.1)}
            got[name] = {k: v * (self.slower.get((name, k), 1) if version == compare.NOW else 1) for k, v in one.items()}
        return got

    def compare(self):
        return compare.compare(self.measure, self.names)[0]


def changed(found):
    return {key: v.kind for key, v in found.items() if v.kind in (Kind.SLOWER, Kind.FASTER)}


class WholeReportTest(unittest.TestCase):
    def test_the_same_version_twice_gives_a_report_without_a_word(self):
        # 300 份报告，每份 120 个指标。一处误报，那份报告就算错。
        wrong = sum(bool(changed(Machine(seed, heaps=seed % 2 == 0).compare())) for seed in range(300))
        self.assertLessEqual(wrong, 6, "每份报告出现误报的机会不超过 1%，留些余量")

    def test_without_a_second_look_most_reports_would_cry_wolf(self):
        # 反例：第一步单独下结论会怎样。它说明第二步不是多余的。
        wrong = 0
        for seed in range(40):
            m = Machine(seed)
            first = compare.rounds(m.measure, m.names, judge.FIRST)
            wrong += any(judge.suspected(judge.JUDGED[key[1]], sides) for key, sides in first.items())
        self.assertGreater(wrong, 20)

    def test_what_got_slower_is_named_and_nothing_else(self):
        slow = ("场景7", "cpu")
        found = [changed(Machine(seed, slower={slow: 1.25}).compare()) for seed in range(30)]
        self.assertGreaterEqual(sum(f == {slow: Kind.SLOWER} for f in found), 27)

    def test_what_got_faster_is_told_as_faster(self):
        key = ("场景3", "work50")
        found = [changed(Machine(seed, slower={key: 0.8}).compare()) for seed in range(30)]
        self.assertGreaterEqual(sum(f == {key: Kind.FASTER} for f in found), 27)

    def test_only_the_suspects_run_again_and_the_versions_take_turns(self):
        m = Machine(1, slower={("场景7", "cpu"): 1.5})
        m.compare()
        first, more, again = m.runs[:2 * judge.LOOK], m.runs[2 * judge.LOOK:2 * judge.FIRST], m.runs[2 * judge.FIRST:]
        self.assertEqual([v for v, _ in first[:4]], ["then", "now", "now", "then"])
        self.assertTrue(all(len(names) == 40 for _, names in first))
        self.assertTrue(all("场景7" in names and len(names) < 35 for _, names in more))
        self.assertTrue(all("场景7" in names and len(names) < 20 for _, names in again[:2 * judge.SOON]))

    def test_what_is_clear_halfway_is_not_run_to_the_end(self):
        slow = Machine(1, scenes=1, slower={("场景0", "cpu"): 1.5, ("场景0", "work50"): 1.5, ("场景0", "longest"): 2})
        self.assertEqual(set(changed(slow.compare()).values()), {Kind.SLOWER})
        self.assertEqual(len(slow.runs), 2 * (judge.FIRST + judge.SOON))
        same = [Machine(seed, scenes=1) for seed in range(60)]
        for m in same:
            m.compare()
        self.assertGreater(sum(len(m.runs) == 2 * judge.LOOK for m in same), 12)

    def test_a_scene_that_fails_later_is_missing(self):
        m = Machine(1, scenes=1, slower={("场景0", "cpu"): 1.5})
        whole, m.measure = m.measure, lambda version, names: whole(version, names) if len(m.runs) < 2 * judge.LOOK else m.runs.append((version, names)) or {}
        self.assertEqual(m.compare()["场景0", "cpu"].kind, Kind.MISSING)

    def test_a_scene_one_version_has_not_is_missing_and_not_zero(self):
        found = Machine(1, missing={("then", "场景2")}).compare()
        v = found["场景2", "cpu"]
        self.assertEqual((v.kind, v.then, v.ratio), (Kind.MISSING, None, None))
        self.assertIsNotNone(v.now)


class VerdictTest(unittest.TestCase):
    def verdict(self, metric, then, now, again=None):
        return judge.verdict(metric, (then, now), again, STRICT)

    def test_all_apart_by_chance_is_not_enough(self):
        # 第一批完全不重叠，重跑的混在一起。
        fresh = [200 + n for n in range(10)], [200.5 + n for n in range(10)]
        v = self.verdict(CPU, LOW, HIGH, fresh)
        self.assertEqual(v.kind, Kind.UNCLEAR)
        self.assertIn("没有再出现", v.note)
        self.assertAlmostEqual(v.ratio, 1, delta=0.01, msg="变化的大小按重跑的算")

    def test_the_other_way_the_second_time_is_no_change(self):
        low, high = [100 + n for n in range(10)], [150 + n for n in range(10)]
        self.assertEqual(self.verdict(CPU, LOW, HIGH, (high, low)).kind, Kind.UNCLEAR)

    def test_a_round_another_task_broke_into_does_not_hide_a_change(self):
        then, now = [100, 101, 99, 100, 102, 250], [130, 131, 129, 130, 132, 133]
        fresh = [100 + n / 10 for n in range(9)] + [300], [130 + n / 10 for n in range(10)]
        v = self.verdict(CPU, then, now, fresh)
        self.assertEqual(v.kind, Kind.SLOWER)
        self.assertAlmostEqual(v.ratio, 1.3, delta=0.02)

    def test_overlapping_is_unclear_and_says_within_what(self):
        v = self.verdict(CPU, [100, 110, 120, 130, 140, 150], [105, 115, 125, 135, 145, 155])
        self.assertEqual(v.kind, Kind.UNCLEAR)
        self.assertLess(v.between[0], 1)
        self.assertGreater(v.between[1], 1)

    def test_two_heaps_in_other_shares_are_no_change(self):
        # 中位数从 40 跳到 90，其实只是碰上慢的那一堆多了两次。
        v = self.verdict(LONGEST, [40, 41, 40, 41, 90, 91], [41, 40, 90, 91, 92, 90])
        self.assertEqual(v.kind, Kind.UNCLEAR)
        again = [40, 41, 42, 40, 41, 42, 90, 91, 92, 93]
        self.assertTrue(judge.humps(again))
        self.assertIn("两堆", self.verdict(LONGEST, [40, 41, 40, 41, 40, 41], [90, 91, 90, 91, 90, 91], (again, again)).note)

    def test_one_heap_is_not_two(self):
        rng = random.Random(1)
        self.assertLess(sum(judge.humps([noisy(rng, 50, 0.08) for _ in range(10)]) for _ in range(500)), 25)

    def test_apart_but_too_little_to_matter(self):
        then, now = [1_000_000 + n for n in range(6)], [1_003_000 + n for n in range(6)]
        self.assertEqual(self.verdict(COUNT, then, now).kind, Kind.UNCLEAR, "0.3% 的指令数")
        self.assertFalse(judge.suspected(CPU, ([2.0, 2.1] * 3, [2.6, 2.7] * 3)), "0.6 毫秒，比例再大也感觉不到")

    def test_a_counter_that_reads_nothing_is_missing(self):
        for broken in ([0] * 6, [None] * 6, [1000, 1000, None, 1000, 1000, 1000], []):
            v = self.verdict(COUNT, [1000] * 6, broken)
            self.assertEqual(v.kind, Kind.MISSING, broken)
            self.assertIn("新版", v.note)
        self.assertEqual(self.verdict(COUNT, [0] * 6, [0] * 6).kind, Kind.MISSING, "两边都读不到，不是「没有变化」")

    def test_a_suspect_not_run_again_is_not_a_finding(self):
        v = self.verdict(CPU, LOW, HIGH)
        self.assertEqual((v.kind, v.note), (Kind.UNCLEAR, "像是变了，还没有重跑"))
        v = self.verdict(CPU, LOW, HIGH, ([100] * 3, [120] * 10))
        self.assertEqual((v.kind, v.note), (Kind.UNCLEAR, "像是变了，重跑没跑完"))

    def test_time_is_not_judged_where_instructions_are_counted(self):
        side = [1000.0] * 5
        both = {("a", "instructions"): (side, side), ("a", "cpuNs"): (side, side), ("b", "instructions"): ([None] * 5, [None] * 5), ("b", "cpuNs"): (side, side), ("a", "cycles"): (side, side)}
        self.assertEqual(set(compare.judged(both)), {("a", "instructions"), ("b", "instructions"), ("b", "cpuNs")})


class ChanceTest(unittest.TestCase):
    def test_it_is_what_counting_every_order_gives(self):
        import itertools
        for a, b, u in ((3, 3, 1), (4, 5, 3), (5, 5, 2)):
            ways = [sum(x > y for x in low for y in range(a + b) if y not in low) for low in itertools.combinations(range(a + b), a)]
            self.assertAlmostEqual(judge.chance(a, b, u), sum(w <= u for w in ways) / len(ways))

    def test_more_metrics_make_the_second_look_stricter(self):
        self.assertLess(judge.strictness(200), judge.strictness(20))

    def test_the_range_holds_the_truth(self):
        rng, held = random.Random(5), 0
        for _ in range(400):
            then, now = [noisy(rng, 100, 0.1) for _ in range(6)], [noisy(rng, 110, 0.1) for _ in range(6)]
            low, high = judge.between(then, now)
            held += low <= 1.1 <= high
        self.assertGreaterEqual(held, 372, "95%，留些余量")
        self.assertGreater(statistics.median(judge.ratios([1], [2])), 1)


# 照 `sample` 写的，只留几行。
SAMPLE = """Call graph:
    100 Thread_303149352   DispatchQueue_1: com.apple.main-thread  (serial)
      100 start  (in dyld) + 6652  [0x190e98f90]
        90 DiffBlock.body.getter  (in Janus) + 44  [0x10194357c]
        + 60 CTLineCreate  (in CoreText) + 92  [0x1019d4bd0]
        + ! 20 memcmp  (in libsystem_platform.dylib) + 236,60,...  [0x1017d4980,0x1017d48d0,...]
        + 10 _RNvNtCs1a2b_10janus_view4fold5event  (in janus) + 8  [0x1]
        10 mach_msg2_trap  (in libsystem_kernel.dylib) + 8  [0x2]
    100 Thread_303149353: worker
      100 elsewhere  (in Janus) + 1  [0x3]

Total number in stack (recursive counted multiple, when >=5):
        9       _tlv_get_addr  (in libdyld.dylib) + 0  [0x190e47b08]
"""


def trace(*, named=True):
    """一份最小的 `.nettrace`：界面线程 7 采到三次（两次在 Janus 的函数里，一次闲着），别的线程一次。"""
    word = lambda s: s.encode("utf-16-le") + b"\0\0"  # noqa: E731
    data = bytearray(b"Nettrace" + struct.pack("<i", 20) + b"!FastSerialization.1")

    def begin(kind):
        data.extend(b"\5\5\1" + struct.pack("<iii", 4, 4, len(kind)) + kind + b"\6")

    def block(kind, body):
        begin(kind)
        data.extend(struct.pack("<i", len(body)))
        data.extend(b"\0" * (-len(data) % 4) + body + b"\6")

    def event(id_, payload, thread=0, stack=0):
        size = len(payload)
        return bytes([1 | 4 | 8 | 128, id_, thread, stack, 0, size & 127 | 128, size >> 7]) + payload
    head = struct.pack("<hh", 4, 1)
    begin(b"Trace")
    data.extend(bytes(48) + b"\6")
    runtime = "Microsoft-Windows-DotNETRuntime"
    block(b"MetadataBlock", head + event(0, struct.pack("<i", 1) + word("Microsoft-DotNETCore-SampleProfiler") + struct.pack("<i", 0)) + event(0, struct.pack("<i", 2) + word(runtime) + struct.pack("<i", 143)))
    methods = [(0x1000, "Microsoft.UI.Xaml.Application", "Start"), (0x2000, "Janus.Review.DiffPane", "Fill"), (0x3000, "System.String", "Concat"), (0x4000, "Janus.Program", "Main")]
    loads = b"".join(event(2, struct.pack("<QQQIII", 0, 0, at, 0x100, 0, 0) + word(space) + word(name) + word("")) for at, space, name in methods)
    ips = [(0x3010, 0x2010, 0x1010, 0x4010), (0x1010, 0x4010), (0x9999,)]
    block(b"StackBlock", struct.pack("<ii", 1, len(ips)) + b"".join(struct.pack(f"<i{len(s)}Q", 8 * len(s), *s) for s in ips))
    sampled = b"".join(event(1, struct.pack("<i", 1), thread, stack) for thread, stack in ((7, 1), (7, 1), (7, 2), (9, 3)))
    block(b"EventBlock", head + (loads if named else b"") + sampled)
    return bytes(data)


class SmallestTest(unittest.TestCase):
    def test_a_steadier_number_shows_a_smaller_change(self):
        cpu, strict = judge.JUDGED["cpu"], judge.strictness(40)
        steady, wild = judge.smallest(cpu, [100, 100.5, 101, 99.5, 100.2, 99.8], strict), judge.smallest(cpu, [80, 90, 100, 110, 120, 130], strict)
        self.assertLessEqual(steady, 0.05)
        self.assertTrue(wild is None or wild > steady)
        # 门槛以下的永远不报，再稳也一样。
        self.assertGreater(judge.smallest(cpu, [100] * 6, strict), 0.02)

    def test_too_few_rounds_say_nothing(self):
        self.assertIsNone(judge.smallest(judge.JUDGED["cpu"], [100, None, 100], 0.01))


class StacksTest(unittest.TestCase):
    def test_a_sample_of_the_mac_is_read_by_what_was_running_and_by_our_code(self):
        got = stacks.sample(SAMPLE)
        self.assertEqual(sum(n for n, _ in got), 100, "每一份只算一次，别的线程不算")
        self.assertEqual(stacks.spent(got, ours=False), {"CTLineCreate": 40, "memcmp": 20, "DiffBlock.body.getter": 20, "janus_view::fold::event": 10, "mach_msg2_trap": 10})
        self.assertEqual(stacks.spent(got, cost=1000), {"DiffBlock.body.getter": 800, "janus_view::fold::event": 100})

    def test_dot_net_trace_gives_the_window_threads_functions(self):
        got = stacks.nettrace(trace())
        self.assertEqual(sum(n for n, _ in got), 3)
        self.assertEqual(stacks.spent(got), {"Janus.Review.DiffPane.Fill": 2}, "闲着的那次不算在 Janus 头上")
        self.assertEqual(stacks.spent(got, ours=False), {"System.String.Concat": 2, "Microsoft.UI.Xaml.Application.Start": 1})

    def test_a_trace_cut_off_as_the_app_was_ended_is_read_as_far_as_it_goes(self):
        whole = trace()
        self.assertEqual(stacks.nettrace(whole + b"\5\5\1" + struct.pack("<iii", 2, 2, 10) + b"EventBlock\6" + struct.pack("<i", 5000) + bytes(40)), stacks.nettrace(whole))

    def test_a_trace_without_names_is_refused(self):
        # 只有地址的栈说明不了是哪段代码。
        with self.assertRaisesRegex(ValueError, "函数名"):
            stacks.nettrace(trace(named=False))

    def test_the_measuring_and_the_wrappers_are_nobodys_work_and_the_systems_is_named(self):
        whose = lambda *names: stacks.whose([stacks.Frame(n.lstrip("-"), not n.startswith("-")) for n in names])  # noqa: E731
        self.assertEqual(whose("main", "DiffList.init(_:)", "specialized __RawDictionaryStorage.find<A>(_:)", "DYLD-STUB$$swift_retain"), "DiffList.init(_:)")
        self.assertEqual(whose("main", "-AG::Graph::update", "-LazyStack.place", "-memcmp"), "系统：算大小和位置")
        self.assertEqual(whose("main", "-__CFRunLoopRun"), "系统：分发刷新和事件")
        # 小基准自己那一层和 `main` 一样，看系统在做什么；等别的进程时不算在跑。
        case = "closure #1 in closure #2 in variable initialization expression of markdownCases"
        self.assertEqual(whose("main", "specialized static Bench.main()", case, "-NSHostingView.layout()", "-XTCopyPropertiesForFont", "-CTLineCreate"), "系统：找字体")
        self.assertEqual(whose("main", case, "MDTableLayout.makeCache(subviews:)", "-CTLineCreate"), "MDTableLayout.makeCache(subviews:)")
        # 驱动写状态、数每一帧都不算；它打开页面引起的活要算。
        self.assertIsNone(whose("main", "closure #1 in Snapshots.write()", "JSON.data(pretty:)", "-memcpy"))
        self.assertIsNone(whose("main", "thunk for @escaping (CFRunLoopObserverRef?) -> ()", "specialized static MainActor.assumeIsolated<A>(_:)"))
        self.assertEqual(whose("main", "Snapshots.run(_:)", "RecordModel.panel.setter"), "RecordModel.panel.setter")
        self.assertEqual(whose("main", "Api.send(_:)", "JSON.data(pretty:)"), "JSON.data(pretty:)")

    def test_the_difference_points_at_what_was_added(self):
        # 新版整段工作多花了两成，全在一个函数里：别的函数份数变少，花掉的没变。
        ours = lambda *parts: [(n, (stacks.Frame(f, True),)) for f, n in parts]  # noqa: E731
        then, now = stacks.spent(ours(("a", 60), ("b", 40)), cost=100), stacks.spent(ours(("a", 50), ("b", 33), ("slow", 17)), cost=120)
        self.assertEqual(stacks.difference(then, now)[0][0], "slow")


class ReportTest(unittest.TestCase):
    def test_what_changed_comes_first_and_missing_is_a_word(self):
        found = Machine(3, slower={("场景7", "cpu"): 1.5}, missing={("now", "场景2")}).compare()
        said = report.comparison(found)
        changed, _, all_ = said.partition("## 全部")
        self.assertIn("| 场景7 | 主线程 CPU |", changed)
        self.assertNotIn("场景2 ", changed)
        line = next(x for x in all_.splitlines() if x.startswith("| 场景2 | 主线程 CPU |"))
        self.assertIn("| 没有 |", line)
        self.assertNotIn("| 0", line)

    def test_an_empty_comparison_has_nothing_that_changed(self):
        self.assertNotIn("变了的", report.comparison(Machine(4).compare()))

    def test_growth_tells_a_square_from_a_line(self):
        self.assertAlmostEqual(report.growth({1000: 10, 2000: 20, 4000: 40}), 2)
        self.assertAlmostEqual(report.growth({1000: 10, 2000: 40}), 4)
        self.assertIsNone(report.growth({1000: 10, 2000: None}))

    def test_a_small_benchmark_is_set_against_its_floor_at_the_largest_size(self):
        said = report.least({"markdown.layout/1": {"shown": 50}, "markdown.layout/16": {"shown": 900}, "markdown.floor/16": {"shown": 100}, "chat.scroll/60": {"shown": 5}})
        self.assertIn("| 9.0 |", said)
        self.assertNotIn("chat.scroll", said)
        self.assertEqual(report.least({"view.decode/25": {"instructions": 5}}), "")

    def test_a_floor_not_measured_is_not_a_ratio(self):
        measured = {"面板": {"work50": [6.9, 7.1, 7.0]}, "对话": {"work50": [2.0]}, "空列表": {"work50": [3.5]}, "空视图": {"work50": [None]}}
        said = report.floors(measured, {"面板": "空列表", "对话": "空视图"})
        self.assertIn("| 面板 | 每帧 | 7 ms | 84% | 3.5 ms | 2.0 |", said)
        self.assertIn("| 对话 | 每帧 | 2 ms | 24% | 没有 | 没有 |", said)


class LaidTest(unittest.TestCase):
    """测量代码只在要量的那份源码里。"""

    def test_what_a_person_installs_has_no_way_to_measure(self):
        sources = versions.git("grep", "-lE", r'JANUS_E2E_SMOOTH|case "smooth"|JanusBench|timeStart|TimeStart\(', "--", f"{versions.MAC}/Sources", f"{versions.MAC}/Package.swift", f"{versions.WINDOWS}/src", ok=(0, 1))
        self.assertEqual(sources, "")

    def test_the_hooks_find_their_place_in_todays_drivers(self):
        for overlay, driver in ((versions.mac_app(), f"{versions.MAC}/Sources/JanusDriver/Snapshots.swift"), (versions.windows_app(), f"{versions.WINDOWS}/src/Janus.Driver/Snapshots.cs")):
            commit = versions.laid(None, overlay)
            self.assertIn('case "smooth": await', versions.git("show", f"{commit}:{driver}"))
            for path in overlay.files:
                self.assertTrue(versions.git("show", f"{commit}:{path}"))

    def test_a_hook_without_its_place_is_said_not_left_out(self):
        nowhere = versions.Overlay(edits={"justfile": [(r"no such line anywhere \d{9}", "", 1)]})
        with self.assertRaises(versions.Failure):
            versions.laid(None, nowhere)

    def test_groups_that_do_not_compile_are_left_out_together(self):
        whole, without = versions.mac_bench(), versions.mac_bench({"Diff"})
        self.assertIn("diffCases", "".join(whole.texts.values()))
        self.assertNotIn("diffCases", "".join(without.texts.values()))
        self.assertFalse([p for p in without.files if "Diff" in p or p.endswith("Measured.swift")])

    def test_laying_changes_nothing_here(self):
        before = versions.git("status", "--porcelain"), versions.git("rev-parse", "HEAD")
        versions.laid(None, versions.windows_app())
        self.assertEqual(before, (versions.git("status", "--porcelain"), versions.git("rev-parse", "HEAD")))


class LetGoTest(unittest.TestCase):
    def test_a_comparison_let_go_of_goes_on_where_it_was(self):
        def sides(machine):
            def side(version):
                one = inside.Side.__new__(inside.Side)
                one.version, one.failed, one.seen = version, {}, {}
                one.ask = lambda do, names: {"metrics": machine.measure(version, names), "seen": {n: {"said": 1} for n in names}}
                return one
            return {v: side(v) for v in (compare.THEN, compare.NOW)}
        slower = {("场景7", "cpu"): 1.5}
        whole = Machine(1, slower=slower)
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(inside, "say"):
            want = compare.compare(inside.Rounds(sides(whole), tmp).measure, whole.names)
            # 每量五轮就有人来等。
            m, turns, before, seen = Machine(1, slower=slower), 0, None, {}
            while True:
                turns += 1
                out = os.path.join(tmp, str(turns))
                os.makedirs(out)
                had, here = len(m.runs), sides(m)
                rounds = inside.Rounds(here, out, before)

                def measure(version, names, had=had, out=out, rounds=rounds):
                    if len(m.runs) == had + 5:
                        open(os.path.join(out, inside.Rounds.ASKED), "w").close()
                    return rounds.measure(version, names)
                try:
                    got = compare.compare(measure, m.names)
                    break
                except inside.LetGo:
                    before = os.path.join(out, inside.Rounds.FILE)
                    self.assertEqual(len(m.runs), had + 5)
            self.assertGreater(turns, 2)
            self.assertEqual(got, want)
            self.assertEqual(len(m.runs), len(whole.runs), "没有一轮量了两遍")
            self.assertEqual(len(here[compare.NOW].seen["场景7"]), len([v for v, names in whole.runs if v == compare.NOW and "场景7" in names]))

    def test_a_turn_gets_something_done_even_when_others_wait_all_along(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(inside, "say"):
            asked = []
            side = mock.Mock(ask=lambda **what: asked.append(what) or {}, took=lambda got: got)
            before = None
            for turn in range(3):
                out = os.path.join(tmp, str(turn))
                os.makedirs(out)
                open(os.path.join(out, inside.Rounds.ASKED), "w").close()
                rounds = inside.Rounds({compare.NOW: side}, out, before)
                with self.assertRaises(inside.LetGo):
                    for n in range(5):
                        rounds.measure(compare.NOW, {f"场景{n}"})
                before = os.path.join(out, inside.Rounds.FILE)
                self.assertEqual(len(asked), turn + 1)


class SceneTest(unittest.TestCase):
    def test_scenes_have_names_of_their_own(self):
        names = [n for s in scenes.scenes() for n in s.names]
        self.assertEqual(len(names), len(set(names)))

    def test_every_way_to_measure_is_judged_by_something(self):
        for scene in scenes.scenes():
            for how in filter(None, (scene.how, scene.back)):
                metrics = scenes.kept(how, {})
                self.assertTrue(metrics, scene.name)
                self.assertLessEqual(set(metrics), set(judge.JUDGED), scene.name)

    def test_what_was_not_told_is_missing_not_zero(self):
        self.assertIsNone(scenes.kept("do page changes", {"cpu": 1.0})["longest"])

    def test_every_floor_is_measured_with_what_stands_on_it(self):
        names, need, floors = inside.chosen(["改动-打开"], False)
        self.assertEqual((names, need, floors), (["改动-打开"], ["team", "long_chat"], ["空面板-打开"]))

    def test_a_floor_is_compared_only_when_asked_for(self):
        for only, every in (([], False), ([], True)):
            names, _, floors = inside.chosen(only, every)
            self.assertFalse([n for n in names if n.startswith("空面板")])
            self.assertIn("空面板-打开", floors)
        self.assertIn("空面板-打开", inside.chosen(["空面板"], False)[0])

    def test_a_word_takes_the_rarer_scenes_only_when_asked_or_when_it_names_no_other(self):
        rare = "改动-铺满"
        self.assertNotIn(rare, inside.chosen(["改动"], False)[0])
        if sys.platform == "darwin":
            self.assertIn(rare, inside.chosen(["改动"], True)[0])
            self.assertIn(rare, inside.chosen(["铺满"], False)[0])

    def test_there_is_always_an_agent_for_the_app_to_start_with(self):
        self.assertIn("team", inside.chosen(["管家设置"], False)[1])
        self.assertIn("team", inside.chosen(["内存"], False)[1])


class Taken:
    """A processor taken from us by so much in each of the measures that follow."""

    def __init__(self, *robbed):
        self.left = list(robbed)

    def robbed(self, began, ended):
        return self.left.pop(0)


class CalmTest(unittest.TestCase):
    def side(self, *robbed):
        side = scenes.Side.__new__(scenes.Side)
        side.meter = Taken(*robbed)
        return side

    def test_a_disturbed_measure_is_taken_again_and_the_calmest_kept(self):
        for robbed, want in (((0.0,), 1), ((0.9, 0.0), 2), ((0.9, 0.5), 2), ((0.9, None), 1)):
            with self.subTest(robbed=robbed), mock.patch.object(scenes, "CALM", 0.1):
                side, took = self.side(*robbed), iter(range(1, 9))
                got = side.calm(lambda took=took: ({"打字": {"cpu": next(took)}}, 0))
                self.assertEqual(got, {"打字": {"cpu": want, "robbed": robbed[want - 1]}})
                self.assertEqual(side.meter.left, [])

    def test_a_measure_too_short_to_tell_is_kept(self):
        self.assertEqual(self.side(None).calm(lambda: ({"内存": {"memory": 1}}, 0)), {"内存": {"memory": 1, "robbed": None}})

    def test_the_meter_and_who_asks_it_go_by_the_same_clock(self):
        with tempfile.TemporaryDirectory() as tmp:
            began, meter = time.time(), scenes.Meter(os.path.join(tmp, "meter"))
            try:
                while not os.path.getsize(meter.at):
                    time.sleep(0.01)
                with open(meter.at) as f:
                    first = float(f.readline().split()[0])
                self.assertTrue(began - 1 <= first <= time.time())
            finally:
                meter.close()

    def test_what_was_taken_is_told_from_the_same_sum_taking_longer(self):
        with tempfile.TemporaryDirectory() as tmp:
            meter = scenes.Meter.__new__(scenes.Meter)
            meter.at = os.path.join(tmp, "meter")
            with open(meter.at, "w") as f:
                f.writelines(f"{n / 100} {0.002 if 100 <= n < 200 else 0.001}\n" for n in range(400))
                f.write("4.0 0.0")
            self.assertAlmostEqual(meter.robbed(0, 0.99), 0)
            self.assertAlmostEqual(meter.robbed(1, 1.99), 0.5)
            self.assertIsNone(meter.robbed(50, 60))


if __name__ == "__main__":
    unittest.main()
