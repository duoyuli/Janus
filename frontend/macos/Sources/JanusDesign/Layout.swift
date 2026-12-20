import AppKit
import SwiftUI

/// A main column with a side column beside it when the window is wide enough, and below it when
/// not, so the main column never gets squeezed into a strip.
package struct AdaptiveColumns: Layout {
    var side: CGFloat = 300
    var minMain: CGFloat = 540
    var spacing: CGFloat = 16
    package init(side: CGFloat = 300, minMain: CGFloat = 540, spacing: CGFloat = 16) {
        self.side = side
        self.minMain = minMain
        self.spacing = spacing
    }

    private func wide(_ width: CGFloat) -> Bool { width >= minMain + spacing + side }

    package func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard subviews.count == 2 else { return .zero }
        let w = proposal.width ?? (minMain + spacing + side)
        if wide(w) {
            let m = subviews[0].sizeThatFits(.init(width: w - side - spacing, height: nil))
            let s = subviews[1].sizeThatFits(.init(width: side, height: nil))
            return CGSize(width: w, height: max(m.height, s.height))
        }
        let m = subviews[0].sizeThatFits(.init(width: w, height: nil))
        let s = subviews[1].sizeThatFits(.init(width: w, height: nil))
        return CGSize(width: w, height: m.height + spacing + s.height)
    }

    package func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        if wide(b.width) {
            subviews[0].place(at: b.origin, proposal: .init(width: b.width - side - spacing, height: nil))
            subviews[1].place(at: CGPoint(x: b.maxX - side, y: b.minY), proposal: .init(width: side, height: nil))
        } else {
            let m = subviews[0].sizeThatFits(.init(width: b.width, height: nil))
            subviews[0].place(at: b.origin, proposal: .init(width: b.width, height: nil))
            subviews[1].place(at: CGPoint(x: b.minX, y: b.minY + m.height + spacing), proposal: .init(width: b.width, height: nil))
        }
    }
}

/// Content at its own height while the page has room for it, scrolling inside when it does not:
/// a part of a page beside the conversation (a request waiting above the composer, the plan, the
/// messages not sent yet) must never push the page past the window. Its height is what the content
/// measures inside the scroll view, so the room the page gives it never feeds back into it; the
/// page's stack then gives it at most a fair share of the room left, the conversation the rest.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#constraints
package struct Yielding<Content: View>: View {
    @ViewBuilder var content: Content
    @Local private var height: CGFloat = 0
    package init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    package var body: some View {
        ScrollView {
            content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(minHeight: min(height, 80), maxHeight: height)
    }
}

extension View {
    /// A page in the main window's detail column: it fills the column, and the column, not the
    /// page, says how small the window may get. Text that sizes to its content (`Note`, a
    /// card's `fixedSize` lines) measures one character a line when the window works out its
    /// minimum size at zero width, and that height became the window's: the page and the sidebar
    /// were laid out taller than the window and centred, so the page's title, its composer and
    /// the sidebar's rows went out of view. The window keeps its own minimum (`JanusApp`). A page
    /// that really is taller than the column there keeps its top in view and runs past the bottom.
    package func detailPage() -> some View {
        frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity, alignment: .top)
    }

    /// The root of a window (the main one, `AppWindows`): `least` is its smallest size, whatever its
    /// content measures, for the same reason as `detailPage`.
    package func windowRoot(least: CGSize) -> some View {
        detailPage().frame(minWidth: least.width, minHeight: least.height)
    }
}

/// The windows of one kind beside the main one (documents, diffs under review), one per `key`:
/// opening one again shows the new content in it and brings it forward. Every window but the main
/// one is made here, so its smallest size is `least`, never what its content measures: the window
/// works out its minimum at zero width, where text that sizes to its content stands one character
/// a line (`detailPage`). The content is laid out at `least` or more, and runs past the bottom if it
/// is taller there.
@MainActor
package final class AppWindows {
    private var windows: [String: NSWindow] = [:]
    private let size: CGSize
    private let least: CGSize
    private let autosave: String

    package init(size: CGSize, least: CGSize, autosave: String) {
        self.size = size
        self.least = least
        self.autosave = autosave
    }

    /// The window for `key` showing `content`, brought forward; `made` sets up a new one before it shows.
    package func show(_ key: String, title: String, _ content: some View, made: (NSWindow) -> Void = { _ in }) {
        let view = NSHostingView(rootView: content.windowRoot(least: least))
        if let w = windows[key] {
            w.contentView = view
            w.makeKeyAndOrderFront(nil)
            return
        }
        let w = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
        w.title = title
        w.isReleasedWhenClosed = false
        w.contentView = view
        made(w)
        w.setFrameAutosaveName(autosave)
        if windows.isEmpty { w.center() }
        windows[key] = w
        w.makeKeyAndOrderFront(nil)
    }
}
