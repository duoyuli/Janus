import AppKit
import SwiftUI

extension View {
    /// Hears the pointer come over this view and leave it, in place of SwiftUI's own `onHover`. One `onHover`
    /// anywhere in a window has SwiftUI ask every view of it again what lies under the pointer whenever anything
    /// is laid out, which each step of a scroll is: a page with one took three times as long over a step as the
    /// same page with none. AppKit tracks the areas itself, and tells only who the pointer came to.
    package func onPointer(perform told: @escaping (Bool) -> Void) -> some View {
        background(PointerArea(told: told).accessibilityHidden(true))
    }

    /// Keeps the pointer from what this view lies over, where that takes up the same place in the window.
    package func overOthers() -> some View { background(PointerCover().accessibilityHidden(true)) }
}

private struct PointerArea: NSViewRepresentable {
    let told: (Bool) -> Void

    func makeNSView(context: Context) -> HearingView { HearingView() }
    func updateNSView(_ view: HearingView, context: Context) { view.told = told }

    final class HearingView: PointerView {
        var told: (Bool) -> Void = { _ in }
        private var inside = false

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func pointer(at place: NSPoint?) {
            guard (place != nil) != inside else { return }
            inside.toggle()
            told(inside)
        }
    }
}

private struct PointerCover: NSViewRepresentable {
    func makeNSView(context: Context) -> PointerCoverView { PointerCoverView() }
    func updateNSView(_ view: PointerCoverView, context: Context) {}
}

/// What `overOthers()` puts behind a view: it only says where that is.
private final class PointerCoverView: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// A view that is told where on it the pointer is.
open class PointerView: NSView {
    /// What lies over this view, looked for as the pointer comes in.
    private var covers: [PointerCoverView] = []

    public override init(frame: NSRect) {
        super.init(frame: frame)
        // What is seen of a view that does not clip reaches past it, as far as what it scrolls in: it hears the pointer
        // there, and draws that much again at every step.
        clipsToBounds = true
    }

    public required init?(coder: NSCoder) { nil }

    /// The pointer is at `place` now, or left: also for what lies over this view (`overOthers()`).
    open func pointer(at place: NSPoint?) {}

    open override func updateTrackingAreas() {
        super.updateTrackingAreas()
        // A tooltip has an area of its own.
        if !trackingAreas.contains(where: { $0.owner === self && $0.options.contains(.mouseMoved) }) {
            addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect], owner: self))
        }
    }

    open override func mouseEntered(with event: NSEvent) {
        covers = window?.contentView.map { Self.covers(in: $0, over: self) } ?? []
        look(event.locationInWindow)
    }

    open override func mouseMoved(with event: NSEvent) { look(event.locationInWindow) }
    open override func mouseExited(with event: NSEvent) { pointer(at: nil) }

    private func look(_ at: NSPoint) {
        pointer(at: covers.contains { $0.window === window && $0.convert($0.bounds, to: nil).contains(at) } ? nil : convert(at, from: nil))
    }

    /// The covers in front of `view`: those that come after it where the window is drawn in order.
    private static func covers(in content: NSView, over view: NSView) -> [PointerCoverView] {
        var found: [PointerCoverView] = []
        func gather(_ v: NSView) {
            if let cover = v as? PointerCoverView { found.append(cover) } else { v.subviews.forEach(gather) }
        }
        var at = view
        while at !== content, let parent = at.superview {
            if let i = parent.subviews.firstIndex(of: at) { parent.subviews[(i + 1)...].forEach(gather) }
            at = parent
        }
        return found
    }
}
