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

    /// How many make a block. The slowest step of a scroll is shortest with so many (1.5 ms): with half or twice as many it
    /// takes 1.9 ms, with forty 2.1.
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
            drawAgain()
        }
    }
    var comment: ((Int) -> Void)?
    var copy: (String) -> Void = { _ in }

    /// A line laid out for `wide`: its words, in as many lines as they take, how far down it starts, how tall it is.
    private struct Row { let words: [CTLine], top: CGFloat, height: CGFloat }
    private var rows: [Row] = []
    private var wide: CGFloat = 0
    /// The line under the pointer, the one pressed, and the one the keys are on.
    private(set) var lit: Int? { didSet { if lit != oldValue { drawAgain() } } }
    private var pressed: Int? { didSet { if pressed != oldValue { drawAgain() } } }
    private var at = 0
    /// The lines as VoiceOver reads them, made when it asks.
    private var said: [LineElement]?

    private static let number: CGFloat = 34, words: CGFloat = 42, end: CGFloat = 8, room: CGFloat = 1.5

    override var isFlipped: Bool { true }

    /// A block is drawn whole as it comes into view, in the plain colours it has. AppKit's own layer takes each strip that is
    /// scrolled into view as it comes, in colours twice as deep.
    override func makeBackingLayer() -> CALayer {
        let layer = CALayer()
        layer.contentsFormat = .RGBA8Uint
        layer.contentsScale = window?.backingScaleFactor ?? 1
        layer.setNeedsDisplay()
        return layer
    }

    private func drawAgain() { layer?.setNeedsDisplay() }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        layer?.contentsScale = window?.backingScaleFactor ?? 1
        drawAgain()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        drawAgain()
    }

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
        let room = Double(max(1, width - Self.words - Self.end))
        rows = lines.map { l in
            let text = NSAttributedString(string: Self.marked(l), attributes: Self.look)
            let setter = CTTypesetterCreateWithAttributedString(text)
            var words: [CTLine] = [], from = 0
            repeat {
                let n = CTTypesetterSuggestLineBreak(setter, from, room)
                words.append(CTTypesetterCreateLine(setter, CFRange(location: from, length: n)))
                from += max(1, n)
            } while from < text.length
            let height = CGFloat(words.count) * Self.tall + 2 * Self.room
            defer { top += height }
            return Row(words: words, top: top, height: height)
        }
    }

    /// The colour comes from where it is drawn: the look may change, the lines laid out stay.
    private static let look: [NSAttributedString.Key: Any] = [.font: Typeface.code, .init(kCTForegroundColorFromContextAttributeName as String): true]
    /// How tall a line of text is, and how far down in it the letters stand.
    private static let tall = ceil(Typeface.code.ascender - Typeface.code.descender + Typeface.code.leading), stands = round(Typeface.code.ascender)

    private static func marked(_ l: DiffFile.Line) -> String {
        (l.kind == .added ? "+ " : l.kind == .removed ? "− " : "  ") + l.text
    }

    private static func numbered(_ l: DiffFile.Line) -> String { (l.new ?? l.old).map(String.init) ?? "" }

    private func frame(of n: Int) -> NSRect { NSRect(x: 0, y: rows[n].top, width: bounds.width, height: rows[n].height) }

    private func row(at place: NSPoint) -> Int? { rows.firstIndex { $0.top <= place.y && place.y < $0.top + $0.height } }

    override func draw(_ dirty: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        if bounds.width != wide { lay(out: bounds.width) }
        let ground = Self.ground(nil), added = Self.ground(.add), removed = Self.ground(.del)
        let ink = NSColor(Color.ink).cgColor, dim = NSColor(Color.dim).cgColor, faint = NSColor(Color.faint).cgColor
        // Core Text draws upwards.
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        for (n, row) in rows.enumerated() {
            let l = lines[n]
            context.setFillColor(l.kind == .added ? added : l.kind == .removed ? removed : ground)
            context.fill(frame(of: n))
            if n == lit || n == pressed {
                context.setFillColor(ink.copy(alpha: n == pressed ? 0.1 : 0.05) ?? ink)
                context.fill(frame(of: n))
            }
            var down = row.top + Self.room + Self.stands
            let number = CTLineCreateWithAttributedString(NSAttributedString(string: Self.numbered(l), attributes: Self.look))
            context.setFillColor(l.kind == .context ? faint : dim)
            context.textPosition = CGPoint(x: Self.number - CTLineGetTypographicBounds(number, nil, nil, nil), y: down)
            CTLineDraw(number, context)
            context.setFillColor(l.kind == .context ? dim : ink)
            for line in row.words {
                context.textPosition = CGPoint(x: Self.words, y: down)
                CTLineDraw(line, context)
                down += Self.tall
            }
        }
    }

    /// What a line lies on: the base, under a tint where it changed. Mixed here, so that it is filled once.
    private static func ground(_ tint: Color?) -> CGColor {
        let base = NSColor(Color.base).usingColorSpace(.sRGB) ?? .white, over = tint.flatMap { NSColor($0).usingColorSpace(.sRGB) } ?? base
        func mix(_ a: CGFloat, _ b: CGFloat) -> CGFloat { a * 0.88 + b * 0.12 }
        return CGColor(srgbRed: mix(base.redComponent, over.redComponent), green: mix(base.greenComponent, over.greenComponent), blue: mix(base.blueComponent, over.blueComponent), alpha: 1)
    }

    override func setFrameSize(_ size: NSSize) {
        if size != frame.size { drawAgain() }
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
