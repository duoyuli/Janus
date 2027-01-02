import AppKit
import JanusBase
import SwiftUI

/// A conversation with a panel beside it. In a narrow page the panel lies over the conversation;
/// made `full` it takes the whole page, the conversation kept as it was under it, out of
/// reach of the pointer and the keys.
package struct PanelBeside<Main: View, Panel: View>: View {
    /// How wide the page is.
    let width: CGFloat
    let open: Bool
    let full: Bool
    /// How wide the panel's own tabs need it, for a panel whose words are longer in some languages.
    let fits: CGFloat
    let main: Main
    let panel: Panel

    package init(width: CGFloat, open: Bool, full: Bool, fits: CGFloat = 0, @ViewBuilder main: () -> Main, @ViewBuilder panel: () -> Panel) {
        self.width = width
        self.open = open
        self.full = full
        self.fits = fits
        self.main = main()
        self.panel = panel()
    }

    package var body: some View {
        let narrow = PanelRoom.narrow(width), side = PanelRoom.side(width, fits: fits), covered = open && full
        ZStack(alignment: .trailing) {
            main.frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.trailing, open && !narrow ? side + 6 : 0)
                .opacity(covered ? 0 : 1).disabled(covered).accessibilityHidden(covered)
            if open {
                panel.frame(width: full ? width : side).overOthers()
                    .shadow(color: .black.opacity(narrow && !full ? 0.28 : 0), radius: 22, y: 6)
            }
        }
    }
}

package enum PanelRoom {
    /// With less room than this, the panel goes over the conversation.
    static let least: CGFloat = 820
    /// The panel is never narrower than this beside the conversation.
    private static let slimmest: CGFloat = 412
    /// What the conversation keeps when the panel is made wider for its tabs (`fits`).
    private static let conversation: CGFloat = 480
    /// The longest lines of what a panel shows as text, however wide it is made.
    package static let text: CGFloat = 880

    package static func narrow(_ page: CGFloat) -> Bool { page < least }
    static func side(_ page: CGFloat, fits: CGFloat = 0) -> CGFloat {
        if narrow(page) { return min(max(480, fits), page) }
        return max(min(max(page * 0.44, slimmest), 520), min(fits, page - conversation))
    }
}

/// Makes the panel take the page, or puts it back beside the conversation.
package struct PanelFullButton: View {
    @Binding var full: Bool
    package init(full: Binding<Bool>) { _full = full }

    package var body: some View {
        IconButton(symbol: full ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right",
                   label: full ? L.text("还原，和对话并排（⌃⌘P）") : L.text("铺满页面，收起对话（⌃⌘P）"), size: .small, color: .dim) { full.toggle() }
    }
}

/// An edge the person drags sideways: `drag` hears how far the pointer is from where it was
/// pressed, `reset` a double click. An `NSView`, so a press on it near the top of the window moves
/// the edge and not the window.
package struct DragEdge: NSViewRepresentable {
    let begin: () -> Void
    let drag: (CGFloat) -> Void
    let reset: () -> Void

    package init(begin: @escaping () -> Void, drag: @escaping (CGFloat) -> Void, reset: @escaping () -> Void) {
        self.begin = begin
        self.drag = drag
        self.reset = reset
    }

    package func makeNSView(context: Context) -> EdgeView { EdgeView() }
    package func updateNSView(_ view: EdgeView, context: Context) { view.edge = self }

    package final class EdgeView: NSView {
        var edge: DragEdge?
        private var from: CGFloat?
        private var over = false { didSet { needsDisplay = true } }

        package override var mouseDownCanMoveWindow: Bool { false }
        package override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
        package override func resetCursorRects() { addCursorRect(bounds, cursor: .resizeLeftRight) }

        package override func updateTrackingAreas() {
            super.updateTrackingAreas()
            trackingAreas.forEach(removeTrackingArea)
            addTrackingArea(NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self))
        }

        package override func mouseEntered(with event: NSEvent) { over = true }
        package override func mouseExited(with event: NSEvent) { over = false }

        package override func mouseDown(with event: NSEvent) {
            if event.clickCount == 2 { edge?.reset(); return }
            from = event.locationInWindow.x
            edge?.begin()
        }

        package override func mouseDragged(with event: NSEvent) {
            if let from { edge?.drag(event.locationInWindow.x - from) }
        }

        package override func mouseUp(with event: NSEvent) {
            from = nil
            needsDisplay = true
        }

        package override func draw(_ dirtyRect: NSRect) {
            guard over || from != nil else { return }
            NSColor(Color.ink.opacity(0.18)).setFill()
            NSRect(x: bounds.maxX - 2, y: 0, width: 2, height: bounds.height).fill()
        }
    }
}

extension View {
    /// Esc on this page, for what nothing in it takes: whatever has the cursor, also nothing at all.
    /// `onExitCommand` hears it only while SwiftUI's own focus is inside, which neither a composer
    /// (an `NSTextView`) nor a page whose covered composer let go of the cursor has.
    package func onEsc(perform leave: (() -> Void)?) -> some View { modifier(EscKey(leave: leave)) }
}

private struct EscKey: ViewModifier {
    /// What Esc does as last drawn: a key's button keeps the action it was first given.
    @MainActor private final class Latest { var leave: (() -> Void)? }

    let leave: (() -> Void)?
    @Local private var latest = Latest()

    /// Whether an input method was composing where the cursor is, whose composition Esc gives up: an
    /// input method that leaves the key to the page must not cost the person the panel.
    private static func composition() -> Bool {
        guard let text = NSApp.windows.lazy.compactMap({ $0.firstResponder as? NSTextView }).first(where: { $0.hasMarkedText() }) else { return false }
        text.inputContext?.discardMarkedText()
        text.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        text.unmarkText()
        return true
    }

    func body(content: Content) -> some View {
        latest.leave = leave
        // Over the page, so what the page itself puts Esc on comes first.
        return content.overlay {
            if leave != nil {
                Button("") { [latest] in if !Self.composition() { latest.leave?() } }.keyboardShortcut(.escape, modifiers: []).buttonStyle(.plain)
                    .frame(width: 0, height: 0).opacity(0).allowsHitTesting(false).accessibilityHidden(true)
            }
        }
    }
}
