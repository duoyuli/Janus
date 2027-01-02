import AppKit
@testable import JanusDesign
import SwiftUI
import Testing

// The pointer over the app's views.

/// The views of a kind in `view`, outermost only.
@MainActor func find<V: NSView>(_ type: V.Type, in view: NSView) -> [V] {
    (view as? V).map { [$0] } ?? [] + view.subviews.flatMap { find(type, in: $0) }
}

/// What the person hears of the pointer, by name.
@MainActor final class Heard { var said: [String] = [] }

extension RealWindow {
    /// A window on the screen with `content`, laid out and drawn.
    @MainActor func shown(_ content: some View, _ size: NSSize = NSSize(width: 700, height: 500)) async -> NSWindow {
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: content.frame(width: size.width, height: size.height))
        window.makeKeyAndOrderFront(nil)
        try? await Task.sleep(for: .milliseconds(300))
        return window
    }

    /// The pointer is heard as it comes and goes; not through what lies over a view, and again once it is beside that.
    @Test @MainActor func thePointerIsHeardWhereNothingLiesOver() async throws {
        let heard = Heard()
        func row(_ name: String) -> some View { Color.clear.frame(height: 100).onPointer { heard.said.append("\(name) \($0 ? "in" : "out")") } }
        let window = await shown(ZStack(alignment: .topTrailing) {
            VStack(spacing: 0) { row("under"); row("free") }
            row("over").frame(width: 200).overOthers()
        }, NSSize(width: 400, height: 200))
        defer { window.close() }
        let content = try #require(window.contentView)
        let views = find(PointerView.self, in: content)
        #expect(views.count == 3)
        func tell(_ x: CGFloat, _ down: CGFloat, _ event: NSEvent.EventType) throws {
            let at = NSPoint(x: x, y: 200 - down)
            for v in views where v.convert(v.bounds, to: nil).contains(at) {
                if event == .mouseMoved {
                    v.mouseMoved(with: try #require(NSEvent.mouseEvent(with: event, location: at, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0)))
                } else {
                    let e = try #require(NSEvent.enterExitEvent(with: event, location: at, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil))
                    event == .mouseEntered ? v.mouseEntered(with: e) : v.mouseExited(with: e)
                }
            }
        }
        try tell(50, 150, .mouseEntered)
        try tell(50, 150, .mouseExited)
        #expect(heard.said == ["free in", "free out"])
        heard.said = []
        try tell(300, 50, .mouseEntered)
        #expect(heard.said == ["over in"], "not what it lies over")
        try tell(50, 50, .mouseMoved)
        #expect(heard.said == ["over in", "under in"], "beside it")
    }
}
