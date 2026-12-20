import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// One team update in the conversation with the lead or in a subtask's topic, as the server wrote it (`Post`): who says it and
// when, then what it is. Janus's own lines about a subtask starting are one quiet line; what waits on
// the person is drawn as a mention with its card in place
// (docs/architecture/20261206-macos_run_page.md#run_group).

package struct PostRow: View {
    let run: RecordModel
    let st: Served.Record
    let post: Post
    /// In a subtask's topic: the topic it is from goes without saying.
    var inTopic = false
    /// A result the summary shows in brief: its opening and numbers until the person opens it.
    var folded: Served.Session.Folded?
    var toggle: () -> Void = {}

    package init(run: RecordModel, st: Served.Record, post: Post, inTopic: Bool = false, folded: Served.Session.Folded? = nil, toggle: @escaping () -> Void = {}) {
        self.run = run
        self.st = st
        self.post = post
        self.inTopic = inTopic
        self.folded = folded
        self.toggle = toggle
    }

    package var body: some View {
        if post.kind == .start {
            startLine
        } else {
            message
        }
    }

    /// 「研发工程师 开始 T2」: a line between the messages, a click from the subtask's topic.
    private var startLine: some View {
        Button { open(post.subtask) } label: {
            HStack(spacing: 6) {
                Image(systemName: "play.fill").font(.system(size: 8)).foregroundStyle(.tertiary).accessibilityHidden(true)
                Text(verbatim: post.text).font(.caption).foregroundStyle(.secondary)
                Text(verbatim: L.clock(post.ts)).font(.caption2.monospacedDigit()).foregroundStyle(.secondary)
                Spacer(minLength: 0)
            }
            .padding(.leading, inTopic ? 0 : 38)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(inTopic || post.subtask == nil)
        .help(post.subtask.map { L.text("打开 \($0) 的话题") } ?? "")
    }

    private var message: some View {
        let w = run.who(post.by)
        let size: CGFloat = inTopic ? 24 : 28
        return HStack(alignment: .top, spacing: 10) {
            Avatar(initials: w.initials, color: w.color, size: size, employee: w.employee).memberHover(w)
            VStack(alignment: .leading, spacing: 5) {
                head(w)
                content
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        // What waits on the person is marked by the rule at its side alone: the request card in it
        // has its own outline, and a tinted ground round that would be a box in a box.
        .padding(.leading, post.you ? 12 : 0)
        .overlay(alignment: .leading) {
            if post.you { Rectangle().fill(Tone.amber.color).frame(width: 3).clipShape(Capsule()) }
        }
        .frame(maxWidth: SessionRhythm.reading + 40, alignment: .leading)
    }

    /// Who, their employee in the run, when, what kind of post, and the topic it came from.
    private func head(_ w: RecordModel.Who) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(w.name).font(.callout.weight(.semibold)).memberHover(w)
            if w.lead { Tag(text: L.text("负责人"), tone: .blue) }
            if post.by == "janus" { Tag(text: L.text("系统"), tone: .violet) }
            Text(verbatim: L.clock(post.ts)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
            if !post.title.isEmpty && ![.dispatch, .result, .delivery].contains(post.kind) {
                Tag(text: post.title, tone: post.tone ?? .gray)
            }
            if !inTopic, let subtask = post.subtask {
                Button { open(subtask) } label: {
                    Text(verbatim: L.text("来自话题 \(subtask)")).font(.caption)
                }
                .buttonStyle(.link)
                .help(L.text("打开 \(subtask) 的话题"))
            }
        }
    }

    @ViewBuilder private var content: some View {
        switch post.kind {
        case .dispatch: dispatch
        case .result: result
        case .ask: ask
        case .delivery: delivery
        default: words
        }
    }

    /// Plain words: the agent's own, or Janus's line, and the lines under them.
    @ViewBuilder private var words: some View {
        if !post.text.isEmpty {
            MarkdownText(text: post.text)
                .foregroundStyle(post.kind == .failed && post.tone == .red ? Tone.red.color : Color.primary)
        }
        lines
    }

    @ViewBuilder private var lines: some View {
        if !post.lines.isEmpty {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(Array(post.lines.enumerated()), id: \.offset) { _, l in
                    Text(MD.inline("· " + l)).font(.callout).foregroundStyle(.secondary).selectable()
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    /// The subtasks the lead put on the board, each as it stands now; a click opens its topic.
    private var dispatch: some View {
        Card(padding: 0, spacing: 0) {
            HStack {
                Text(post.title).font(.callout.weight(.semibold))
                Spacer()
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            ForEach(post.subtasks, id: \.id) { item in
                Divider()
                dispatched(item.id, scope: item.scope)
            }
        }
    }

    private func dispatched(_ id: String, scope: String) -> some View {
        let t = st.subtasks[id]
        let (label, tone) = t?.pill ?? ("", .gray)
        let w = run.who(t?.member ?? "")
        let said = st.feed.topics[id]?.count ?? 0
        return Button { open(id) } label: {
            HStack(alignment: .center, spacing: 10) {
                SubtaskTag(id: id)
                VStack(alignment: .leading, spacing: 2) {
                    Text(t?.title ?? id).font(.callout).lineLimit(1)
                    if !scope.isEmpty { Text(verbatim: scope).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                }
                Spacer(minLength: 8)
                HStack(spacing: 5) {
                    Avatar(initials: w.initials, color: w.color, size: 16, employee: w.employee)
                    Text(w.name).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Pill(label, tone)
                Text(verbatim: said > 0 ? L.text("\(said) 条 ›") : L.text("话题 ›"))
                    .font(.caption).foregroundStyle(Color.accent).frame(minWidth: 44, alignment: .trailing)
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .contentShape(Rectangle())
            .hoverable(0)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(id) \(t?.title ?? "") · \(w.name) · \(label)")
    }

    /// A result or a verdict: the agent's summary, its numbers, the checks a verification ran and
    /// what it hands on.
    private var result: some View {
        let checks = st.checks[post.seq] ?? []
        let verifies = post.subtask.flatMap { st.subtasks[$0] }.map { !$0.verifies.isEmpty } ?? false
        return Card(padding: 12, tint: (post.tone ?? .green).color) {
            HStack(spacing: 6) {
                if let subtask = post.subtask { SubtaskTag(id: subtask) }
                Image(systemName: post.tone == .red ? "xmark" : post.tone == .amber ? "exclamationmark" : "checkmark")
                    .font(.caption.weight(.bold)).foregroundStyle((post.tone ?? .green).color)
                    .accessibilityHidden(true)
                Text(post.title).font(.callout.weight(.semibold))
                Spacer(minLength: 8)
                if let t = post.subtask.flatMap({ st.subtasks[$0] }) {
                    Text(t.title).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            let brief = folded.map { !$0.open } ?? false
            let words = brief ? folded?.text ?? post.text : post.text
            if !words.isEmpty { MarkdownText(text: words) }
            if !post.meta.isEmpty { Text(verbatim: post.meta).font(.caption).foregroundStyle(.secondary) }
            if !brief {
                if verifies && !checks.isEmpty { CheckLines(lines: checks, dense: true) }
                lines
            }
            if let folded { WholeToggle(open: folded.open, action: toggle) }
        }
    }

    /// What waits on the person: its card while open, else how it was settled.
    @ViewBuilder private var ask: some View {
        if !post.text.isEmpty && !post.you { Text(MD.inline(post.text)).font(.callout).foregroundStyle(.secondary).selectable() }
        if post.you, let card = st.cards.first(where: { $0.key == post.key && !post.key.isEmpty }) {
            RequestCard(run: run, st: st, card: card)
        } else if !post.settled.isEmpty {
            HStack(spacing: 6) {
                Image(systemName: "checkmark.circle").foregroundStyle(.secondary).accessibilityHidden(true)
                Text(verbatim: post.settled).font(.callout).foregroundStyle(.secondary).selectable()
            }
        }
    }

    /// The latest delivery is the review itself; one a later delivery took up is a line.
    @ViewBuilder private var delivery: some View {
        if post.n == st.deliveries.count {
            DeliveryCard(run: run, st: st, width: SessionRhythm.reading)
        } else {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                RoundTag(n: post.n)
                Text(verbatim: post.text).font(.callout).foregroundStyle(.secondary).lineLimit(2)
            }
        }
    }

    private func open(_ subtask: String?) {
        guard let subtask, st.subtasks[subtask] != nil else { return }
        run.inspector = .topic(subtask)
        run.inspectorShown = true
    }
}

/// A small label beside a name: 「负责人」, 「系统」, a post's kind.
package struct Tag: View {
    let text: String
    var tone: Tone = .gray

    package init(text: String, tone: Tone = .gray) {
        self.text = text
        self.tone = tone
    }

    package var body: some View {
        Text(text)
            .font(.system(size: 10.5, weight: .medium))
            .foregroundStyle(tone == .gray ? Color.secondary : tone.color)
            .padding(.horizontal, 5).padding(.vertical, 1)
            .overlay(RoundedRectangle(cornerRadius: Radius.chip).strokeBorder((tone == .gray ? Color.secondary : tone.color).opacity(0.35)))
            .fixedSize()
    }
}

package struct SubtaskTag: View {
    let id: String

    package init(id: String) {
        self.id = id
    }

    package var body: some View {
        Text(id).font(.system(size: 11, weight: .semibold, design: .monospaced))
            .lineLimit(1).truncationMode(.middle)
            .chip(.accent)
    }
}
