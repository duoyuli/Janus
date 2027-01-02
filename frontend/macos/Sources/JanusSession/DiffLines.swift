import AppKit
import JanusBase
import JanusDesign
import JanusWire
import SwiftUI

/// Some lines of a diff one under the other, drawn by one view: a click on a line writes a comment on it, a right click
/// copies it. Each line as SwiftUI views of its own (a number, the words, the ground of what changed, a button over them)
/// took a few milliseconds to come into view, and a swipe brings in several of them a frame.
struct DiffLines: NSViewRepresentable {
    let lines: [DiffFile.Line]
    /// What is written on a line, by its id, still reaches someone; nil when it does not.
    let comment: ((Int) -> Void)?
    let copy: (String) -> Void

    /// So few that a block comes into view within a frame, so many that there are few views.
    static let most = 10

    func makeNSView(context: Context) -> DiffLinesView { DiffLinesView() }

    func updateNSView(_ view: DiffLinesView, context: Context) {
        if view.lines != lines { view.lines = lines }
        (view.comment, view.copy) = (comment, copy)
        view.toolTip = comment == nil ? nil : L.text("对这一行写评论")
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView view: DiffLinesView, context: Context) -> CGSize? {
        guard let width = proposal.width, width.isFinite, width > 0 else { return nil }
        return CGSize(width: width, height: view.height(at: width))
    }
}

final class DiffLinesView: PointerView {
    var lines: [DiffFile.Line] = [] {
        didSet {
            (wide, lit, pressed, said) = (0, nil, nil, nil)
            at = min(at, max(0, lines.count - 1))
            needsDisplay = true
        }
    }
    var comment: ((Int) -> Void)?
    var copy: (String) -> Void = { _ in }

    /// A line laid out for `wide`: its words, how far down it starts, how tall it is.
    private struct Row { let words: CTFrame, top: CGFloat, height: CGFloat }
    private var rows: [Row] = []
    private var wide: CGFloat = 0
    /// The line under the pointer, the one pressed, and the one the keys are on.
    private(set) var lit: Int? { didSet { if lit != oldValue { redraw(lit, oldValue) } } }
    private var pressed: Int? { didSet { if pressed != oldValue { redraw(pressed, oldValue) } } }
    private var at = 0
    /// The lines as VoiceOver reads them, made when it asks.
    private var said: [LineElement]?

    private static let number: CGFloat = 34, words: CGFloat = 42, end: CGFloat = 8, room: CGFloat = 1.5

    override var isFlipped: Bool { true }
    override var isOpaque: Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    // MARK: Laid out and drawn

    func height(at width: CGFloat) -> CGFloat {
        if width != wide { lay(out: width) }
        return rows.last.map { $0.top + $0.height } ?? 0
    }

    private func lay(out width: CGFloat) {
        wide = width
        var top: CGFloat = 0
        rows = lines.map { l in
            let text = NSAttributedString(string: Self.marked(l), attributes: Self.look)
            let setter = CTFramesetterCreateWithAttributedString(text)
            let room = CGSize(width: max(1, width - Self.words - Self.end), height: .greatestFiniteMagnitude)
            let tall = ceil(CTFramesetterSuggestFrameSizeWithConstraints(setter, CFRange(), nil, room, nil).height)
            let words = CTFramesetterCreateFrame(setter, CFRange(), CGPath(rect: CGRect(x: 0, y: 0, width: room.width, height: tall), transform: nil), nil)
            defer { top += tall + 2 * Self.room }
            return Row(words: words, top: top, height: tall + 2 * Self.room)
        }
    }

    /// The colour comes from where it is drawn: the look may change, the lines laid out stay.
    private static let look: [NSAttributedString.Key: Any] = [.font: Typeface.code, .init(kCTForegroundColorFromContextAttributeName as String): true]

    private static func marked(_ l: DiffFile.Line) -> String {
        (l.kind == .added ? "+ " : l.kind == .removed ? "− " : "  ") + l.text
    }

    private static func numbered(_ l: DiffFile.Line) -> String { (l.new ?? l.old).map(String.init) ?? "" }

    private func frame(of n: Int) -> NSRect { NSRect(x: 0, y: rows[n].top, width: bounds.width, height: rows[n].height) }

    private func row(at place: NSPoint) -> Int? { rows.firstIndex { $0.top <= place.y && place.y < $0.top + $0.height } }

    private func redraw(_ rows: Int?...) {
        for n in rows.compactMap({ $0 }) where self.rows.indices.contains(n) { setNeedsDisplay(frame(of: n)) }
    }

    override func draw(_ dirty: NSRect) {
        NSColor(Color.base).setFill()
        bounds.fill()
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        if bounds.width != wide { lay(out: bounds.width) }
        for (n, row) in rows.enumerated() where row.top < dirty.maxY && row.top + row.height > dirty.minY {
            let l = lines[n]
            if l.kind != .context {
                NSColor(l.kind == .added ? Color.add : .del).withAlphaComponent(0.12).setFill()
                frame(of: n).fill(using: .sourceOver)
            }
            if n == lit || n == pressed {
                NSColor(Color.ink).withAlphaComponent(n == pressed ? 0.1 : 0.05).setFill()
                frame(of: n).fill(using: .sourceOver)
            }
            context.saveGState()
            // Core Text draws upwards.
            context.translateBy(x: 0, y: row.top + row.height - Self.room)
            context.scaleBy(x: 1, y: -1)
            context.textMatrix = .identity
            let number = CTLineCreateWithAttributedString(NSAttributedString(string: Self.numbered(l), attributes: Self.look))
            var first = CGPoint.zero
            if CFArrayGetCount(CTFrameGetLines(row.words)) > 0 { CTFrameGetLineOrigins(row.words, CFRange(location: 0, length: 1), &first) }
            NSColor(Color.faint(on: l.kind != .context)).setFill()
            context.textPosition = CGPoint(x: Self.number - CTLineGetTypographicBounds(number, nil, nil, nil), y: first.y)
            CTLineDraw(number, context)
            NSColor(l.kind == .context ? Color.dim : .ink).setFill()
            context.translateBy(x: Self.words, y: 0)
            CTFrameDraw(row.words, context)
            context.restoreGState()
        }
    }

    override func setFrameSize(_ size: NSSize) {
        if size != frame.size { needsDisplay = true }
        super.setFrameSize(size)
    }

    // MARK: The pointer

    override func pointer(at place: NSPoint?) { lit = place.flatMap(row) }

    /// Scrolled under a pointer that rests: another line of this block may be under it.
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        guard lit != nil, let window else { return }
        let place = convert(window.mouseLocationOutsideOfEventStream, from: nil)
        if visibleRect.contains(place) { lit = row(at: place) }
    }

    override func mouseDown(with event: NSEvent) { pressed = comment == nil ? nil : row(at: convert(event.locationInWindow, from: nil)) }

    override func mouseUp(with event: NSEvent) {
        let on = pressed
        pressed = nil
        if let on, row(at: convert(event.locationInWindow, from: nil)) == on { comment?(lines[on].id) }
    }

    override func menu(for event: NSEvent) -> NSMenu? { row(at: convert(event.locationInWindow, from: nil)).map(menu) }

    fileprivate func menu(of n: Int) -> NSMenu {
        let menu = NSMenu(), item = NSMenuItem(title: L.text("复制这一行"), action: #selector(copyLine), keyEquivalent: "")
        (item.target, item.representedObject) = (self, lines[n].text)
        menu.addItem(item)
        return menu
    }

    @objc private func copyLine(_ item: NSMenuItem) { if let text = item.representedObject as? String { copy(text) } }

    // MARK: The keyboard

    /// With the keyboard moving between all controls, as a button; a click leaves the cursor where it is.
    override var acceptsFirstResponder: Bool {
        comment != nil && !rows.isEmpty && NSApp.isFullKeyboardAccessEnabled && NSApp.currentEvent?.type != .leftMouseDown
    }

    override func keyDown(with event: NSEvent) {
        switch event.keyCode {
        case 125 where at + 1 < rows.count: at += 1; moved()
        case 126 where at > 0: at -= 1; moved()
        case 125: window?.selectNextKeyView(nil)
        case 126: window?.selectPreviousKeyView(nil)
        case 36, 49: if rows.indices.contains(at) { comment?(lines[at].id) }
        default: super.keyDown(with: event)
        }
    }

    private func moved() {
        noteFocusRingMaskChanged()
        scrollToVisible(frame(of: at))
    }

    override var focusRingMaskBounds: NSRect { rows.indices.contains(at) ? frame(of: at) : .zero }
    override func drawFocusRingMask() { focusRingMaskBounds.fill() }

    // MARK: VoiceOver

    override func isAccessibilityElement() -> Bool { false }
    override func accessibilityRole() -> NSAccessibility.Role? { .group }

    override func accessibilityChildren() -> [Any]? {
        if said == nil { said = lines.indices.map { LineElement($0, of: self) } }
        return said
    }

    /// A line: what it says, pressed as a button while comments are taken, and its menu.
    private final class LineElement: NSAccessibilityElement {
        private weak var view: DiffLinesView?
        private let n: Int

        init(_ n: Int, of view: DiffLinesView) {
            (self.n, self.view) = (n, view)
            super.init()
            setAccessibilityParent(view)
            setAccessibilityLabel(numbered(view.lines[n]) + " " + marked(view.lines[n]))
        }

        override func accessibilityRole() -> NSAccessibility.Role? { view?.comment == nil ? .staticText : .button }
        override func accessibilityHelp() -> String? { view?.toolTip }

        override func accessibilityFrame() -> NSRect {
            guard let view, let window = view.window, view.rows.indices.contains(n) else { return .zero }
            return window.convertToScreen(view.convert(view.frame(of: n), to: nil))
        }

        override func accessibilityPerformPress() -> Bool {
            guard let view, let comment = view.comment, view.lines.indices.contains(n) else { return false }
            comment(view.lines[n].id)
            return true
        }

        override func accessibilityPerformShowMenu() -> Bool {
            guard let view, view.rows.indices.contains(n) else { return false }
            return view.menu(of: n).popUp(positioning: nil, at: NSPoint(x: DiffLinesView.words, y: view.frame(of: n).maxY), in: view)
        }
    }
}
