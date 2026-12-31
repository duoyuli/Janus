import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// One team update in the conversation with the lead or in a subtask's topic, as the server wrote it (`Post`): who says it and
// when, then what it is. That someone started or handed something in is one quiet line that opens
// their work beside the conversation; what waits on the person is a card in place.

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
    /// The requests answered over the composer, by key.
    var docked: [String] = []
    /// Every subtask of a long dispatch shows.
    @Local private var all = false

    package init(run: RecordModel, st: Served.Record, post: Post, inTopic: Bool = false, named: Bool = false, docked: [String] = [], folded: Served.Session.Folded? = nil, toggle: @escaping () -> Void = {}) {
        self.run = run
        self.st = st
        self.post = post
        self.inTopic = inTopic
        self.named = named
        self.docked = docked
        self.folded = folded
        self.toggle = toggle
    }

    package var body: some View {
        switch (post.drawn, post.kind) {
        case (.act(let act)?, _):
            // The lead's own stands under its name; anyone else's says whose it is, and on which subtask.
            ActLine(act: act, doors: run.doors, who: inTopic || post.by == "lead" ? nil : run.who(post.by), subtask: inTopic || post.by == "lead" ? nil : post.subtask)
                .help(L.clock(post.ts))
        case (.asked(let asked)?, _): AskedRow(run: run, st: st, asked: asked, docked: docked)
        case (.submitted(let s)?, _): line(whole: { SubmittedText(submitted: s) }, title: [s.title, s.again].filter { !$0.isEmpty }.joined(separator: " · "), brief: post.brief)
        case (.found(let f)?, _): line(whole: { FoundIssues(found: f, doors: run.doors) }, title: f.title, brief: "", loud: f.tone.needsPerson)
        case (.brought(let b)?, _):
            BroughtCard(brought: b, doors: run.doors, changes: run.owner == .run && !b.files.isEmpty ? { run.showChanges() } : nil)
        case (nil, .start): startLine
        case (nil, .delivery): delivery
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
        if !post.text.isEmpty { Written(text: post.text, markdown: post.markdown) }
        lines
    }

    @ViewBuilder private var lines: some View {
        if !post.lines.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(Array(post.lines.enumerated()), id: \.offset) { _, l in
                    Text(verbatim: "· " + l).font(.note).foregroundStyle(Color.dim).selectable()
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// The subtasks the lead handed out, each as it stands now; a click opens it. Of a long list the server
    /// leaves some out until the person asks for all.
    @ViewBuilder private var dispatch: some View {
        let shown = all ? post.subtasks : post.subtasks.filter { !$0.folded }
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(post.title).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            if !post.progress.isEmpty { Text(verbatim: post.progress).font(.note).foregroundStyle(Color.faint).fixedSize() }
        }
        VStack(spacing: 0) {
            ForEach(shown) { SubtaskRow(run: run, st: st, id: $0.id, scope: $0.scope, again: $0.again) }
            Color.line.frame(height: 1)
        }
        .padding(.top, 6)
        if shown.count < post.subtasks.count {
            Button(L.text("还有 \(post.subtasks.count - shown.count) 个")) { all = true }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
        }
    }

    /// A result, or what a critique found, in a line: whose it is and what they say; all of it
    /// once opened.
    private func line(@ViewBuilder whole content: () -> some View, title: String, brief: String, loud: Bool = false) -> some View {
        let w = run.who(post.by)
        let whole = inTopic || folded?.open ?? true
        return VStack(alignment: .leading, spacing: 6) {
            FoldLine(open: whole, action: folded == nil ? { run.showSubtask(post.subtask) } : toggle) {
                if !inTopic, let subtask = post.subtask { SubtaskId(subtask) }
                Face(w.person, size: 16)
                Text(verbatim: L.text("\(w.name)：\(whole || brief.isEmpty ? title : brief)"))
                    .foregroundStyle(loud ? Color.you : Color.faint).lineLimit(1)
            }
            .help(L.clock(post.ts))
            if whole {
                VStack(alignment: .leading, spacing: 8) {
                    content()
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
    /// How one done again goes on.
    var again = ""

    package init(run: RecordModel, st: Served.Record, id: String, scope: String = "", again: String = "") {
        self.run = run
        self.st = st
        self.id = id
        self.scope = scope
        self.again = again
    }

    package var body: some View {
        let t = st.subtasks[id]
        let (label, tone) = t?.pill ?? ("", .gray)
        let w = run.who(t?.member ?? "")
        Button { run.showSubtask(id) } label: {
            VStack(alignment: .leading, spacing: 2) {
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
                if !again.isEmpty { Text(verbatim: again).font(.note).foregroundStyle(Color.dim).padding(.leading, 70) }
            }
            .lineLimit(1)
            .padding(.horizontal, 4).padding(.vertical, 7)
            .contentShape(Rectangle())
            .overlay(alignment: .top) { Color.line.frame(height: 1) }
        }
        .buttonStyle(.plain)
        .hoverable(0)
        .help(scope)
        .accessibilityLabel(["\(id) \(t?.title ?? "")", w.name, label, again].filter { !$0.isEmpty }.joined(separator: " · "))
    }
}

extension Tone {
    /// Waits on the person, or went wrong.
    package var needsPerson: Bool { self == .amber || self == .red }
}
