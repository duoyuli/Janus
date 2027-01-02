"""时间花在哪段代码：读采样得到的调用栈，两个版本一比，差在哪个函数。

Mac 的由系统自带的 `sample` 采。Windows 的由 .NET 自己采（环境变量 `WINDOWS`），不装别的工具；XAML 自己的原生代码没有名字，算在调用它的那个
Janus 函数上。两种都读成 [(份数, 从外到内的函数)]。
"""

import bisect
import collections
import re
import struct
from typing import NamedTuple

# 函数的名字在它编译时写下，只在最高级别（5）写；事件种类只开加载（0x8）、JIT（0x10）和预编译（0x20），别的会拖慢应用。
WINDOWS = {"DOTNET_EnableEventPipe": "1", "DOTNET_EventPipeOutputStreaming": "1", "DOTNET_EventPipeCircularMB": "256",
           "DOTNET_EventPipeConfig": "Microsoft-DotNETCore-SampleProfiler:0x0:5,Microsoft-Windows-DotNETRuntime:0x38:5"}


class Frame(NamedTuple):
    name: str
    # 是 Janus 自己的代码。
    ours: bool


# ---- Mac ----

# Janus 自己的程序：应用、服务、两个小基准。Swift 的各个模块都链接在应用里。
PROGRAMS = re.compile(r"Janus|JanusBench|janus|hot-[0-9a-f]+")
LINE = re.compile(r"^(?P<before>[ +!:|]*)(?P<count>\d+) (?P<name>.+?)  \(in (?P<module>.+?)\)")


def sample(text, thread="Main Thread"):
    """`sample` 写的调用树里，一条线程的栈。"""
    found, path = [], []
    lines = iter(text.partition("Call graph:")[2].partition("\nTotal number in stack")[0].splitlines())
    inside = False
    for line in lines:
        head = re.match(r"^    (\d+) Thread_\S+(.*)", line)
        if head:
            inside = thread in head[2] or "com.apple.main-thread" in head[2]
            continue
        m = LINE.match(line)
        if not (inside and m):
            continue
        depth = len(m["before"])
        while path and path[-1][0] >= depth:
            found.append(_closed(path))
        if path:
            path[-1][2] -= int(m["count"])
        path.append([depth, Frame(plain(m["name"]), bool(PROGRAMS.fullmatch(m["module"]))), int(m["count"])])
    while path:
        found.append(_closed(path))
    return [one for one in found if one[0] > 0]


def _closed(path):
    """树上的一处：减去它里面的，剩下是它自己的。"""
    one = path[-1][2], tuple(frame for _, frame, _ in path)
    path.pop()
    return one


def plain(name):
    """Rust 的符号（v0 修饰）`sample` 不认得：取出里面的名字。别的原样。"""
    if not name.startswith("_R"):
        return name
    parts, at = [], 2
    while at < len(name):
        # 区分同名的那一段（`s1a2b_`）里也有数字，不是名字的长度。
        if m := re.compile(r"s[0-9A-Za-z]*_(?=u?[1-9])").match(name, at):
            at = m.end()
        elif m := re.compile(r"u?([1-9]\d*)_?").match(name, at):
            at = m.end() + int(m[1])
            parts.append(name[m.end():at])
        else:
            at += 1
    return "::".join(parts) or name


# ---- Windows ----

def nettrace(data, between=None):
    """.NET 写的 `.nettrace` 里，界面线程的栈；它是采样里总有 `Application.Start` 的那条线程。`between` 是只看哪一段，
    Python 的 `perf_counter_ns` 的开始和结束：Windows 上两边读的是同一个时钟。"""
    stacks, methods, samples, hertz = _blocks(data)
    methods.sort()
    starts = [m[0] for m in methods]

    def name(ip):
        at = bisect.bisect_right(starts, ip) - 1
        known = methods[at][2] if at >= 0 and ip < methods[at][0] + methods[at][1] else "?"
        # `Main` 一直在最外面，界面线程闲着时也在。
        return Frame(known, known.startswith("Janus.") and not known.endswith(".Main"))
    named = {id_: tuple(name(ip) for ip in reversed(ips)) for id_, ips in stacks.items()}
    threads = collections.Counter(thread for _, thread, stack in samples if any(f.name.endswith("Application.Start") for f in named.get(stack, ())))
    if not threads:
        raise ValueError("采样里没有界面线程：函数名没有写下来")
    ui = threads.most_common(1)[0][0]
    first, last = (ns * hertz // 10**9 for ns in between) if between else (0, 1 << 64)
    return [(n, named[stack]) for stack, n in collections.Counter(s for at, t, s in samples if t == ui and s in named and first <= at <= last).items()]


def _blocks(d):
    """格式见 dotnet/diagnostics 的 NetTraceFormat.md（第 4 版）。"""
    if d[:8] != b"Nettrace":
        raise ValueError("不是 .nettrace")
    meta, stacks, methods, samples, hertz = {}, {}, [], [], 10**7
    p = 12 + struct.unpack_from("<i", d, 8)[0]
    while d[p:p + 3] == b"\5\5\1":
        size, = struct.unpack_from("<i", d, p + 11)
        kind = d[p + 15:p + 15 + size].decode()
        p += 16 + size
        if kind == "Trace":
            # 年月日等 16 字节、开始时的时钟 8 字节，然后是时钟每秒走多少。
            hertz, = struct.unpack_from("<q", d, p + 24)
            p += 48 + 1
            continue
        size, = struct.unpack_from("<i", d, p)
        p = (p + 4 + 3) & ~3
        block = d[p:p + size]
        if len(block) < size:
            # 应用没有好好结束，最后一块没写完。
            break
        p += size + 1
        if kind == "MetadataBlock":
            for _, _, _, _, payload in _events(block):
                provider, at = _word(payload, 4)
                meta[struct.unpack_from("<i", payload)[0]] = provider, struct.unpack_from("<i", payload, at)[0]
        elif kind == "StackBlock":
            first, count = struct.unpack_from("<ii", block)
            at = 8
            for n in range(count):
                size, = struct.unpack_from("<i", block, at)
                stacks[first + n] = struct.unpack_from(f"<{size // 8}Q", block, at + 4)
                at += 4 + size
        elif kind == "EventBlock":
            for event, at, thread, stack, payload in _events(block):
                provider, id_ = meta[event]
                if provider == "Microsoft-DotNETCore-SampleProfiler":
                    samples.append((at, thread, stack))
                # 编译时写的是 143，结束时补写的是 Rundown 的 144。
                elif (provider, id_) in (("Microsoft-Windows-DotNETRuntime", 143), ("Microsoft-Windows-DotNETRuntimeRundown", 144)):
                    start, size = struct.unpack_from("<QI", payload, 16)
                    space, next_ = _word(payload, 36)
                    methods.append((start, size, f"{space}.{_word(payload, next_)[0]}"))
    return stacks, methods, samples, hertz


def _events(b):
    """一块里的事件：(种类, 什么时候, 线程, 栈, 内容)。每个事件只写和上一个不同的地方。"""
    p, flags = struct.unpack_from("<hh", b)
    if not flags & 1:
        raise ValueError("没见过的事件格式")
    event = at = thread = stack = size = 0
    while p < len(b):
        has = b[p]
        p += 1
        if has & 1:
            event, p = _number(b, p)
        if has & 2:
            for _ in range(3):
                _, p = _number(b, p)
        if has & 4:
            thread, p = _number(b, p)
        if has & 8:
            stack, p = _number(b, p)
        later, p = _number(b, p)
        # 事件按线程排，时间会往回走：差是无符号数绕回来的。
        at = (at + later) & 0xFFFFFFFFFFFFFFFF
        p += 16 * bool(has & 16) + 16 * bool(has & 32)
        if has & 128:
            size, p = _number(b, p)
        yield event & 0x7FFFFFFF, at, thread, stack, b[p:p + size]
        p += size


def _number(b, p):
    value = shift = 0
    while True:
        value |= (b[p] & 127) << shift
        shift += 7
        p += 1
        if b[p - 1] < 128:
            return value, p


def _word(b, p):
    end = p
    while b[end:end + 2] not in (b"\0\0", b""):
        end += 2
    return b[p:end].decode("utf-16-le"), end + 2


# ---- 比较 ----

WAITING = re.compile(r"mach_msg\w*|__psynch\w+|kevent\w*|__semwait\w+|__select\w*|semaphore_wait_trap|swtch_pri|.*Application(StaticsMethods)?\.Start")
# 测试驱动自己的：它写应用的状态、数每一帧，用户那里没有。
DRIVER = re.compile(r"Janus\.Driver\.|(.* )?(static |closure #\d+ in |partial apply for )*(Snapshots|MainWork|EmptyPanel|DriverProbes)\.|thunk for .*CFRunLoopObserverRef")
# 编译进 Janus 的标准库和编译器生成的包装，不是谁写的代码：算在调用它的那个函数上。
PLUMBING = re.compile(r"DYLD-STUB\$\$|outlined |lazy protocol witness|(type )?metadata |thunk for (?!.*CFRunLoopObserverRef)|(closure #\d+ in )?(static )?(__|_[A-Z]|_?(Array|Dictionary|Set|String|ContiguousArray|Sequence|Collection|Optional|MainActor)\b)")
# 小基准自己的：它只管叫界面排一遍，和应用的 `main` 一样。
OUTSIDE = re.compile(r"main$|static Bench\.main|(closure #\d+ in |partial apply for )*(variable initialization expression of \w+Cases|Stage\.)")
# Swift 界面的活多半由系统在 `main` 下面直接做，栈里没有 Janus 的函数：按系统在做什么分，先碰到的算。
SYSTEM = tuple((name, re.compile(of)) for name, of in (
    ("找字体", r"XTCopy|TCascade|TDescriptor|FontDescriptor|CTFontCreate|FallbackFont|CopyFontFor"),
    ("更新悬停的跟踪区", r"TrackingArea|StructuralRegions"),
    ("排文字", r"StyledText|ResolvedText|CTLine|CTFrame|CTTypesetter|TLine|TTypesetter|NSTextLayout|NSStringDrawing"),
    ("算大小和位置", r"sizeThatFits|placeSubviews|LayoutEngine|LazyLayout|LazyStack|LazySubview|childGeometries|explicitAlignment"),
    ("画", r"display_if_needed|DisplayList|CGContext|\bdrawRect|-\[\w+ display\w*\]"),
    ("更新视图的依赖", r"AG::|GraphHost|ViewGraph"),
    ("把这一帧交出去", r"CA::Context::commit_transaction|CA::Layer"),
    ("分发刷新和事件", r"")))


def busy(stacks):
    """去掉等着的时候采到的。Windows 上还去掉停在 `Application.Start` 里的：那时在跑的是 XAML 自己，或者什么也没跑，分不出来。"""
    return [(n, frames) for n, frames in stacks if frames and not WAITING.fullmatch(frames[-1].name)]


def whose(frames):
    """一份栈算在哪个 Janus 函数上：最里面的那个。不在 Janus 代码里的、测试驱动自己的，没有。"""
    ours = [(at, f.name.removeprefix("@objc ").replace("specialized ", "")) for at, f in enumerate(frames) if f.ours]
    ours = [(at, name) for at, name in ours if not PLUMBING.match(name)]
    if not ours or DRIVER.match(ours[-1][1]):
        return None
    at, name = ours[-1]
    if name.startswith("JSON.") and len(ours) > 1 and DRIVER.match(ours[-2][1]):
        return None
    if not OUTSIDE.match(name):
        return name
    return "系统：" + next(what for what, of in SYSTEM if any(of.search(f.name) for f in frames[at + 1:]))


def spent(stacks, cost=None, ours=True):
    """{函数: 花掉的}。`ours` 时按 `whose` 算在 Janus 的函数上；否则算在真正在跑的那个函数上。

    给了 `cost`（这段工作一共花多少）就按份数分下去，两个版本才能相减；没给就是份数。Windows 只能比份数：界面线程等着的时候也在采。
    """
    found, all_ = collections.Counter(), sum(n for n, _ in stacks)
    for n, frames in stacks:
        where = whose(frames) if ours else frames[-1].name
        if where:
            found[where] += n if cost is None else n * cost / all_
    return found


def difference(then, now, most=10):
    """[(函数, 旧版花掉的, 新版花掉的)]，差得最多的在前。"""
    return sorted(((f, then.get(f, 0), now.get(f, 0)) for f in {*then, *now}), key=lambda x: -abs(x[2] - x[1]))[:most]
