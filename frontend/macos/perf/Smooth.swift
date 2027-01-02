import AppKit
import JanusBase
import JanusSession
import JanusState
import SwiftUI

/// What the app costs to use, for `backend/e2e/perf`: put among the driver's sources when two versions are built to be compared
/// (`perf/versions.py`), so both are measured by the same code, and no app a person installs has it.
///
///     smooth <name> <how>      writes <name>.json, in the window `window` names, else the main one
///
/// How: `scroll <x,y>` (a step of the list there, by itself) | `down <x,y>` (flicked down, and left there) |
/// `floor list` (the steps of a list with nothing in it) | `floor panel open|close` (a panel with nothing in it) | `resize` (the window made narrower and wide
/// again, as its edge is dragged) | `do <command>` (until the app is at rest again after it) | `press <file>` (the same, of a changed file's line, which folds it or opens it) |
/// `type <letters>` (into the composer, one to a refresh) | `hover <x,y> <x,y>` (the pointer from the one to the other, a step to a refresh) |
/// `watch <seconds>` (the refreshes of whatever it is at) | `rest <seconds>` (the same with no refresh asked for) | `memory` | `review` (opens what the panel reviews in its own window, and measures nothing)
///
/// The numbers mean something only with the windows shown (`JANUS_E2E_VISIBLE`) and the app built for release.
extension Snapshots {
    func smooth(_ arg: String, in title: String?, store: AppStore, run: (String) async -> Void) async {
        let p = arg.split(separator: " ", maxSplits: 2).map(String.init)
        let windows = NSApp.windows.filter { $0.isVisible && $0.canBecomeMain && !$0.isSheet }, named = title.flatMap { t in windows.first { $0.title.hasPrefix(t) } }
        guard p.count >= 2, let main = named ?? windows.first, let content = main.contentView else { return }
        let rest = p.count > 2 ? p[2] : ""
        var said: JSON = [:]
        let work = MainWork(content)
        switch p[1] {
        case "scroll":
            guard let (window, at) = Self.aimed(rest, in: main), let scroll = Self.scroll(in: window, at: at) else { said = ["missing": "nothing scrolls there"]; break }
            await Self.warm()
            said = Self.step(scroll)
        case "down":
            guard let (window, at) = Self.aimed(rest, in: main), let scroll = Self.scroll(in: window, at: at) else { said = ["missing": "nothing scrolls there"]; break }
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
            for _ in 0..<3 { await Self.flick(window, at) }
            work.stop()
            said = work.said
            said["moves"] = JSON(places.count - 1)
            said["moved"] = JSON(Int(zip(places, places.dropFirst()).map { abs($1 - $0) }.reduce(0, +)))
            said["height"] = JSON(Int(scroll.documentView?.frame.height ?? 0))
        case "floor" where rest == "list":
            let scroll = Self.empty(as: main)
            defer { scroll.window?.close() }
            try? await Task.sleep(for: .milliseconds(500))
            said = Self.step(scroll)
        case "floor":
            let panel = EmptyPanel.shown(as: main)
            defer { panel.window?.close() }
            panel.open = rest == "panel close"
            try? await Task.sleep(for: .milliseconds(500))
            await Self.warm()
            work.start()
            panel.open.toggle()
            await work.rest()
            said = work.said
        case "resize":
            let frame = main.frame
            work.start()
            for n in Array(1...30) + (0..<30).reversed() {
                main.setFrame(NSRect(x: frame.minX, y: frame.minY, width: frame.width - CGFloat(n * 10), height: frame.height), display: true)
                try? await Task.sleep(for: .milliseconds(16))
            }
            await work.rest()
            said = work.said
        case "do", "press":
            try? await Task.sleep(for: .milliseconds(100))
            await Self.warm()
            work.start()
            await run(p[1] == "do" ? rest : "click \(rest)")
            await work.rest()
            said = work.said
        case "hover":
            let ends = rest.split(separator: " ").compactMap { Self.aimed(String($0), in: main) }
            guard ends.count == 2, ends[0].window === ends[1].window else { said = ["missing": "the pointer goes from one place to another"]; break }
            let pointer = Pointer(over: ends[0].window)
            func move(_ part: CGFloat) {
                pointer.move(to: NSPoint(x: ends[0].at.x + (ends[1].at.x - ends[0].at.x) * part, y: ends[0].at.y + (ends[1].at.y - ends[0].at.y) * part))
            }
            move(0)
            try? await Task.sleep(for: .milliseconds(400))
            await Self.warm()
            pointer.heard = 0
            work.start()
            for n in 1...60 {
                move(CGFloat(n) / 60)
                try? await Task.sleep(for: .milliseconds(16))
            }
            await work.rest()
            said = pointer.heard > 0 ? work.said : ["missing": "nothing there hears the pointer"]
            said["heard"] = JSON(pointer.heard)
            pointer.leave()
        case "type":
            func text(in v: NSView) -> NSTextView? { (v as? NSTextView).flatMap { $0.isEditable && !$0.isFieldEditor ? $0 : nil } ?? v.subviews.reversed().lazy.compactMap(text).first }
            guard let to = text(in: content), main.makeFirstResponder(to) else { said = ["missing": "nowhere to write"]; break }
            try? await Task.sleep(for: .milliseconds(300))
            await Self.warm()
            work.start()
            for letter in rest {
                to.insertText(String(letter), replacementRange: NSRange(location: NSNotFound, length: 0))
                try? await Task.sleep(for: .milliseconds(30))
            }
            await work.rest()
            said = work.said
        case "watch":
            work.start()
            try? await Task.sleep(for: .seconds(Double(rest) ?? 1))
            said = work.said
        case "rest":
            let seconds = Double(rest) ?? 1, from = MainWork.process
            try? await Task.sleep(for: .seconds(seconds))
            said = ["idle": .number((MainWork.process - from) / seconds)]
        case "memory":
            var info = task_vm_info_data_t(), count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
            let read = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) } }
            said = read == KERN_SUCCESS ? ["memory": .number((Double(info.phys_footprint) / 104_857.6).rounded() / 10)] : ["missing": "the system does not tell"]
        case "review":
            guard let run = store.run, let a = run.reviewed(run.shown.page.diffs) else { said = ["missing": "nothing to review"]; break }
            DiffWindow.open(run: run, output: a)
        default: said = ["missing": .string("no way to measure \(p[1])")]
        }
        work.stop()
        write(said, p[0])
    }

    private func write(_ said: JSON, _ name: String) {
        try? said.data(pretty: true).write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name).json"), options: .atomic)
    }

    /// From the app's start until it shows what the service has and is at rest: into `started.json`. `ready`: until the lists are
    /// there; `settled`: until the main thread was last at work; both since the process was made.
    func timeStart(_ ready: @escaping @MainActor () -> Bool) {
        var info = kinfo_proc(), size = MemoryLayout<kinfo_proc>.stride, what = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        sysctl(&what, 4, &info, &size, nil, 0)
        let made = Double(info.kp_proc.p_starttime.tv_sec) * 1000 + Double(info.kp_proc.p_starttime.tv_usec) / 1000
        let before = Date().timeIntervalSince1970 * 1000 - made, work = MainWork(nil)
        work.start()
        Task { @MainActor in
            let from = ProcessInfo.processInfo.systemUptime
            while !ready() { try? await Task.sleep(for: .milliseconds(5)) }
            let there = (ProcessInfo.processInfo.systemUptime - from) * 1000
            await work.rest()
            var said = work.said
            if case .number(let settled) = said["settled"] { said["settled"] = .number(before + settled) }
            said["ready"] = .number(before + there)
            said["process"] = .number(MainWork.process)
            write(said, "started")
        }
    }

    /// A processor that had nothing to do is slow at first, by three times and not every time.
    private static func warm() async {
        let until = MainWork.used + 80
        while MainWork.used < until {}
    }

    /// `x,y` in points from the top left of `main`, from its right or bottom edge when negative: the window there (its sheet, where that covers it), and where in it.
    private static func aimed(_ arg: String, in main: NSWindow) -> (window: NSWindow, at: NSPoint)? {
        let p = arg.split(separator: ",").compactMap { Double($0) }
        guard p.count == 2 else { return nil }
        let size = main.frame.size
        let at = NSPoint(x: p[0] < 0 ? size.width + p[0] : p[0], y: p[1] < 0 ? -p[1] : size.height - p[1]), screen = main.convertPoint(toScreen: at)
        if let sheet = main.attachedSheet, sheet.frame.contains(screen) { return (sheet, sheet.convertPoint(fromScreen: screen)) }
        return (main, at)
    }

    /// What one step of a scroll costs, in microseconds of the main thread's own time: `scroll` put 14 points further and
    /// drawn, 300 times over, the middle one, all but the worst twentieth, the worst, and one with another, each in the
    /// quickest of three rounds. It depends on neither the screen's refreshes nor what else the machine is doing, so it tells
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
        func round() -> [Double] {
            var speed = 0.0
            let took = (0..<300).map { n in
                if n % 10 == 0 { speed += MainWork.tick() / 30 }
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
        let rounds = (0..<3).map { _ in round() }
        func best(_ n: Int) -> JSON { JSON(Int(rounds.map { $0[n] }.min() ?? 0)) }
        return ["step50": best(0), "step95": best(1), "stepMost": best(2), "step": best(3), "speed": .number(rounds[0][4])]
    }

    /// A window of `main`'s size over it that scrolls 30,000 points of nothing: what a step costs at least.
    private static func empty(as main: NSWindow) -> NSScrollView {
        let content = NSHostingView(rootView: ScrollView { Color.clear.frame(height: 30_000) }.frame(maxWidth: .infinity, maxHeight: .infinity))
        EmptyPanel.window(content, as: main).orderFront(nil)
        content.layoutSubtreeIfNeeded()
        return scroll(in: content.window!, at: NSPoint(x: 100, y: 100))!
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

    /// One flick of two fingers down the list, handed to the app as the window server's events are, one to a refresh.
    private static func flick(_ window: NSWindow, _ at: NSPoint) async {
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
        for d in [6, 14, 24, 32, 36, 36, 32, 30] as [Int32] { await send(.scrollWheelEventScrollPhase, CGScrollPhase.changed.rawValue, -d) }
        await send(.scrollWheelEventScrollPhase, CGScrollPhase.ended.rawValue, 0)
        var left = 30.0
        await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.begin.rawValue, -Int32(left))
        while left > 1 {
            left *= 0.96
            await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.continuous.rawValue, -Int32(left))
        }
        await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.end.rawValue, 0)
        try? await Task.sleep(for: .milliseconds(150))
    }
}

/// A page of nothing with a panel of nothing beside it: what opening and closing one costs at least.
@MainActor private final class EmptyPanel: ObservableObject {
    @Published var open = false
    weak var window: NSWindow?

    private struct Page: View {
        @ObservedObject var panel: EmptyPanel
        var body: some View {
            HStack(spacing: 0) {
                Color.clear
                if panel.open { Color.clear.frame(width: 480) }
            }
        }
    }

    static func shown(as main: NSWindow) -> EmptyPanel {
        let panel = EmptyPanel(), window = window(NSHostingView(rootView: Page(panel: panel)), as: main)
        panel.window = window
        window.orderFront(nil)
        return panel
    }

    static func window(_ content: NSView, as main: NSWindow) -> NSWindow {
        let window = NSWindow(contentRect: main.frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = content
        return window
    }
}

/// The pointer over a window, told to whatever tracks it there as AppKit tells it: a virtual machine has none to move, and
/// the system lets no app move it unasked. Who tracks it, and where, is looked up once and not counted.
@MainActor private final class Pointer {
    private let window: NSWindow
    private let areas: [(area: NSTrackingArea, owner: NSResponder, place: NSRect)]
    private var inside: Set<ObjectIdentifier> = []
    /// How often anything was told.
    var heard = 0

    init(over window: NSWindow) {
        self.window = window
        func all(_ view: NSView) -> [(NSTrackingArea, NSResponder, NSRect)] {
            guard !view.isHidden else { return [] }
            // AppKit asks for these once there is a pointer about.
            view.updateTrackingAreas()
            return view.trackingAreas.compactMap { area in
                (area.owner as? NSResponder).map { (area, $0, view.convert(area.options.contains(.inVisibleRect) ? view.visibleRect : area.rect, to: nil)) }
            } + view.subviews.flatMap(all)
        }
        areas = window.contentView.map(all) ?? []
    }

    func move(to at: NSPoint) { tell(at) { $0.contains(at) } }
    func leave() { tell(.zero) { _ in false } }

    private func tell(_ at: NSPoint, _ over: (NSRect) -> Bool) {
        let now = ProcessInfo.processInfo.systemUptime
        func crossing(_ type: NSEvent.EventType, _ area: NSTrackingArea) -> NSEvent? {
            NSEvent.enterExitEvent(with: type, location: at, modifierFlags: [], timestamp: now, windowNumber: window.windowNumber, context: nil,
                                   eventNumber: 0, trackingNumber: unsafeBitCast(area, to: Int.self), userData: nil)
        }
        let moved = NSEvent.mouseEvent(with: .mouseMoved, location: at, modifierFlags: [], timestamp: now, windowNumber: window.windowNumber, context: nil,
                                       eventNumber: 0, clickCount: 0, pressure: 0)
        for (area, owner, place) in areas {
            let id = ObjectIdentifier(area), crosses = area.options.contains(.mouseEnteredAndExited)
            if over(place) {
                if inside.insert(id).inserted, crosses, let event = crossing(.mouseEntered, area) { owner.mouseEntered(with: event); heard += 1 }
                if area.options.contains(.mouseMoved), let moved { owner.mouseMoved(with: moved); heard += 1 }
            } else if inside.remove(id) != nil, crosses, let event = crossing(.mouseExited, area) {
                owner.mouseExited(with: event)
                heard += 1
            }
        }
    }
}

/// When the main thread was at work, by its run loop, and how many refreshes of the screen it did not get to.
@MainActor private final class MainWork: NSObject {
    private let view: NSView?
    private var link: CADisplayLink?
    private var observer: CFRunLoopObserver?
    private var began = 0.0, ended = 0.0, cpu = 0.0, whole = 0.0
    private var busy: Double?
    private var stretches: [(at: Double, ms: Double)] = []
    private var refreshes: [Double] = []
    private var worked: [Double] = []
    private var sum = 0.0
    private var period = 1000.0 / 60
    /// Looked at after each refresh.
    var each: () -> Void = {}

    init(_ view: NSView?) { self.view = view }

    private static var now: Double { ProcessInfo.processInfo.systemUptime * 1000 }

    fileprivate static var used: Double { Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)) / 1_000_000 }

    /// The microseconds of the thread's time a sum takes that is always the same.
    fileprivate static func tick() -> Double {
        var x: UInt64 = 1
        let from = used
        for i in 0..<20_000 as Range<UInt64> { x = x &* 6_364_136_223_846_793_005 &+ i }
        let took = (used - from) * 1000
        return x == 0 ? 0 : took
    }

    /// The same of all the process's threads.
    fileprivate static var process: Double { Double(clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID)) / 1_000_000 }

    func start() {
        (began, cpu, whole, busy) = (Self.now, Self.used, Self.process, Self.now)
        let what = #selector(refreshed)
        guard let link = view?.displayLink(target: self, selector: what) ?? NSScreen.main?.displayLink(target: self, selector: what) else { return }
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
        if let from = busy { sum += now - from; stretches.append((from, now - from)) }
        refreshes.append(now)
        worked.append(sum)
        sum = 0
        each()
        if busy != nil { busy = Self.now }
    }

    /// Until the main thread has had nothing much to do for a while: 0.4 seconds at least, so that what is counted does not
    /// hang on whether one piece of work was just over the line, and ten at most.
    func rest() async {
        let from = Self.now
        repeat { try? await Task.sleep(for: .milliseconds(50)) } while Self.now - (stretches.last { $0.ms > 4 }.map { $0.at + $0.ms } ?? began) < 250 && Self.now - from < 10_000 || Self.now - from < 400
    }

    func stop() {
        guard let observer else { return }
        pause()
        (ended, cpu, whole) = (Self.now, Self.used - cpu, Self.process - whole)
        CFRunLoopRemoveObserver(CFRunLoopGetMain(), observer, .commonModes)
        self.observer = nil
        link?.invalidate()
    }

    /// In milliseconds. `work`: what the main thread did from one refresh to the next, in the middle and for all but the
    /// worst twentieth; `dropped`: refreshes that came and went while it was at something else; `longest`: the longest it
    /// went without looking at anything new; `process`: what all its threads used; `settled`: from the start until it had last been at work.
    var said: JSON {
        stop()
        let sorted = worked.sorted(), gaps = zip(refreshes, refreshes.dropFirst()).map { $1 - $0 }
        func part(_ of: Double) -> Double { sorted.isEmpty ? 0 : sorted[min(sorted.count - 1, Int(Double(sorted.count) * of))] }
        func ms(_ x: Double) -> JSON { .number((x * 10).rounded() / 10) }
        return ["took": ms(ended - began), "cpu": ms(cpu), "process": ms(whole), "period": ms(period), "refreshes": JSON(refreshes.count), "work50": ms(part(0.5)), "work95": ms(part(0.95)), "workMost": ms(sorted.last ?? 0),
                "dropped": JSON(gaps.map { max(0, Int(($0 / period).rounded()) - 1) }.reduce(0, +)), "longest": ms(stretches.map(\.ms).max() ?? 0),
                "settled": ms((stretches.last { $0.ms > 4 }.map { $0.at + $0.ms } ?? began) - began)]
    }
}
