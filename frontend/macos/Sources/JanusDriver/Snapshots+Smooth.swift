import AppKit
import JanusBase
import SwiftUI

/// How smooth a page is, for `e2e/smoothness.py`: the person's scrolling over a place in the window, or what a command
/// opens or closes, and how long the main thread was at work meanwhile. It is what a dropped frame comes from; the
/// numbers mean something only with the windows shown (`JANUS_E2E_VISIBLE`) and the app built for release.
extension Snapshots {
    /// `smooth <name> swipe <x,y>` (flicks down the scroll view there and back up, each a swipe of the fingers that runs on by itself; `down` stays there) |
    /// `smooth <name> floor appkit|swiftui` (the steps alone, of a page with nothing on it) |
    /// `smooth <name> resize` (the window made narrower and wide again, as its edge is dragged) | `smooth <name> do <command>`
    /// (until the app is at rest again after it): writes `<name>.json`. In the window `window` names, else the main one. `run` runs a command.
    func smooth(_ arg: String, run: (String) async -> Void) async {
        let p = arg.split(separator: " ", maxSplits: 2).map(String.init)
        let windows = NSApp.windows.filter { $0.isVisible && $0.canBecomeMain && !$0.isSheet }, named = target.flatMap { t in windows.first { $0.title.hasPrefix(t) } }
        guard p.count >= 2, let main = named ?? windows.first, let content = main.contentView else { return }
        let rest = p.count > 2 ? p[2] : ""
        var said: JSON = [:]
        let work = MainWork(content)
        switch p[1] {
        case "swipe", "down":
            guard let (window, at) = aimed(rest, in: main), let scroll = Self.scroll(in: window, at: at) else { said = ["missing": true]; break }
            // An event made here has a place on the screen and no window: with the window's corner at the screen's, both are one.
            window.setFrameOrigin(.zero)
            // The pointer lies over the page, as it does while the person scrolls it.
            let screen = window.convertPoint(toScreen: at), top = NSScreen.screens[0].frame.maxY
            CGWarpMouseCursorPosition(CGPoint(x: screen.x, y: top - screen.y))
            try? await Task.sleep(for: .milliseconds(400))
            let clip = scroll.contentView
            var places = [clip.bounds.minY]
            work.each = { if clip.bounds.minY != places.last { places.append(clip.bounds.minY) } }
            work.start()
            for way in (p[1] == "down" ? [-1, -1, -1] : [-1, -1, 1, 1]) as [Int32] { await Self.flick(window, at, way) }
            work.stop()
            said = work.said
            said["moves"] = JSON(places.count - 1)
            said["moved"] = JSON(Int(zip(places, places.dropFirst()).map { abs($1 - $0) }.reduce(0, +)))
            said["height"] = JSON(Int(scroll.documentView?.frame.height ?? 0))
            if p[1] == "swipe", case .object(let step) = Self.step(scroll) { for (k, v) in step { said[k] = v } }
        case "floor":
            let scroll = Self.empty(rest == "appkit", as: main)
            defer { scroll.window?.close() }
            try? await Task.sleep(for: .milliseconds(500))
            said = Self.step(scroll)
        case "resize":
            let frame = main.frame
            work.start()
            for n in Array(1...30) + (0..<30).reversed() {
                main.setFrame(NSRect(x: frame.minX, y: frame.minY, width: frame.width - CGFloat(n * 10), height: frame.height), display: true)
                try? await Task.sleep(for: .milliseconds(16))
            }
            await work.rest()
            said = work.said
        case "do":
            try? await Task.sleep(for: .milliseconds(300))
            // A processor that had nothing to do is slow at first, by three times and not every time.
            let warm = MainWork.used + 80
            while MainWork.used < warm {}
            work.start()
            await run(rest)
            await work.rest()
            said = work.said
        default: return
        }
        work.stop()
        try? said.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(p[0]).json"), options: .atomic)
    }

    /// What one step of a scroll costs, in microseconds of the main thread's own time: `scroll` put 14 points further and
    /// drawn, 300 times over, the middle one, all but the worst twentieth, the worst, and one with another, each in the
    /// quickest of four rounds. It depends on neither the screen's refreshes nor what else the machine is doing, so it tells
    /// two versions of a page apart where the swipe does not. `speed` is a sum that is always the same, taken before each
    /// round: where two measures have it differently, the processor was not as fast.
    private static func step(_ scroll: NSScrollView) -> JSON {
        let clip = scroll.contentView
        var y = clip.bounds.minY, way = 14.0
        func time(_ work: () -> Void) -> Double {
            let from = MainWork.used
            work()
            return (MainWork.used - from) * 1000
        }
        func sum() -> Double {
            var x: UInt64 = 1
            let took = time { for i in 0..<2_000_000 as Range<UInt64> { x = x &* 6_364_136_223_846_793_005 &+ i } }
            return x == 0 ? 0 : took
        }
        func round() -> [Double] {
            let speed = sum()
            let took = (0..<300).map { _ in
                let most = (scroll.documentView?.frame.height ?? 0) - clip.bounds.height
                if y + way > most || y + way < 0 { way = -way }
                y += way
                return time {
                    clip.scroll(to: NSPoint(x: clip.bounds.minX, y: y))
                    scroll.reflectScrolledClipView(clip)
                    CATransaction.flush()
                }
            }.sorted()
            return [took[150], took[285], took[299], took.reduce(0, +) / 300, speed]
        }
        let rounds = (0..<4).map { _ in round() }
        func best(_ n: Int) -> JSON { JSON(Int(rounds.map { $0[n] }.min() ?? 0)) }
        return ["step50": best(0), "step95": best(1), "stepMost": best(2), "step": best(3), "speed": best(4)]
    }

    /// A window of `main`'s size over it that scrolls 30,000 points of nothing, AppKit's own way or SwiftUI's: what a step
    /// costs at least.
    private static func empty(_ appKit: Bool, as main: NSWindow) -> NSScrollView {
        let window = NSWindow(contentRect: main.frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        var scroll = NSScrollView()
        if appKit {
            scroll.documentView = NSView(frame: NSRect(x: 0, y: 0, width: main.frame.width, height: 30_000))
            window.contentView = scroll
        } else {
            let content = NSHostingView(rootView: ScrollView { Color.clear.frame(height: 30_000) }.frame(maxWidth: .infinity, maxHeight: .infinity))
            window.contentView = content
            content.layoutSubtreeIfNeeded()
            scroll = Self.scroll(in: window, at: NSPoint(x: 100, y: 100)) ?? scroll
        }
        window.orderFront(nil)
        return scroll
    }

    /// What scrolls up and down at a place in `window`.
    private static func scroll(in window: NSWindow, at: NSPoint) -> NSScrollView? {
        guard let content = window.contentView else { return nil }
        var hit = content.hitTest(content.superview?.convert(at, from: nil) ?? at)
        while let v = hit {
            if let s = v as? NSScrollView, (s.documentView?.frame.height ?? 0) > s.contentView.bounds.height + 1 { return s }
            hit = v.superview
        }
        return nil
    }

    /// One flick of two fingers, `way` 1 up and -1 down, handed to the app as the window server's events are, one to a refresh.
    private static func flick(_ window: NSWindow, _ at: NSPoint, _ way: Int32) async {
        func send(_ field: CGEventField, _ phase: UInt32, _ delta: Int32) async {
            guard let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0) else { return }
            let screen = window.convertPoint(toScreen: at)
            cg.location = CGPoint(x: screen.x, y: NSScreen.screens[0].frame.maxY - screen.y)
            cg.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            cg.setIntegerValueField(field, value: Int64(phase))
            cg.timestamp = clock_gettime_nsec_np(CLOCK_UPTIME_RAW)
            if let e = NSEvent(cgEvent: cg) { window.sendEvent(e) }
            try? await Task.sleep(for: .milliseconds(8))
        }
        await send(.scrollWheelEventScrollPhase, CGScrollPhase.began.rawValue, 0)
        for d in [6, 14, 24, 32, 36, 36, 32, 30] as [Int32] { await send(.scrollWheelEventScrollPhase, CGScrollPhase.changed.rawValue, d * way) }
        await send(.scrollWheelEventScrollPhase, CGScrollPhase.ended.rawValue, 0)
        var left = 30.0
        await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.begin.rawValue, Int32(left) * way)
        while left > 1 {
            left *= 0.96
            await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.continuous.rawValue, Int32(left) * way)
        }
        await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.end.rawValue, 0)
        try? await Task.sleep(for: .milliseconds(150))
    }
}

/// When the main thread was at work, by its run loop, and how many refreshes of the screen it did not get to.
@MainActor private final class MainWork: NSObject {
    private let view: NSView
    private var link: CADisplayLink?
    private var observer: CFRunLoopObserver?
    private var began = 0.0, ended = 0.0, cpu = 0.0
    private var busy: Double?
    private var stretches: [(at: Double, ms: Double)] = []
    private var refreshes: [Double] = []
    private var worked: [Double] = []
    private var sum = 0.0
    private var period = 1000.0 / 60
    /// Looked at after each refresh.
    var each: () -> Void = {}

    init(_ view: NSView) { self.view = view }

    private static var now: Double { ProcessInfo.processInfo.systemUptime * 1000 }

    fileprivate static var used: Double { Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)) / 1_000_000 }

    func start() {
        (began, cpu, busy) = (Self.now, Self.used, Self.now)
        let link = view.displayLink(target: self, selector: #selector(refreshed))
        link.add(to: .main, forMode: .common)
        self.link = link
        observer = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue | CFRunLoopActivity.afterWaiting.rawValue, true, CFIndex.max) { [weak self] _, what in
            MainActor.assumeIsolated {
                guard let self else { return }
                if what == .afterWaiting { self.busy = Self.now } else { self.pause() }
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
    }

    private func pause() {
        guard let from = busy else { return }
        let ms = Self.now - from
        stretches.append((from, ms))
        sum += ms
        busy = nil
    }

    @objc private func refreshed(_ link: CADisplayLink) {
        // What was done by now belongs to the refresh before.
        let now = Self.now
        period = link.duration > 0 ? link.duration * 1000 : period
        if let from = busy { sum += now - from; stretches.append((from, now - from)); busy = now }
        refreshes.append(now)
        worked.append(sum)
        sum = 0
        each()
    }

    /// Until the main thread has had nothing much to do for a while, ten seconds at most.
    func rest() async {
        let from = Self.now
        repeat { try? await Task.sleep(for: .milliseconds(50)) } while Self.now - (stretches.last { $0.ms > 4 }.map { $0.at + $0.ms } ?? began) < 600 && Self.now - from < 10_000
    }

    func stop() {
        guard let observer else { return }
        pause()
        (ended, cpu) = (Self.now, Self.used - cpu)
        CFRunLoopRemoveObserver(CFRunLoopGetMain(), observer, .commonModes)
        self.observer = nil
        link?.invalidate()
    }

    /// In milliseconds. `work`: what the main thread did from one refresh to the next, in the middle and for all but the
    /// worst twentieth; `dropped`: refreshes that came and went while it was at something else; `longest`: the longest it
    /// went without looking at anything new; `settled`: from the start until it had last been at work.
    var said: JSON {
        stop()
        let sorted = worked.sorted(), gaps = zip(refreshes, refreshes.dropFirst()).map { $1 - $0 }
        func part(_ of: Double) -> Double { sorted.isEmpty ? 0 : sorted[min(sorted.count - 1, Int(Double(sorted.count) * of))] }
        func ms(_ x: Double) -> JSON { .number((x * 10).rounded() / 10) }
        return ["took": ms(ended - began), "cpu": ms(cpu), "period": ms(period), "refreshes": JSON(refreshes.count), "work50": ms(part(0.5)), "work95": ms(part(0.95)), "workMost": ms(sorted.last ?? 0),
                "dropped": JSON(gaps.map { max(0, Int(($0 / period).rounded()) - 1) }.reduce(0, +)), "longest": ms(stretches.map(\.ms).max() ?? 0),
                "settled": ms((stretches.last { $0.ms > 4 }.map { $0.at + $0.ms } ?? began) - began)]
    }
}
