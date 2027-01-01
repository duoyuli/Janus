import AppKit
import JanusBase
import SwiftUI

/// How Markdown is set: the same text, lines and gaps everywhere (`Reading`), the headings by where
/// it is read. Everything parses with `MDDoc`, so tables, code blocks, quotes and nested lists look
/// the same wherever an agent writes them.
package struct MDStyle {
    let headings: [ReadingFont]
    /// Document headings are `#fragment` targets.
    var document = false
    /// The longest line of its text; less inside a list or a quote, so the right edge stays one.
    var measure = Reading.measure

    func heading(_ level: Int) -> ReadingFont { headings[min(max(level, 1), headings.count) - 1] }

    func inset(_ by: CGFloat) -> MDStyle {
        var s = self
        s.measure = max(0, measure - by)
        return s
    }

    /// A document read in its own window: its title, then the headings of a message.
    package static let document = MDStyle(headings: [.title, .first, .second, .third], document: true)

    /// Text under a heading of the page itself (`Font.section`), which it stays below.
    package static let page = MDStyle(headings: [.second, .third])

    /// Agent prose in a conversation, a brief, a delivery.
    static let prose = MDStyle(headings: [.first, .second, .third])

    /// The space between two blocks, `tight` inside a list's item. A heading goes with what follows it.
    static func gap(_ above: MDDoc.Node, _ below: MDDoc.Node, tight: Bool = false) -> CGFloat {
        switch (above, below) {
        case (.heading, .heading): Reading.block
        case (.heading, _): Reading.underHeading
        case (_, .heading): tight ? Reading.block : Reading.overHeading
        default: tight ? Reading.item : Reading.block
        }
    }
}

/// Agent prose as Markdown. Paths in links are read from `proseFolder` and lead to local files, which open in Janus
/// (`DocLinks`, set by the run page).
package struct MarkdownText: View {
    let text: String
    /// Part of a longer message (`StreamingMarkdown`).
    private let part: Bool
    package init(text: String) {
        self.init(text: text, part: false)
    }

    fileprivate init(text: String, part: Bool) {
        self.text = text
        self.part = part
    }

    @Environment(\.proseFolder) private var folder

    package var body: some View {
        MDBlocks(nodes: MD.blocks(text, part: part), base: folder, style: .prose)
            .selectable()
    }
}

/// What the server says is Markdown (`MarkdownText`) or is not: a command, a path or the person's own words, which
/// stand as they are written.
package struct Written: View {
    let text: String
    let markdown: Bool
    package init(text: String, markdown: Bool) {
        self.text = text
        self.markdown = markdown
    }

    package var body: some View {
        if markdown {
            MarkdownText(text: text)
        } else {
            Text(verbatim: text).lineSpacing(Reading.lineSpacing).selectable().fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// A line or two of agent prose with inline marks (`MD.inline`), its links read as in `MarkdownText`.
package struct MarkdownLine: View {
    let text: String
    @Environment(\.proseFolder) private var folder
    package init(_ text: String) { self.text = text }
    package var body: some View { Text(MD.inline(text, in: folder)) }
}

package struct ProseFolderKey: EnvironmentKey {
    package static let defaultValue = URL(fileURLWithPath: "/")
}

extension EnvironmentValues {
    /// The folder agent prose is read from: what it says of a file is seen from where the agent works.
    package var proseFolder: URL {
        get { self[ProseFolderKey.self] }
        set { self[ProseFolderKey.self] = newValue }
    }
}

/// Where a link an agent wrote leads.
package enum MDLink {
    /// `written` as a URL: a path is read from `base`, `~/` from the person's home folder.
    static func resolve(_ written: URL, base: URL?) -> URL {
        guard written.scheme == nil, let base else { return written }
        let path = written.relativeString
        let (rest, from) = path.hasPrefix("~/") ? (String(path.dropFirst(2)), FileManager.default.homeDirectoryForCurrentUser) : (path, base)
        return URL(string: rest, relativeTo: from)?.absoluteURL ?? written
    }

    private static let bareLines = regex(##"(`+)[\s\S]*?\1(?!`)|\]\((?=[^\s()<>:/\\#?]*\.[^\s()<>:/\\#?]*(?::\d+){1,2}[\s)#?])"##)

    /// A link's destination in `<>`, and one to a Markdown file with a space in its name.
    private static let spacedNames = regex(##"(?i)(`+)[\s\S]*?\1(?!`)|\]\([ \t]*(?:<([^<>\n]*)>|(?![A-Za-z][A-Za-z0-9+.-]+:)((?:[^()<>\n"]|\([^()\n]*\))*?[ \t](?:[^()<>\n"]|\([^()\n]*\))*?\.(?:md|markdown)(?::\d+){0,2}(?:#[^()\s]*)?))(?=[ \t]*(?:[ \t]["'][^\n]*)?\))"##)
    private static let ascii = CharacterSet(charactersIn: "\u{0}"..."\u{7F}")
    private static let barePercent = regex("%(?![0-9A-Fa-f]{2})")

    /// `text` with the names of files in links written as addresses are (`a%20b.md`): Markdown ends a destination at a
    /// space, and agents write `[x](a b.md)`. Code is left as it is.
    private static func joiningNames(_ text: String) -> String {
        guard text.contains("](") else { return text }
        let out = NSMutableString(string: text)
        for m in spacedNames.matches(in: text, range: NSRange(location: 0, length: out.length)).reversed() where m.range(at: 1).location == NSNotFound {
            let pointed = m.range(at: 2).location != NSNotFound
            var name = barePercent.replacing(in: out.substring(with: m.range(at: pointed ? 2 : 3)), with: "%25")
            for (mark, code) in [("\\(", "%28"), ("\\)", "%29"), ("(", "%28"), (")", "%29"), (" ", "%20"), ("\t", "%09")] { name = name.replacingOccurrences(of: mark, with: code) }
            // `URL` codes a name again that is coded only in part.
            out.replaceCharacters(in: m.range, with: "](" + (name.addingPercentEncoding(withAllowedCharacters: ascii) ?? name))
        }
        return out as String
    }

    /// `text` with the names in its links joined (`joiningNames`), and `./` before each link to a file by its name
    /// alone with a line after it (`a.swift:12`): what is before the colon reads as a scheme otherwise, or, where it
    /// cannot be one (`报告.md:3`), the link is lost.
    /// A name has a dot, as no scheme written in prose does (`tel:10086`). Code is left as it is.
    static func namingFiles(_ text: String) -> String {
        let text = joiningNames(text)
        let out = NSMutableString(string: text)
        for m in bareLines.matches(in: text, range: NSRange(location: 0, length: out.length)).reversed() where m.range(at: 1).location == NSNotFound {
            out.insert("./", at: m.range.location + m.range.length)
        }
        return out as String
    }

    /// The file `path` names: agents write the line after it (`a.swift:12`, `a.swift:12:3`).
    package static func file(_ path: String, exists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }) -> String {
        guard !exists(path), let r = path.range(of: #"(:\d+){1,2}$"#, options: .regularExpression) else { return path }
        return String(path[..<r.lowerBound])
    }
}

/// Agent prose: its blocks for `MarkdownText`, and inline marks for one-line notes.
package enum MD {
    private static let oneLineList = regex(#"([：:。；;）)])\s+-\s+(?=\S)"#)
    private static let marks = regex(#"`([^`\n]+)`|\[([^\]\n]+)\]\(((?:[^()\s]|\([^()\s]*\))+)(?:\s+(?:"[^"\n]*"|'[^'\n]*'))?\s*\)|\*\*([^*\n]+?)\*\*"#)

    /// Agents sometimes send a whole list on one line ("…： - a - b"); split it only then.
    static func prose(_ text: String) -> String {
        text.contains("\n") ? text : oneLineList.replacing(in: text, with: "$1\n- ")
    }

    /// The blocks of agent prose. A conversation draws its visible messages again on every
    /// event, so a message is parsed once and kept by its text; the cache is bounded. A `part` of a
    /// longer message is read as it is there: that message is on more than one line.
    package static func blocks(_ text: String, part: Bool = false) -> [MDDoc.Node] {
        let key = (part ? "part|" : "whole|") + text as NSString
        if let hit = parsed.object(forKey: key) { return hit.nodes }
        let nodes = MDDoc.parse(part ? text : prose(text))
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
    /// links shown as code, a path read from `folder`. Drawn again on every update, so kept by its text.
    package static func inline(_ s: String, in folder: URL = ProseFolderKey.defaultValue) -> AttributedString {
        inlines.value("\(folder.path)|\(s)") { marked(s, folder) }
    }

    private static let inlines = AttributedCache()

    private static func marked(_ s: String, _ folder: URL) -> AttributedString {
        let s = MDLink.namingFiles(s)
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
                c.link = URL(string: target).map { MDLink.resolve($0, base: folder) }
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
    /// Inside a list's item, where the blocks are closer.
    var tight = false
    package init(nodes: [MDDoc.Node], base: URL?, style: MDStyle) {
        self.init(nodes: nodes, base: base, style: style, tight: false)
    }

    fileprivate init(nodes: [MDDoc.Node], base: URL?, style: MDStyle, tight: Bool) {
        self.nodes = nodes
        self.base = base
        self.style = style
        self.tight = tight
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(nodes.indices, id: \.self) { i in
                MDBlock(node: nodes[i], base: base, style: style)
                    .padding(.top, i == 0 ? 0 : MDStyle.gap(nodes[i - 1], nodes[i], tight: tight))
            }
        }
        .simplified()
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

package extension View {
    /// Its Chinese in the simplified face. Left to itself, a comma after a piece of code, or in a line that
    /// starts with a number, came from the traditional one, in the middle of its square (`Typeface`).
    func simplified() -> some View {
        typesettingLanguage(.init(languageCode: .chinese, script: .hanSimplified))
    }
}

private struct MDBlock: View {
    let node: MDDoc.Node
    let base: URL?
    let style: MDStyle
    @Environment(\.copy) private var copy

    /// Between a list's mark and its words, and how far a quote's words stand from its bar.
    private static let markGap: CGFloat = 6, quoteInset: CGFloat = 14

    var body: some View {
        switch node {
        case .heading(let level, let text):
            let title = words(text, style.heading(level)).foregroundStyle(level >= 5 ? .secondary : .primary)
            if style.document { title.id(MDDoc.slug(text)) } else { title }
        case .para(let text):
            words(text, .text)
        case .list(let ordered, let start, let items):
            let mark: CGFloat = ordered ? 22 : 12
            VStack(alignment: .leading, spacing: Reading.item) {
                ForEach(items.indices, id: \.self) { i in
                    HStack(alignment: .firstTextBaseline, spacing: Self.markGap) {
                        Group {
                            if let checked = items[i].checked {
                                Image(systemName: checked ? "checkmark.square.fill" : "square").foregroundStyle(checked ? Color.ink : .secondary)
                                    .accessibilityLabel(checked ? L.text("已完成") : L.text("未完成"))
                            } else {
                                Text(verbatim: ordered ? "\(start + i)." : "•").foregroundStyle(.secondary).monospacedDigit()
                            }
                        }
                        .font(ReadingFont.text.font)
                        .frame(minWidth: mark, alignment: .trailing)
                        AnyView(MDBlocks(nodes: items[i].blocks, base: base, style: style.inset(mark + Self.markGap), tight: true))
                    }
                }
            }
        case .code(let lang, let text):
            ScrollView(.horizontal) {
                Text(CodeColors.paint(text, language: lang)).font(.mono).padding(12).fixedSize()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.dim.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
            .overlay(alignment: .topTrailing) {
                HStack(spacing: 6) {
                    if !lang.isEmpty { Text(lang).font(.fine).foregroundStyle(.secondary) }
                    IconButton(symbol: "doc.on.doc", label: L.text("复制代码"), size: .small) { copy(text) }
                }
                .padding(6)
            }
        case .quote(let nodes):
            AnyView(MDBlocks(nodes: nodes, base: base, style: style.inset(Self.quoteInset)))
                .foregroundStyle(.secondary)
                .padding(.leading, Self.quoteInset)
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

    private func words(_ text: String, _ font: ReadingFont) -> some View {
        Text(MDInline.text(text, base: base, font: font)).font(font.font).lineSpacing(Reading.lineSpacing)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: style.measure, alignment: .leading)
    }

    /// A cell fills its column, so the header's shading and the alignment span the column.
    private func cell(_ s: String, bold: Bool, align: MDDoc.Align) -> some View {
        let font = bold ? ReadingFont.third : .text
        let a = Self.alignment(align)
        return Text(MDInline.text(s, base: base, font: font)).font(font.font)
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
    /// document; code spans take the monospaced face at the size of `font`.
    static func text(_ s: String, base: URL?, font: ReadingFont) -> AttributedString {
        // Every paragraph of every message on screen comes here on each update: kept by what makes it.
        cache.value("\(font.hashValue)|\(base?.absoluteString ?? "")|\(s)") { parse(s, base: base, font: font) }
    }

    private static let cache = AttributedCache()

    private static func parse(_ s: String, base: URL?, font: ReadingFont) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace, failurePolicy: .returnPartiallyParsedIfPossible)
        var a = (try? AttributedString(markdown: MDLink.namingFiles(s), options: options)) ?? AttributedString(s)
        for (range, link) in a.runs.compactMap({ run in run.link.map { (run.range, $0) } }) { a[range].link = MDLink.resolve(link, base: base) }
        // Text draws bold and links itself; code, italics and strikethrough are set here.
        let runs = a.runs.compactMap { run in run.inlinePresentationIntent.map { (run.range, $0) } }
        for (r, intent) in runs {
            if intent.contains(.code) {
                a[r].font = font.code
                a[r].backgroundColor = Color.dim.opacity(0.14)
            } else if intent.contains(.emphasized) {
                a[r].font = intent.contains(.stronglyEmphasized) ? font.font.bold().italic() : font.font.italic()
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

/// A reply still being written: the blocks it finished, which stay the same from one frame to
/// the next and are parsed once, then what it is writing, the only part parsed again each
/// frame. A long reply used to be parsed whole ten times a second. It looks at every moment as
/// `MarkdownText` would show the same words, so nothing moves when the reply goes on record.
package struct StreamingMarkdown: View {
    let text: String
    package init(text: String) {
        self.text = text
    }

    package var body: some View {
        let (done, writing) = MDDoc.finished(text)
        VStack(alignment: .leading, spacing: 0) {
            if !done.isEmpty { MarkdownText(text: done, part: true) }
            if !writing.isEmpty { MarkdownText(text: writing, part: !done.isEmpty).padding(.top, Self.gap(done, writing)) }
        }
    }

    static func gap(_ done: String, _ writing: String) -> CGFloat {
        guard let above = MD.blocks(done, part: true).last, let below = MD.blocks(writing, part: true).first else { return 0 }
        return MDStyle.gap(above, below)
    }
}
