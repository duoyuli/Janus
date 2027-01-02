import AppKit
import JanusBase
import JanusDesign
import SwiftUI

/// What the driver learns from the views (`Probes`), for `state` and `click`: where the
/// conversation's rows are within its visible area, where the main window lays out its sidebar and
/// its page, and the buttons on screen by their accessibility label.
package final class DriverProbes: Probes {
    package let places: Bool

    package init(places: Bool = true) { self.places = places }

    // MARK: The conversation

    /// Where each built row is (0 to the visible height): a test checks that rows do not overlap
    /// and that the newest one is in view. A lazy list keeps rows scrolled out of view, so a row
    /// can still be where it was last.
    private var rows: [Int: CGRect] = [:]
    /// Each row's place in the conversation, top first.
    private var order: [Int: Int] = [:]
    private var visible: CGRect = .zero
    private var content: CGFloat = 0
    /// The margin over the rows, which their places are measured from under.
    private var above: CGFloat = 0
    private var following = true
    /// Where the view was each time it moved or the content changed size, oldest first, with the
    /// time (ms), the content's height and whether it was following: a view that bounces while it
    /// follows a reply that only grows shows here as an offset that goes back up.
    private var trail: [(at: Double, offset: CGFloat, content: CGFloat, following: Bool)] = []

    package func sessionRow(_ id: Int, order: Int, at frame: CGRect?) {
        rows[id] = frame
        if frame != nil { self.order[id] = order }
    }

    /// How far down the conversation, its margin with it, the middle of a row built is.
    func middle(row id: Int) -> CGFloat? { rows[id].map { $0.midY + above } }

    package func sessionScrolled(visible: CGRect, content: CGFloat, above: CGFloat) {
        self.visible = visible
        self.content = content
        self.above = above
        trail.append((L.nowMs(), visible.minY, content, following))
        if trail.count > 600 { trail.removeFirst(trail.count - 600) }
    }

    package func sessionFollowing(_ on: Bool) { following = on }

    private var going: String?

    package func sessionGoing(_ words: String?) { going = words }

    /// The conversation for `state` (`conversation`): rows in the conversation's order (a row's id is
    /// its first event's sequence number, negative for a turn's own rows).
    var conversation: JSON {
        let built = rows.sorted { (order[$0.key] ?? 0) < (order[$1.key] ?? 0) }
        let trail = JSON.array(trail.map { JSON.array([JSON(Int($0.at)), JSON(Int($0.offset.rounded())), JSON(Int($0.content.rounded())), .bool($0.following)]) })
        return ["following": .bool(following), "going": going.map { JSON($0) } ?? .null, "content": JSON(Int(content.rounded())), "trail": trail,
                "offset": JSON(Int(visible.minY.rounded())), "height": JSON(Int(visible.height.rounded())),
                "rows": JSON.array(built.map { ["id": JSON($0.key), "top": JSON(Int(($0.value.minY + above).rounded())), "bottom": JSON(Int(($0.value.maxY + above).rounded()))] })]
    }

    // MARK: The main window

    /// Where the main window's sidebar and the page in its detail column are laid out, in the
    /// window's coordinates: a page whose minimum size became the window's laid both out taller
    /// than the window.
    private var frames: [PagePart: CGRect] = [:]

    package func page(_ part: PagePart, at frame: CGRect) { frames[part] = frame }

    /// Where the sidebar's list is, in the window.
    var list: CGRect { frames[.list] ?? .zero }

    /// The main window's layout for `state` (`mainLayout`), with the window's content size.
    var mainLayout: JSON {
        func rect(_ r: CGRect?) -> JSON {
            guard let r else { return .null }
            return ["x": JSON(Int(r.minX.rounded())), "y": JSON(Int(r.minY.rounded())), "width": JSON(Int(r.width.rounded())), "height": JSON(Int(r.height.rounded()))]
        }
        let main = NSApp.windows.first { $0.isVisible && $0.canBecomeMain && !$0.isSheet }
        // The open sheet in the same coordinates: `click-at` presses what is on it.
        let sheet = main.flatMap { main in main.attachedSheet.map { CGRect(x: $0.frame.minX - main.frame.minX, y: main.frame.maxY - $0.frame.maxY, width: $0.frame.width, height: $0.frame.height) } }
        return ["window": rect(main?.contentView?.bounds), "sidebar": rect(frames[.sidebar]), "page": rect(frames[.page]), "sheet": rect(sheet)]
    }

    // MARK: What opens over a composer

    private var composers: [String: CGRect] = [:]

    package func composer(_ session: String, at frame: CGRect?) { composers[session] = frame }

    /// Where the open popover (its content, without the arrow) and the composer of `session` are on
    /// the screen, from its top left corner, with the main window and the part of the screen a window
    /// may use, for `state` (`panelLayout`): a popover is a window of its own, so nothing in the main
    /// one says whether it covers the composer. Null while no popover is open.
    func panelLayout(_ session: String) -> JSON {
        guard let main = NSApp.windows.first(where: { $0.isVisible && $0.canBecomeMain && !$0.isSheet }), let page = main.contentView, let screen = main.screen,
              let popover = Self.popover, let shown = popover.contentViewController?.view ?? popover.contentView, let composer = composers[session] else { return .null }
        let top = NSScreen.screens[0].frame.maxY
        func rect(_ r: CGRect) -> JSON {
            ["left": JSON(Int((r.minX).rounded())), "right": JSON(Int((r.maxX).rounded())), "top": JSON(Int((top - r.maxY).rounded())), "bottom": JSON(Int((top - r.minY).rounded()))]
        }
        return ["popover": rect(popover.convertToScreen(shown.convert(shown.bounds, to: nil))), "popoverWindow": rect(popover.frame),
                "composer": rect(main.convertToScreen(page.convert(composer, to: nil))), "window": rect(main.frame), "screen": rect(screen.visibleFrame)]
    }

    /// The window of the popover open over the main window; of one opened from another, the one on top.
    static var popover: NSWindow? {
        func isPopover(_ w: NSWindow) -> Bool { w.isVisible && String(describing: type(of: w)).contains("Popover") }
        let open = NSApp.windows.filter(isPopover)
        return open.first { !($0.childWindows ?? []).contains(where: isPopover) } ?? open.first
    }

    // MARK: Buttons

    /// The buttons a scenario clicks, by label and then by button, for `click <label>` to run what a
    /// click on one runs. Not a synthesized mouse click: SwiftUI builds no accessibility elements in
    /// its own process until an assistive app asks, and the test's windows, out of the way and
    /// never key (`QuietWindows`), take a click as the one that brings them forward. Two buttons
    /// can share a label (a goal's picture in the run's header and in the lead's first line), and
    /// one leaving the screen takes only its own out. A lazy list keeps rows it scrolled out of
    /// view, so each says whether it is in view (one outside a scroll view always is).
    private(set) var buttons: [String: [UUID: (inView: Bool, action: () -> Void)]] = [:]

    package func button(_ label: String, id: UUID, action: (() -> Void)?) {
        if let action {
            buttons[label, default: [:]][id] = (true, action)
        } else {
            buttons[label]?[id] = nil
            if buttons[label]?.isEmpty == true { buttons[label] = nil }
        }
    }

    package func button(_ label: String, id: UUID, inView: Bool) { buttons[label]?[id]?.inView = inView }

    /// The labels of the buttons on screen, for `state` (`clickable`).
    var clickable: [String] { buttons.keys.sorted() }

    /// Runs the button labelled `label`, the one in view when there are two, once there is one
    /// (up to two seconds).
    func click(_ label: String) async {
        for _ in 0..<20 {
            if let all = buttons[label]?.values, let button = all.first(where: \.inView) ?? all.first { button.action(); return }
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
    }
}
