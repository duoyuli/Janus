import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// One team update in the conversation with the lead or in a subtask's topic, as the server wrote it (`Post`): who says it and
// when, then what it is. That someone started or handed something in is one quiet line that opens
// their work beside the conversation; what waits on the person is a card in place
// (docs/architecture/20261206-macos_run_page.md#run_group).

package struct PostRow: View {
    let run: RecordModel
    let st: Served.Record
    let post: Post
    /// In a subtask's topic: which subtask it is about goes without saying.
    var inTopic = false
    /// A result the summary shows in brief: a line, all of it once the person opens it.
    var folded: Served.Session.Folded?
    var toggle: () -> Void = {}
    /// Whether the row above already says who this is.
    var named = false

    package init(run: RecordModel, st: Served.Record, post: Post, inTopic: Bool = false, named: Bool = false, folded: Served.Session.Folded? = nil, toggle: @escaping () -> Void = {}) {
        self.run = run
        self.st = st
        self.post = post
        self.inTopic = inTopic
        self.named = named
        self.folded = folded
        self.toggle = toggle
    }

    package var body: some View {
        switch post.kind {
        case .start: startLine
        case .result: result
        case .ask: ask
        case .delivery: delivery
        default:
            VStack(alignment: .leading, spacing: 6) {
                if !named { head }
                if post.kind == .dispatch { dispatch } else { words }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// 「研发工程师 开始 T2」: a line between the messages, a click from their work.
    private var startLine: some View {
        let words = Text(verbatim: post.text).font(.note).foregroundStyle(Color.faint).frame(maxWidth: .infinity, alignment: .leading)
        return Group {
            if inTopic || post.subtask == nil {
                words
            } else {
                Button { run.showSubtask(post.subtask) } label: { words.contentShape(Rectangle()) }.buttonStyle(.plain)
            }
        }
        .help(L.clock(post.ts))
    }

    /// Who, what kind of post when that is not plain from the words, and the subtask it is about.
    private var head: some View {
        HStack(spacing: 8) {
            Speaker(who: run.who(post.by))
            if !post.title.isEmpty, post.kind != .dispatch { Text(post.title).foregroundStyle(post.tone == .red ? Color.you : Color.faint) }
            if !inTopic, post.kind != .dispatch, let subtask = post.subtask {
                Button { run.showSubtask(subtask) } label: { SubtaskId(subtask) }.buttonStyle(.plain)
                    .help(L.text("打开 \(subtask)"))
            }
        }
        .font(.note)
        .help(L.clock(post.ts))
    }

    /// Plain words: the agent's own, or Janus's line, and the lines under them.
    @ViewBuilder private var words: some View {
        if !post.text.isEmpty { MarkdownText(text: post.text) }
        lines
    }

    @ViewBuilder private var lines: some View {
        if !post.lines.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(Array(post.lines.enumerated()), id: \.offset) { _, l in
                    Text(MD.inline("· " + l)).font(.note).foregroundStyle(Color.dim).selectable()
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// The subtasks the lead put on the board, each as it stands now; a click opens it.
    @ViewBuilder private var dispatch: some View {
        Text(post.title)
        VStack(spacing: 0) {
            ForEach(post.subtasks, id: \.id) { SubtaskRow(run: run, st: st, id: $0.id, scope: $0.scope) }
            Color.line.frame(height: 1)
        }
        .padding(.top, 6)
    }

    /// A result or a verdict in a line: whose it is and what they say; all of it, with its numbers
    /// and the checks a verification ran, once opened.
    private var result: some View {
        let t = post.subtask.flatMap { st.subtasks[$0] }
        let w = run.who(post.by)
        // Nothing folded: whole where there is more to it than the line says.
        let more = post.text.contains("\n") || !post.lines.isEmpty || !post.meta.isEmpty
        let whole = inTopic || (folded?.open ?? more)
        return VStack(alignment: .leading, spacing: 6) {
            FoldLine(open: whole, action: folded == nil ? { run.showSubtask(post.subtask) } : toggle) {
                if !inTopic, let subtask = post.subtask { SubtaskId(subtask) }
                Face(w.person, size: 16)
                Text(verbatim: L.text("\(w.name)：\(whole ? post.title : brief)"))
                    .foregroundStyle(post.tone == .red || post.tone == .amber ? Color.you : Color.faint).lineLimit(1)
            }
            .help(L.clock(post.ts))
            if whole {
                VStack(alignment: .leading, spacing: 8) {
                    if !post.text.isEmpty { MarkdownText(text: post.text) }
                    if !post.meta.isEmpty { Text(verbatim: post.meta).font(.note).foregroundStyle(Color.faint) }
                    if let t, !t.verifies.isEmpty { CheckLines(lines: st.checks[post.seq] ?? []) }
                    lines
                    if !inTopic, let subtask = post.subtask {
                        Button(L.text("打开 \(subtask)")) { run.showSubtask(subtask) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                    }
                }
                .padding(.leading, 17)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The first line of what a result says, the marks of its Markdown taken out.
    private var brief: String {
        let text = folded?.text ?? post.text
        let line = text.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? post.title
        return String(MD.inline(line.trimmingCharacters(in: CharacterSet(charactersIn: "#>*- "))).characters)
    }

    /// What waits on the person: its card while open, else how it was settled.
    @ViewBuilder private var ask: some View {
        if post.you, let card = st.cards.first(where: { $0.key == post.key && !post.key.isEmpty }) {
            RequestCard(run: run, st: st, card: card)
        } else {
            VStack(alignment: .leading, spacing: 6) {
                head
                if !post.text.isEmpty { Text(MD.inline(post.text)).font(.strong).selectable().fixedSize(horizontal: false, vertical: true) }
                if !post.settled.isEmpty { Text(verbatim: post.settled).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true) }
            }
            .slab(waits: false)
        }
    }

    /// The latest delivery is the review itself; one a later delivery took up is a line.
    @ViewBuilder private var delivery: some View {
        if post.n == st.deliveries.count {
            DeliveryCard(run: run, st: st)
        } else {
            Text(verbatim: "\(L.text("第 \(post.n) 次交付")) · \(post.text)").font(.note).foregroundStyle(Color.faint).lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// One subtask in a list: its id, who does it, what it is, how it stands; a click opens it beside
/// the conversation.
package struct SubtaskRow: View {
    let run: RecordModel
    let st: Served.Record
    let id: String
    var scope = ""

    package init(run: RecordModel, st: Served.Record, id: String, scope: String = "") {
        self.run = run
        self.st = st
        self.id = id
        self.scope = scope
    }

    package var body: some View {
        let t = st.subtasks[id]
        let (label, tone) = t?.pill ?? ("", .gray)
        let w = run.who(t?.member ?? "")
        Button { run.showSubtask(id) } label: {
            HStack(spacing: 8) {
                SubtaskId(id).frame(minWidth: 34, alignment: .leading)
                Face(w.person, size: 20)
                HStack(spacing: 14) {
                    Text(t?.title ?? id).truncationMode(.tail)
                    Text(w.name).foregroundStyle(Color.faint).layoutPriority(1)
                }
                Spacer(minLength: 8)
                Text(label).font(.note).foregroundStyle(tone.needsPerson ? Color.you : Color.faint).fixedSize()
            }
            .lineLimit(1)
            .padding(.horizontal, 4).padding(.vertical, 7)
            .contentShape(Rectangle())
            .overlay(alignment: .top) { Color.line.frame(height: 1) }
        }
        .buttonStyle(.plain)
        .hoverable(0)
        .help(scope)
        .accessibilityLabel("\(id) \(t?.title ?? "") · \(w.name) · \(label)")
    }
}

extension Tone {
    /// Waits on the person, or went wrong.
    package var needsPerson: Bool { self == .amber || self == .red }
}
