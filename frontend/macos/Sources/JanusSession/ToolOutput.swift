import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// What a call did, under its line: the lines it changed, and the end of what its command wrote.

/// A change an event carries, as the server worked it out (`ServedDiff`): removed and added lines with a little
/// context, each with its number where that is known, the code in its colors. `path` over them where nothing above
/// says it. Drawn again only when one of these is another (`equatable`).
struct InlineDiff: View, Equatable {
    /// The file they are of.
    let file: String
    var path: String?
    let lines: [ServedDiff.Line]
    /// The rows one line takes at most; a longer one ends in `…`.
    var most: Int?
    /// How many digits the numbers take, so that the lines stand under each other; as many as the longest in it unless said.
    var digits: Int?

    static func digits(_ lines: [ServedDiff.Line]) -> Int { lines.lazy.compactMap(\.line).max().map { String($0).count } ?? 0 }

    var body: some View {
        let digits = digits ?? Self.digits(lines)
        let code = CodeColors.diff(lines.map { ($0.mark, $0.text) }, file: file)
        VStack(alignment: .leading, spacing: 0) {
            if let path { Text(path).font(.mono).foregroundStyle(Color.dim).lineLimit(1).truncationMode(.head).padding(.horizontal, 10).padding(.vertical, 5) }
            ForEach(Array(lines.enumerated()), id: \.offset) { i, l in row(l, code[i], digits: digits) }
        }
        .padding(.vertical, 4)
        .background(Color.base, in: RoundedRectangle(cornerRadius: Radius.control))
        .clipShape(RoundedRectangle(cornerRadius: Radius.control))
        .selectable()
    }

    private func row(_ l: ServedDiff.Line, _ code: AttributedString, digits: Int) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            if digits > 0 {
                let number = l.line.map(String.init) ?? ""
                Text(verbatim: String(repeating: " ", count: digits - number.count) + number).foregroundStyle(Color.faint).fixedSize()
            }
            Text(AttributedString(l.mark) + code).lineLimit(most).frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(.mono)
        .padding(.horizontal, 10).padding(.vertical, 1)
        .background { Rectangle().fill((l.mark == "+" ? Color.add : l.mark == "-" ? Color.del : .clear).opacity(0.12)) }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Self.said(l))
    }

    /// A line as VoiceOver reads it: what was done to it is a color and a sign to the eye.
    static func said(_ l: ServedDiff.Line) -> String {
        let done = l.mark == "+" ? L.text("新增") : l.mark == "-" ? L.text("删去") : ""
        return [done, l.line.map { L.text("第 \($0) 行") } ?? "", l.text].filter { !$0.isEmpty }.joined(separator: " ")
    }
}

/// The changes a call made, in view under its line: the beginning of them, all of them a click away.
struct CallChanges: View {
    let diffs: [ServedDiff]
    let workdir: String
    @Local private var all = false
    @Local private var moreId = UUID()
    /// The lines in view at first, over all its changes.
    static let shown = 16
    /// The rows one of them takes at most, and about how many characters those hold.
    static let rows = 3, chars = 240

    /// The beginning of `diffs`, `most` lines in all.
    static func beginning(_ diffs: [ServedDiff], most: Int = shown) -> [ServedDiff] {
        var left = most
        return diffs.compactMap { d in
            guard left > 0 else { return nil }
            defer { left -= d.lines.count }
            return d.first(left)
        }
    }

    /// Whether the beginning leaves anything out.
    static func cuts(_ diffs: [ServedDiff]) -> Bool {
        diffs.reduce(0) { $0 + $1.lines.count } > shown || diffs.contains { $0.lines.contains { $0.text.utf16.count > chars } }
    }

    var body: some View {
        let cuts = Self.cuts(diffs), total = diffs.reduce(0) { $0 + $1.lines.count }, rest = diffs.reduce(0) { $0 + $1.rest }
        // One file is named by the call's own line.
        let named = Set(diffs.map(\.path)).count > 1
        let shown = all ? diffs : Self.beginning(diffs)
        let digits = shown.map { InlineDiff.digits($0.lines) }.max()
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(shown.enumerated()), id: \.offset) { _, x in
                InlineDiff(file: x.path, path: named ? L.inTeam(x.path, workdir) : nil, lines: x.lines, most: all ? nil : Self.rows, digits: digits).equatable()
            }
            if cuts {
                let words = all ? L.text("收起") : L.text("显示全部 \(total) 行")
                Button(words) { all.toggle() }
                    .buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                    .probedButton(words, id: moreId) { all.toggle() }
            }
            if rest > 0, all || !cuts {
                LinesLeftOut(count: rest)
            }
        }
    }
}

/// How many lines of a change there are after those shown.
struct LinesLeftOut: View {
    let count: Int

    var body: some View {
        Text(L.text("还有 \(count) 行没有显示，完整内容在工作目录里查看。")).font(.note).foregroundStyle(Color.faint)
    }
}

/// A command and the end of what it wrote, as a terminal ends: while it runs its newest lines, and the same once
/// it is over. All of it opens from its foot.
struct CommandOutput: View {
    let tail: OutputTail
    let open: () -> Void
    @Local private var wholeId = UUID()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: "$ \(tail.command)").foregroundStyle(Color.ink).lineLimit(3)
                Text(verbatim: tail.text).foregroundStyle(Color.dim)
            }
            .font(.mono)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(10)
            .selectable()
            if !tail.cut.isEmpty {
                HStack(spacing: 8) {
                    Text(verbatim: tail.cut).foregroundStyle(Color.faint)
                    Spacer(minLength: 8)
                    Button(L.text("全部输出"), action: open).buttonStyle(.textLink).foregroundStyle(Color.dim)
                        .probedButton(L.text("全部输出"), id: wholeId, action: open)
                }
                .font(.note).lineLimit(1)
                .padding(.horizontal, 10).padding(.vertical, 6)
                .overlay(alignment: .top) { Color.line.frame(height: 1) }
            }
        }
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
    }
}

/// How long a command has been running, by the second.
struct RunningFor: View {
    let since: Double

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { ctx in
            Text(verbatim: L.dur(max(0, ctx.date.timeIntervalSince1970 * 1000 - since))).fixedSize()
        }
    }
}
