import AppKit
import JanusBase
import SwiftUI

/// Markdown in two sizes: a document read in its own window, and agent prose (messages, the
/// goal, the delivery summary) inside the run page. Both parse with `MDDoc`, so tables, code
/// blocks, quotes and nested lists look the same wherever an agent writes them.
// @project-doc docs/architecture/20261206-macos_screens.md#markdown_viewer
package struct MDStyle {
    let body: Font
    let code: Font
    let headings: [Font]
    /// Space between blocks.
    let spacing: CGFloat
    let lineSpacing: CGFloat
    /// Document headings rule off the top two levels and are `#fragment` targets.
    let document: Bool

    func heading(_ level: Int) -> Font { headings[min(max(level, 1), headings.count) - 1] }

    package static let document = MDStyle(
        body: .system(size: 14), code: .mono(12.5),
        headings: [.system(size: 26, weight: .bold), .system(size: 21, weight: .semibold), .system(size: 17, weight: .semibold),
                   .system(size: 15, weight: .semibold), .system(size: 14, weight: .semibold)],
        spacing: 14, lineSpacing: 3, document: true)

    /// Text on a page of the interface, in its own typeface.
    package static let page = MDStyle(
        body: .text, code: .mono, headings: [.section, .strong], spacing: 8, lineSpacing: 2, document: false)

    /// Headings stay close to the body size: a message is a few paragraphs, not a page.
    static let prose = MDStyle(
        body: .body, code: .mono,
        headings: [.title3.weight(.semibold), .headline, .headline, .body.weight(.semibold), .body.weight(.semibold)],
        spacing: 8, lineSpacing: 2, document: false)
}

/// Agent prose as Markdown. Absolute paths in links resolve to local files, which open in Janus
/// (`DocLinks`, set by the run page).
package struct MarkdownText: View {
    let text: String
    package init(text: String) {
        self.text = text
    }

    private static let root = URL(fileURLWithPath: "/")

    package var body: some View {
        MDBlocks(nodes: MD.blocks(text), base: Self.root, style: .prose)
            .selectable()
    }
}

/// Agent prose: its blocks for `MarkdownText`, and inline marks for one-line notes.
package enum MD {
    private static let oneLineList = regex(#"([：:。；;）)])\s+-\s+(?=\S)"#)
    private static let marks = regex(#"`([^`\n]+)`|\[([^\]\n]+)\]\(([^)\s]+)\)|\*\*([^*\n]+?)\*\*"#)

    /// Agents sometimes send a whole list on one line ("…： - a - b"); split it only then.
    static func prose(_ text: String) -> String {
        text.contains("\n") ? text : oneLineList.replacing(in: text, with: "$1\n- ")
    }

    /// The blocks of agent prose. A conversation draws its visible messages again on every
    /// event, so a message is parsed once and kept by its text; the cache is bounded.
    package static func blocks(_ text: String) -> [MDDoc.Node] {
        let key = text as NSString
        if let hit = parsed.object(forKey: key) { return hit.nodes }
        let nodes = MDDoc.parse(prose(text))
        parsed.setObject(Parsed(nodes), forKey: key, cost: text.utf16.count)
        return nodes
    }

    private final class Parsed {
        let nodes: [MDDoc.Node]
        init(_ nodes: [MDDoc.Node]) { self.nodes = nodes }
    }

    private static let parsed: NSCache<NSString, Parsed> = {
        let c = NSCache<NSString, Parsed>()
        c.countLimit = 500
        c.totalCostLimit = 8 << 20
        return c
    }()

    /// Inline marks of a one-line note (evidence, risks) as an AttributedString: bold, code, and
    /// local links shown as code. Drawn again on every update, so kept by its text.
    package static func inline(_ s: String) -> AttributedString {
        inlines.value(s) { marked(s) }
    }

    private static let inlines = AttributedCache()

    private static func marked(_ s: String) -> AttributedString {
        var out = AttributedString()
        let ns = s as NSString
        var pos = 0
        for m in marks.matches(in: s, range: NSRange(location: 0, length: ns.length)) {
            if m.range.location > pos { out += AttributedString(ns.substring(with: NSRange(location: pos, length: m.range.location - pos))) }
            if m.range(at: 1).location != NSNotFound {
                var c = AttributedString(ns.substring(with: m.range(at: 1)))
                c.font = .mono.weight(.regular)
                c.backgroundColor = Color.dim.opacity(0.12)
                out += c
            } else if m.range(at: 2).location != NSNotFound {
                let label = ns.substring(with: m.range(at: 2)), target = ns.substring(with: m.range(at: 3))
                var c = AttributedString(label)
                c.font = .mono
                c.backgroundColor = Color.dim.opacity(0.12)
                if target.hasPrefix("http"), let u = URL(string: target) { c.link = u } else if target.hasPrefix("/"), let u = URL(string: "file://" + (target.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? target)) { c.link = u }
                out += c
            } else if m.range(at: 4).location != NSNotFound {
                var c = AttributedString(ns.substring(with: m.range(at: 4)))
                c.inlinePresentationIntent = .stronglyEmphasized
                out += c
            }
            pos = m.range.location + m.range.length
        }
        if pos < ns.length { out += AttributedString(ns.substring(from: pos)) }
        return out
    }
}

package struct MDBlocks: View {
    let nodes: [MDDoc.Node]
    let base: URL?
    let style: MDStyle
    var spacing: CGFloat?
    package init(nodes: [MDDoc.Node], base: URL?, style: MDStyle, spacing: CGFloat? = nil) {
        self.nodes = nodes
        self.base = base
        self.style = style
        self.spacing = spacing
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: spacing ?? style.spacing) {
            ForEach(nodes.indices, id: \.self) { i in MDBlock(node: nodes[i], base: base, style: style) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct MDBlock: View {
    let node: MDDoc.Node
    let base: URL?
    let style: MDStyle
    @Environment(\.copy) private var copy

    private var nested: CGFloat { min(6, style.spacing) }

    var body: some View {
        switch node {
        case .heading(let level, let text):
            let font = style.heading(level)
            let title = VStack(alignment: .leading, spacing: 6) {
                Text(MDInline.text(text, base: base, font: font)).font(font).foregroundStyle(level >= 5 ? .secondary : .primary)
                if style.document && level <= 2 { Divider() }
            }
            if style.document {
                title.padding(.top, level <= 2 ? 10 : 4).id(MDDoc.slug(text))
            } else {
                title.padding(.top, 2)
            }
        case .para(let text):
            Text(MDInline.text(text, base: base, font: style.body)).font(style.body).lineSpacing(style.lineSpacing).fixedSize(horizontal: false, vertical: true)
        case .list(let ordered, let start, let items):
            VStack(alignment: .leading, spacing: nested - 1) {
                ForEach(items.indices, id: \.self) { i in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Group {
                            if let checked = items[i].checked {
                                Image(systemName: checked ? "checkmark.square.fill" : "square").foregroundStyle(checked ? Color.ink : .secondary)
                                    .accessibilityLabel(checked ? L.text("已完成") : L.text("未完成"))
                            } else {
                                Text(verbatim: ordered ? "\(start + i)." : "•").foregroundStyle(.secondary).monospacedDigit()
                            }
                        }
                        .font(style.body)
                        .frame(minWidth: ordered ? 22 : 12, alignment: .trailing)
                        AnyView(MDBlocks(nodes: items[i].blocks, base: base, style: style, spacing: nested))
                    }
                }
            }
        case .code(let lang, let text):
            ScrollView(.horizontal) {
                Text(text).font(style.code).padding(12).fixedSize()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.dim.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
            .overlay(alignment: .topTrailing) {
                HStack(spacing: 6) {
                    if !lang.isEmpty { Text(lang).font(.fine).foregroundStyle(.secondary) }
                    IconButton(symbol: "doc.on.doc", label: L.text("复制代码"), size: 11) { copy(text) }
                }
                .padding(6)
            }
        case .quote(let nodes):
            AnyView(MDBlocks(nodes: nodes, base: base, style: style, spacing: nested + 2))
                .foregroundStyle(.secondary)
                .padding(.leading, 14)
                .overlay(alignment: .leading) { Capsule().fill(Color.dim.opacity(0.35)).frame(width: 3) }
        case .table(let header, let align, let rows):
            let n = header.count
            MDTableLayout(columns: n) {
                ForEach(0..<(n * (rows.count + 1)), id: \.self) { i in
                    let r = i / n, c = i % n
                    if r == 0 {
                        cell(header[c], bold: true, align: align[c]).background(Color.dim.opacity(0.1))
                    } else {
                        cell(rows[r - 1][c], bold: false, align: align[c]).overlay(alignment: .top) { Divider() }
                    }
                }
            }
            .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line))
            .clipShape(RoundedRectangle(cornerRadius: Radius.control))
        case .rule:
            Divider().padding(.vertical, 4)
        case .image(let alt, let src):
            MDImage(alt: alt, src: src, base: base)
        }
    }

    /// A cell fills its column, so the header's shading and the alignment span the column.
    private func cell(_ s: String, bold: Bool, align: MDDoc.Align) -> some View {
        let font = bold ? style.body.weight(.semibold) : style.body
        let a = Self.alignment(align)
        return Text(MDInline.text(s, base: base, font: font)).font(font)
            .multilineTextAlignment(a == .center ? .center : a == .trailing ? .trailing : .leading)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 10).padding(.vertical, 7)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: Alignment(horizontal: a, vertical: .top))
    }

    static func alignment(_ a: MDDoc.Align) -> HorizontalAlignment {
        switch a {
        case .leading: return .leading
        case .center: return .center
        case .trailing: return .trailing
        }
    }
}

/// A Markdown table within the width it is offered: each column gets its content's width when
/// they all fit; otherwise every column keeps a fair share (its content's width when narrower) and
/// the rest of the width goes to the columns with more to say, whose cells wrap. A row is as high
/// as its highest cell, and every cell fills its column and row, so shading and rules line up.
/// (`Grid` with cells that fill their column gave the first column all the width: the others
/// were pushed out of the view and the drawn table overflowed the height it was measured at.)
struct MDTableLayout: Layout {
    /// Cells come row by row, the header first.
    let columns: Int

    /// What the cells measured, kept while they stay the same: SwiftUI asks a table its size several
    /// times in one pass (every stack above it does), and each answer measured every cell's text
    /// twice, once for its own width and once for its height in its column.
    struct Cache {
        /// Each column's own width: its widest cell.
        var ideal: [CGFloat]
        /// Each row's height, by the column widths it was measured at.
        var heights: [[CGFloat]: [CGFloat]] = [:]
    }

    func makeCache(subviews: Subviews) -> Cache {
        Cache(ideal: (0..<columns).map { c in
            stride(from: c, to: subviews.count, by: columns).map { subviews[$0].sizeThatFits(.unspecified).width }.max() ?? 0
        })
    }

    func updateCache(_ cache: inout Cache, subviews: Subviews) {
        cache = makeCache(subviews: subviews)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) -> CGSize {
        let w = Self.share(cache.ideal, proposal.width)
        return CGSize(width: w.reduce(0, +), height: heights(subviews, w, &cache).reduce(0, +))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) {
        let w = Self.share(cache.ideal, bounds.width)
        let h = heights(subviews, w, &cache)
        var y = bounds.minY
        for (r, height) in h.enumerated() {
            var x = bounds.minX
            for c in 0..<columns {
                subviews[r * columns + c].place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(width: w[c], height: height))
                x += w[c]
            }
            y += height
        }
    }

    /// The widths for columns whose content wants `ideal`, within `offered`.
    static func share(_ ideal: [CGFloat], _ offered: CGFloat?) -> [CGFloat] {
        let total = ideal.reduce(0, +)
        guard let offered, offered.isFinite, total > 0 else { return ideal }
        if total <= offered { return ideal.map { $0 + (offered - total) * $0 / total } }
        let floor = ideal.map { min($0, offered / CGFloat(ideal.count)) }
        let rest = offered - floor.reduce(0, +)
        let wants = zip(ideal, floor).map { $0 - $1 }
        let more = wants.reduce(0, +)
        return zip(floor, wants).map { $0 + (more > 0 ? rest * $1 / more : 0) }
    }

    private func heights(_ subviews: Subviews, _ widths: [CGFloat], _ cache: inout Cache) -> [CGFloat] {
        guard columns > 0 else { return [] }
        if let known = cache.heights[widths] { return known }
        let h = stride(from: 0, to: subviews.count, by: columns).map { start in
            (0..<columns).map { subviews[start + $0].sizeThatFits(ProposedViewSize(width: widths[$0], height: nil)).height }.max() ?? 0
        }
        cache.heights[widths] = h
        return h
    }
}

/// How a document read through the service shows its pictures: by their path, from the service
/// (`DocSource.image`); without it, pictures are local files.
private struct DocImagesKey: EnvironmentKey {
    static let defaultValue: (@Sendable (String) async -> Data?)? = nil
}

extension EnvironmentValues {
    package var docImages: (@Sendable (String) async -> Data?)? {
        get { self[DocImagesKey.self] }
        set { self[DocImagesKey.self] = newValue }
    }
}

/// A standalone image: files relative to the document, drawn cut down to the width they take and
/// shown large on a click; web images are left as a link.
private struct MDImage: View {
    let alt: String
    let src: String
    let base: URL?
    @Environment(\.docImages) private var served
    @Local private var shown: (image: NSImage, points: CGSize)?

    /// The widest a picture is drawn in the text.
    private static let widest: CGFloat = 820

    var body: some View {
        let url = URL(string: src, relativeTo: base) ?? URL(fileURLWithPath: src)
        let path = url.standardizedFileURL.path
        let read = reader
        Group {
            if url.isFileURL, let shown {
                Image(nsImage: shown.image).resizable().scaledToFit()
                    .frame(maxWidth: min(shown.points.width, Self.widest), alignment: .leading)
                    .clipShape(RoundedRectangle(cornerRadius: Radius.control))
                    .showsLarge(.file(path), label: alt.isEmpty ? (path as NSString).lastPathComponent : alt, file: path) { await read(path) }
            } else {
                Link(destination: url.absoluteURL) { Label(alt.isEmpty ? src : alt, systemImage: "photo") }
            }
        }
        .task(id: url) {
            guard url.isFileURL, let data = await read(path) else { return }
            shown = await Thumbnails.make(data, width: Self.widest)
        }
    }

    /// Through the service for a document read from it, otherwise from this Mac's disk.
    private var reader: @Sendable (String) async -> Data? {
        served ?? { path in await Task.detached { try? Data(contentsOf: URL(fileURLWithPath: path)) }.value }
    }
}

enum MDInline {
    /// Inline Markdown (emphasis, code, links, strikethrough) with links resolved against the
    /// document; code spans take the monospaced form of `font`.
    static func text(_ s: String, base: URL?, font: Font) -> AttributedString {
        // Every paragraph of every message on screen comes here on each update: kept by what makes it.
        cache.value("\(font.hashValue)|\(base?.absoluteString ?? "")|\(s)") { parse(s, base: base, font: font) }
    }

    private static let cache = AttributedCache()

    private static func parse(_ s: String, base: URL?, font: Font) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace, failurePolicy: .returnPartiallyParsedIfPossible)
        var a = (try? AttributedString(markdown: s, options: options, baseURL: base)) ?? AttributedString(s)
        // Text draws bold and links itself; code, italics and strikethrough are set here.
        let runs = a.runs.compactMap { run in run.inlinePresentationIntent.map { (run.range, $0) } }
        for (r, intent) in runs {
            if intent.contains(.code) {
                a[r].font = font.monospaced()
                a[r].backgroundColor = Color.dim.opacity(0.14)
            } else if intent.contains(.emphasized) {
                a[r].font = intent.contains(.stronglyEmphasized) ? font.bold().italic() : font.italic()
            }
            if intent.contains(.strikethrough) { a[r].swiftUI.strikethroughStyle = Text.LineStyle(pattern: .solid) }
        }
        return a
    }
}

/// Attributed text kept by the key it was made from, bounded: text drawn again on every update
/// is made once.
final class AttributedCache: @unchecked Sendable {
    private final class Box {
        let value: AttributedString
        init(_ value: AttributedString) { self.value = value }
    }

    private let cache: NSCache<NSString, Box> = {
        let c = NSCache<NSString, Box>()
        c.countLimit = 2000
        c.totalCostLimit = 4 << 20
        return c
    }()

    func value(_ key: String, make: () -> AttributedString) -> AttributedString {
        if let hit = cache.object(forKey: key as NSString) { return hit.value }
        let made = make()
        cache.setObject(Box(made), forKey: key as NSString, cost: key.utf16.count)
        return made
    }
}

/// A reply still being written: the paragraphs it finished, which stay the same from one frame to
/// the next and are parsed once, then the one it is writing, the only part parsed again each
/// frame. A long reply used to be parsed whole ten times a second.
package struct StreamingMarkdown: View {
    let text: String
    package init(text: String) {
        self.text = text
    }

    package var body: some View {
        let (done, writing) = Self.split(text)
        VStack(alignment: .leading, spacing: MDStyle.prose.spacing) {
            if !done.isEmpty { MarkdownText(text: done) }
            if !writing.isEmpty { MarkdownText(text: writing) }
        }
    }

    /// `text` at its last blank line outside a code block: what is finished, and what is not.
    static func split(_ text: String) -> (String, String) {
        var cut: String.Index?
        var fenced = false
        var i = text.startIndex
        var lineStart = true
        while i < text.endIndex {
            if lineStart && text[i...].hasPrefix("```") { fenced.toggle() }
            let c = text[i]
            if c == "\n" {
                let next = text.index(after: i)
                if !fenced && next < text.endIndex && text[next] == "\n" { cut = next }
                lineStart = true
            } else if lineStart && c != " " {
                lineStart = false
            }
            i = text.index(after: i)
        }
        guard let cut else { return ("", text) }
        return (String(text[..<cut]).trimmingCharacters(in: .newlines), String(text[cut...]).trimmingCharacters(in: .newlines))
    }
}
