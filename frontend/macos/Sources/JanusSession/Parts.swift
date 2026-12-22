import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// The small pieces a conversation and the panel beside it are made of
// (docs/architecture/20261213-macos_session_card.md#session_turns).

/// Work and its details folded to one quiet line: a small chevron and the words, the whole line to click.
package struct FoldLine<Label: View>: View {
    let open: Bool
    let action: () -> Void
    @ViewBuilder let label: Label
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    package init(open: Bool, action: @escaping () -> Void, @ViewBuilder label: () -> Label) {
        self.open = open
        self.action = action
        self.label = label()
    }

    package var body: some View {
        Button(action: action) {
            HStack(spacing: 7) {
                Image(systemName: "chevron.right").font(.system(size: 8.5, weight: .semibold))
                    .rotationEffect(.degrees(open ? 90 : 0))
                    .animation(Motion.quick(reduceMotion), value: open)
                    .frame(width: 10)
                    .accessibilityHidden(true)
                label
            }
            .font(.note)
            .foregroundStyle(Color.faint)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
    }
}

/// A `FoldLine` that keeps its own state, with what it folds under it.
package struct Fold<Label: View, Content: View>: View {
    @ViewBuilder let label: Label
    @ViewBuilder let content: () -> Content
    @Local private var open: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    package init(open: Bool = false, @ViewBuilder content: @escaping () -> Content, @ViewBuilder label: () -> Label) {
        _open = Local(initialValue: open)
        self.content = content
        self.label = label()
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            FoldLine(open: open) { withAnimation(Motion.quick(reduceMotion)) { open.toggle() } } label: { label }
            if open { VStack(alignment: .leading, spacing: 8) { content() }.padding(.leading, 17) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

extension Fold where Label == Text {
    package init(_ title: String, open: Bool = false, @ViewBuilder content: @escaping () -> Content) {
        self.init(open: open, content: content) { Text(title) }
    }
}

/// Who says what follows: their face and name, and that they lead when they do.
struct Speaker: View {
    let who: RecordModel.Who

    var body: some View {
        HStack(spacing: 8) {
            Face(who.person, size: 20)
            Text(who.name).font(.note).foregroundStyle(Color.dim).lineLimit(1)
            if who.lead { Tag(L.text("负责人")) }
        }
        .memberHover(who)
    }
}

/// When something happened; in a task, a click shows its event in the audit log.
struct EventTime: View {
    let run: RecordModel
    let ts: Double
    let seq: Int?

    var body: some View {
        let time = Text(verbatim: L.clock(ts)).font(.mono(11.5)).foregroundStyle(Color.faint)
        if let seq, run.owner == .run {
            Button { run.showAudit(at: seq) } label: { time.contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .help(L.text("在审计日志中查看这条事件"))
                .accessibilityLabel(L.text("事件 \(seq)，在审计日志中查看"))
        } else {
            time
        }
    }
}

/// The subtask's id, as the board and the timeline name it.
package struct SubtaskId: View {
    let id: String
    package init(_ id: String) { self.id = id }

    package var body: some View {
        Text(verbatim: id).font(.mono).foregroundStyle(Color.faint).lineLimit(1).fixedSize()
    }
}

/// A line of words with a rule on each side: something that happened to the whole conversation.
struct Divide: View {
    let text: String

    var body: some View {
        HStack(spacing: 12) {
            Color.line.frame(height: 1)
            Text(text).font(.note).foregroundStyle(Color.dim).multilineTextAlignment(.center).lineLimit(3).layoutPriority(1)
            Color.line.frame(height: 1)
        }
        .frame(maxWidth: .infinity)
    }
}

/// What the person said: at the right, on its own ground, with where it went under it.
package struct UserBubble: View {
    let run: RecordModel
    let text: String
    let images: [String]
    let via: String

    package init(run: RecordModel, text: String, images: [String] = [], via: String = "") {
        self.run = run
        self.text = text
        self.images = images
        self.via = via
    }

    package var body: some View {
        HStack(spacing: 0) {
            Spacer(minLength: 60)
            VStack(alignment: .trailing, spacing: 3) {
                VStack(alignment: .leading, spacing: 8) {
                    StoredImages(run: run, paths: images)
                    if !text.isEmpty { Text(text).selectable().fixedSize(horizontal: false, vertical: true) }
                }
                .padding(.horizontal, 14).padding(.vertical, 9)
                .background(Color.said, in: RoundedRectangle(cornerRadius: Radius.pane))
                if !via.isEmpty { Text(via).font(.fine).foregroundStyle(Color.faint) }
            }
            .frame(maxWidth: 560, alignment: .trailing)
        }
    }
}

extension View {
    /// The ground of a card in the conversation; one that waits on the person says so with its color.
    func slab(waits: Bool) -> some View {
        padding(.horizontal, 16).padding(.vertical, 14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(waits ? Color.youGround : Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
    }
}

extension RecordModel {
    /// The audit log at one event, or at everything about one subtask.
    package func showAudit(at seq: Int? = nil, subtask: String = "") {
        auditCat = "all"
        auditSubtask = subtask
        auditActor = ""
        highlight = seq
        panel = .audit
    }

    /// The subtask in the panel, when the task has it at the position shown.
    package func showSubtask(_ id: String?) {
        guard let id, shown.subtasks[id] != nil else { return }
        panel = .subtask(id)
    }
}
