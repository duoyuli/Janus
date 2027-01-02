import AppKit
@testable import JanusDesign
import SwiftUI
import Testing

// The pointer over the app's views.

/// The views of a kind in `view`, outermost only.
@MainActor func find<V: NSView>(_ type: V.Type, in view: NSView) -> [V] {
    (view as? V).map { [$0] } ?? [] + view.subviews.flatMap { find(type, in: $0) }
}

/// A window with `content` laid out and never on the screen, so nothing in it is animated.
@MainActor func unshown(_ content: some View, _ size: NSSize) -> NSWindow {
    let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = NSHostingView(rootView: content.frame(width: size.width, height: size.height))
    settle(window)
    return window
}

/// Lets `window` take in what changed.
@MainActor func settle(_ window: NSWindow) {
    for _ in 0..<10 {
        window.contentView?.layoutSubtreeIfNeeded()
        RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.01))
    }
}

/// What the person hears of the pointer, by name.
@MainActor final class Heard {
    var said: [String] = []
    /// What was heard since the last look.
    var taken: [String] {
        defer { said = [] }
        return said
    }
}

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
        func row(_ name: String) -> some View { Color.clear.frame(height: 100).hears(heard, as: name) }
        let window = await shown(ZStack(alignment: .topTrailing) {
            VStack(spacing: 0) { row("under"); row("free") }
            row("over").frame(width: 200).overOthers()
        }.janusLook(), NSSize(width: 400, height: 200))
        defer { window.close() }
        let pointer = try Pointer(in: window)
        try pointer.go(50, 150)
        pointer.leave()
        #expect(heard.taken == ["free in", "free out"])
        try pointer.go(300, 50)
        #expect(heard.taken == ["over in"], "not what it lies over")
        try pointer.go(50, 50)
        #expect(heard.taken == ["over out", "under in"], "beside it")
    }

    /// What lies over others can lie over each other: only the one in front hears, and what is in it.
    @Test @MainActor func thePointerIsHeardByWhatIsInFront() async throws {
        let heard = Heard()
        let window = await shown(ZStack {
            Color.clear.hears(heard, as: "page")
            Color.clear.hears(heard, as: "settings").overOthers()
            Color.clear.frame(width: 100, height: 100).hears(heard, as: "notice").overOthers()
        }.janusLook(), NSSize(width: 400, height: 200))
        defer { window.close() }
        let pointer = try Pointer(in: window)
        try pointer.go(200, 100)
        #expect(heard.taken == ["notice in"])
        try pointer.go(20, 100)
        #expect(heard.taken == ["notice out", "settings in"])
    }

    /// A row that scrolls under a pointer at rest hears it, and the one it takes the place of hears it leave; what is
    /// scrolled out of sight does not hear the pointer where it would be.
    @Test @MainActor func thePointerAtRestIsHeardAsTheListMoves() async throws {
        let heard = Heard()
        let window = await shown(VStack(spacing: 0) {
            Color.clear.frame(height: 100).hears(heard, as: "bar")
            ScrollView { LazyVStack(spacing: 0) { ForEach(0..<40, id: \.self) { n in Color.clear.frame(height: 50).hears(heard, as: "\(n)") } } }
        }.janusLook(), NSSize(width: 400, height: 300))
        defer { window.close() }
        let pointer = try Pointer(in: window), content = try #require(window.contentView)
        let list = try #require(find(NSScrollView.self, in: content).first)
        func scroll(to y: CGFloat) async {
            list.contentView.setBoundsOrigin(NSPoint(x: 0, y: y))
            list.reflectScrolledClipView(list.contentView)
            try? await Task.sleep(for: .milliseconds(200))
        }
        try pointer.go(200, 125)
        #expect(heard.taken == ["0 in"])
        await scroll(to: 50)
        #expect(heard.taken == ["0 out", "1 in"])
        await scroll(to: 1000)
        #expect(heard.taken == ["1 out", "20 in"])
        // Rows 18 and 19 would be there, had the list no edge.
        try pointer.go(200, 50)
        #expect(heard.taken == ["20 out", "bar in"])
    }
}

/// With the pointer at rest, what comes under it hears it: once a row went, or what lay over it did.
@MainActor private final class Page: ObservableObject {
    @Published var rows = ["a", "b", "c"]
    @Published var covered = false
}

private struct Listed: View {
    @ObservedObject var page: Page
    let heard: Heard
    var body: some View {
        ZStack {
            VStack(spacing: 0) {
                ForEach(page.rows, id: \.self) { Color.clear.frame(height: 50).hears(heard, as: $0) }
                Spacer(minLength: 0)
            }
            if page.covered { Color.clear.hears(heard, as: "over").overOthers() }
        }
    }
}

@Test @MainActor func aPointerAtRestHearsWhatComesUnderIt() throws {
    let heard = Heard(), page = Page()
    let window = unshown(Listed(page: page, heard: heard).janusLook(), NSSize(width: 400, height: 200))
    let pointer = try Pointer(in: window)
    defer { pointer.leave() }
    try pointer.go(200, 25)
    #expect(heard.taken == ["a in"])
    page.rows.removeFirst()
    settle(window)
    #expect(heard.taken.sorted() == ["a out", "b in"], "the row that took its place")
    page.covered = true
    settle(window)
    #expect(heard.taken == ["b out", "over in"])
    page.covered = false
    settle(window)
    #expect(heard.taken.sorted() == ["b in", "over out"], "what it lay over")
    pointer.leave()
    page.rows.removeFirst()
    settle(window)
    #expect(heard.taken == ["b out"], "nothing, once the pointer left the window")
}

extension RealWindow {
    /// The same where the rows move up over a while: heard where they end.
    @Test @MainActor func aPointerAtRestHearsTheRowThatMovesUp() async throws {
        let heard = Heard(), page = Page()
        let window = await shown(Listed(page: page, heard: heard).janusLook(), NSSize(width: 400, height: 200))
        defer { window.close() }
        let pointer = try Pointer(in: window)
        defer { pointer.leave() }
        try pointer.go(200, 75)
        #expect(heard.taken == ["b in"])
        withAnimation(.linear(duration: 0.3)) { page.rows.removeAll { $0 == "a" } }
        try? await Task.sleep(for: .milliseconds(800))
        #expect(heard.taken == ["b out", "c in"])
    }
}

private extension View {
    func hears(_ heard: Heard, as name: String) -> some View { onPointer { heard.said.append("\(name) \($0 ? "in" : "out")") } }
}

/// The pointer over a window, which the window server tells of: here the one view that tracks it is told.
@MainActor private struct Pointer {
    let window: NSWindow
    let track: PointerView

    init(in window: NSWindow) throws {
        let content = try #require(window.contentView), all = find(PointerView.self, in: content)
        #expect(all.count == 1, "a window tracks the pointer once, however much of it hears it")
        (self.window, track) = (window, try #require(all.first))
    }

    /// At `x`, `down` from the top left.
    func go(_ x: CGFloat, _ down: CGFloat) throws {
        let at = NSPoint(x: x, y: window.contentLayoutRect.height - down)
        track.mouseMoved(with: try #require(NSEvent.mouseEvent(with: .mouseMoved, location: at, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0)))
    }

    func leave() {
        NSEvent.enterExitEvent(with: .mouseExited, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil).map(track.mouseExited)
    }
}
