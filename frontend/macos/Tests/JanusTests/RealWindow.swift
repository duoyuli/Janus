import AppKit
import Testing

/// `just test-mac-window` selects this suite from the full VM run (`just test-mac`).
/// A test that puts a window on screen belongs in an `extension RealWindow` (`ConventionTests` checks it).
/// One at a time: they share which window is the key one.
@Suite(.serialized) struct RealWindow {
    /// The person's own scrolling: one trackpad swipe of `dy` points (positive is up), sent as the
    /// gesture's phases so SwiftUI takes it as the person scrolling; `each` looks after every step.
    @MainActor static func swipe(_ scroll: NSScrollView, _ dy: Int32, each: () -> Void = {}) async throws {
        try await swipe(scroll, fingers: [dy / 2, dy - dy / 2], each: each)
    }

    /// A swipe by the steps the `fingers` make, `apart` from each other, that comes to rest before they let go; or, with
    /// `glide`, one the view runs on from by itself for as many steps, as fast as they left it.
    /// AppKit moves a view as the screen is refreshed. What is still due when a swipe ends it forgets, in any scroll
    /// view, so the last step is given its refresh first; and it runs on only from events that say when they were.
    @MainActor static func swipe(_ scroll: NSScrollView, fingers: [Int32], glide: Int = 0, apart: Duration = .milliseconds(20), each: () -> Void = {}) async throws {
        func send(_ field: CGEventField, _ phase: UInt32, _ delta: Int32 = 0) async throws {
            let cg = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0))
            cg.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            cg.setIntegerValueField(field, value: Int64(phase))
            if glide > 0 { cg.timestamp = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
            scroll.scrollWheel(with: try #require(NSEvent(cgEvent: cg)))
            try? await Task.sleep(for: apart)
            each()
        }
        try await send(.scrollWheelEventScrollPhase, CGScrollPhase.began.rawValue)
        if glide > 0 { setClock(of: scroll) }
        for step in fingers { try await send(.scrollWheelEventScrollPhase, CGScrollPhase.changed.rawValue, step) }
        if glide == 0 { await Refreshes.pass(3, of: scroll) }
        try await send(.scrollWheelEventScrollPhase, CGScrollPhase.ended.rawValue)
        guard glide > 0 else { return }
        for n in 0..<glide { try await send(.scrollWheelEventMomentumPhase, (n == 0 ? CGMomentumScrollPhase.begin : .continuous).rawValue, 100) }
        try await send(.scrollWheelEventMomentumPhase, CGMomentumScrollPhase.end.rawValue)
    }

    /// AppKit reads two clocks as a swipe starts, a date and then, once everyone was told of the scrolling
    /// (`willStartLiveScrollNotification`), the one it goes by: whatever passes in between, the glide is behind by. On a
    /// machine too busy there for longer than a refresh or two, the time a glide has gone on for is below zero as it begins,
    /// and AppKit, which takes that as it is, throws any scroll view back the way it came, by tens of points or a thousand. Here
    /// the second clock is set to when the first was read, as on a machine that has time. It has no public name; where AppKit
    /// keeps it elsewhere, `aSwipeThatIsSlowToStartGlidesOn` fails.
    @MainActor private static func setClock(of scroll: NSScrollView) {
        func part<T>(_ name: String, of whole: NSObject) -> T? {
            class_getInstanceVariable(type(of: whole), name) == nil ? nil : whole.value(forKey: name) as? T
        }
        guard let behavior: NSObject = part("_scrollingBehavior", of: scroll), let animator: NSObject = part("_scrollingAnimator", of: behavior),
              let began: Date = part("_trackingBeganDate", of: animator), let _: Double = part("_refTimestamp", of: behavior) else { return }
        behavior.setValue(ProcessInfo.processInfo.systemUptime + began.timeIntervalSinceNow, forKey: "_refTimestamp")
    }
}

/// How far up what is read went at each step, for a swipe that goes wrong to say what happened.
@MainActor struct Trail {
    let scroll: NSScrollView
    /// Where what is read is, further up being more, by what does not change as the content does: from its end when more
    /// comes in above, from its start when more comes below.
    let at: () -> CGFloat
    var last: CGFloat, back: CGFloat = 0, most: CGFloat = 0, steps: [String] = []

    init(_ scroll: NSScrollView, at: @escaping () -> CGFloat) {
        (self.scroll, self.at, last) = (scroll, at, at())
    }

    mutating func step() {
        scroll.window?.contentView?.layoutSubtreeIfNeeded()
        // Pulled past the first line, the view springs back to it.
        let top = scroll.contentView.bounds.minY, now = at() + min(0, top), moved = now - last
        (back, most, last) = (min(back, moved), max(most, moved), now)
        steps.append("\(Int(moved)) (\(Int(top)) of \(Int(scroll.documentView?.frame.height ?? 0)))")
    }

    var said: String { "went back down by \(-back), up by \(most) at most; each step (where the view's top was then): \(steps.suffix(80).joined(separator: ", "))" }
}

/// Every place the view was put at, in order, for one that is taken back between two looks at it.
@MainActor final class Places: NSObject {
    private let clip: NSClipView
    /// How far down the view's top was, and how tall the content.
    private(set) var all: [(top: CGFloat, height: CGFloat)] = []

    init(_ scroll: NSScrollView) {
        clip = scroll.contentView
        super.init()
        all = [now]
        clip.postsBoundsChangedNotifications = true
        NotificationCenter.default.addObserver(self, selector: #selector(moved), name: NSView.boundsDidChangeNotification, object: clip)
    }

    private var now: (CGFloat, CGFloat) { (clip.bounds.minY, clip.documentView?.frame.height ?? 0) }
    @objc private func moved() { if now.0 != all.last?.top { all.append(now) } }

    /// From where the first step up took it, once `there`: how far it went back down at most, and how far up in all. Not
    /// counting the spring back from above the first line.
    func up(once there: (CGFloat, CGFloat) -> Bool = { _, _ in true }) -> (back: CGFloat, went: CGFloat) {
        let all = Array(all.drop { !there($0.top, $0.height) })
        guard let first = all.indices.dropFirst().first(where: { all[$0].top < all[$0 - 1].top }) else { return (0, 0) }
        let tops = all[(first - 1)...].map { max(0, $0.top) }
        return (max(0, zip(tops, tops.dropFirst()).map { $1 - $0 }.max() ?? 0), tops[0] - tops.last!)
    }

    var said: String { all.suffix(60).map { "\(Int($0.top)) of \(Int($0.height))" }.joined(separator: ", ") }
}

/// The refreshes of the screen a view is on.
@MainActor private final class Refreshes: NSObject {
    private var left: Int
    private var done: CheckedContinuation<Void, Never>?
    private init(_ n: Int) { left = n }

    static func pass(_ n: Int, of view: NSView) async {
        let one = Refreshes(n), link = view.displayLink(target: one, selector: #selector(refreshed))
        link.add(to: .main, forMode: .common)
        await withCheckedContinuation { one.done = $0 }
        link.invalidate()
    }

    @objc private func refreshed() {
        left -= 1
        if left <= 0 { done?.resume(); done = nil }
    }
}
