import AppKit
import SwiftUI

/// Code as it is written, in its colors, selectable as a whole, as large as all of it. A text view of AppKit's: SwiftUI's `Text` lays
/// out all its colors anew at every change, a fifth of a second for a thousand lines; this one only what is new at the end.
struct CodeView: NSViewRepresentable {
    let text: String
    let language: String

    func makeNSView(context: Context) -> CodeTextView { CodeTextView() }
    func updateNSView(_ view: CodeTextView, context: Context) { view.show(text, language) }
    func sizeThatFits(_ proposal: ProposedViewSize, nsView: CodeTextView, context: Context) -> CGSize? { nsView.size }
}

final class CodeTextView: NSTextView {
    /// Nil until something is shown.
    private var language: String?
    private(set) var size = CGSize.zero
    // A view does not keep what its text is laid out from.
    private let storage = NSTextStorage()

    init() {
        let layout = NSLayoutManager(), lines = NSTextContainer(size: NSSize(width: CGFloat(1 << 20), height: CGFloat.greatestFiniteMagnitude))
        lines.lineFragmentPadding = 0
        storage.addLayoutManager(layout)
        layout.addTextContainer(lines)
        super.init(frame: .zero, textContainer: lines)
        (isEditable, isSelectable, drawsBackground, isVerticallyResizable, usesFontPanel, textContainerInset) = (false, true, false, false, false, .zero)
        typingAttributes = Self.plain
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not from a nib") }

    private static let plain: [NSAttributedString.Key: Any] = [.font: Typeface.code, .foregroundColor: NSColor(Color.ink)]
    private static let colors = CodeColors.colors.mapValues { NSColor($0) }

    /// The widest of the lines that are whole.
    private var widest: CGFloat = 0

    func show(_ text: String, _ language: String) {
        guard let layoutManager, text != string || language != self.language else { return }
        // The lines that were whole are read as before: they stay, and so does what is selected in them.
        let old = string as NSString, lineStart = old.range(of: "\n", options: .backwards).location
        let kept = language == self.language && lineStart != NSNotFound && text.utf16.starts(with: old.substring(to: lineStart + 1).utf16) ? lineStart + 1 : 0
        self.language = language
        let end = NSAttributedString(string: (text as NSString).substring(from: kept), attributes: Self.plain)
        storage.replaceCharacters(in: NSRange(location: kept, length: storage.length - kept), with: end)
        // Colors that are not part of the text: it is laid out without them.
        for run in CodeColors.runs(text, language: language).reversed() {
            guard run.location >= kept else { break }
            if let color = Self.colors[run.mark] { layoutManager.addTemporaryAttribute(.foregroundColor, value: color, forCharacterRange: NSRange(location: run.location, length: run.length)) }
        }
        measure(from: kept, layoutManager)
    }

    private func measure(from kept: Int, _ layoutManager: NSLayoutManager) {
        if kept == 0 { widest = 0 }
        let last = NSMaxRange((string as NSString).range(of: "\n", options: .backwards))
        var width: CGFloat = 0, height: CGFloat = 0
        layoutManager.enumerateLineFragments(forGlyphRange: layoutManager.glyphRange(forCharacterRange: NSRange(location: kept, length: storage.length - kept), actualCharacterRange: nil)) { [self] line, used, _, glyphs, _ in
            (width, height) = (max(width, used.maxX), line.maxY)
            if layoutManager.characterIndexForGlyph(at: glyphs.location) < last { widest = max(widest, used.maxX) }
        }
        // After a line's end stands an empty one.
        if layoutManager.extraLineFragmentTextContainer != nil { height = layoutManager.extraLineFragmentRect.maxY }
        size = CGSize(width: ceil(max(widest, width)), height: ceil(height))
    }

    /// As with the text around it, what was selected is let go of with a click elsewhere.
    override func resignFirstResponder() -> Bool {
        setSelectedRange(NSRange(location: selectedRange().location, length: 0))
        return super.resignFirstResponder()
    }
}
