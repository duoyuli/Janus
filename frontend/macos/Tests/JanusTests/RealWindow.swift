import AppKit
import Testing

/// `just test-mac-window` selects this suite from the full VM run (`just test-mac`).
/// A test that puts a window on screen belongs in an `extension RealWindow` (`ConventionTests` checks it).
/// One at a time: they share which window is the key one.
@Suite(.serialized) struct RealWindow {
    /// The person's own scrolling: one trackpad swipe of `dy` points (positive is up), sent as the
    /// gesture's phases so SwiftUI takes it as the person scrolling; `each` looks after every step.
    @MainActor static func swipe(_ scroll: NSScrollView, _ dy: Int32, each: () -> Void = {}) async throws {
        for (phase, delta) in [(CGScrollPhase.began, Int32(0)), (.changed, dy / 2), (.changed, dy - dy / 2), (.ended, 0)] {
            let cg = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0))
            cg.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase.rawValue))
            scroll.scrollWheel(with: try #require(NSEvent(cgEvent: cg)))
            try? await Task.sleep(nanoseconds: 20_000_000)
            each()
        }
    }
}
