import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// A task's plan in the panel: what each piece is checked against and with what evidence, the
/// pieces and how they stand, who is on it, and what it used.
struct PlanPane: View {
    let run: RecordModel
    let st: Served.Record

    var body: some View {
        let tasks = st.orderedSubtasks
        let checked = tasks.filter { !$0.accept.isEmpty || !$0.checks.isEmpty }
        PanelScroll {
            VStack(alignment: .leading, spacing: 26) {
                part(L.text("验收标准")) {
                    if checked.isEmpty { EmptyNote(L.text("负责人拆好子任务后，每一件的验收标准和依据显示在这里。")) }
                    ForEach(checked, id: \.id) { AcceptanceRow(run: run, st: st, task: $0) }
                }
                if !tasks.isEmpty {
                    part(L.text("子任务")) { ForEach(tasks, id: \.id) { SubtaskRow(run: run, st: st, id: $0.id) } }
                }
                part(L.text("成员")) { ForEach(st.members, id: \.id) { member($0) } }
                part(L.text("用量")) { UsageSection(run: run, st: st) }
            }
        }
    }

    private func part(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(title).font(.section).accessibilityAddTraits(.isHeader).padding(.bottom, 8)
            content()
        }
    }

    private func member(_ m: MemberLine) -> some View {
        let w = run.who(m.id)
        return Line(action: { run.panel = .member(m.id) }) {
            Face(w.person, size: 22)
        } content: {
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 8) {
                    Text(w.name).lineLimit(1)
                    if w.lead { Tag(L.text("负责人")) }
                    if m.left { Tag(L.text("已离开")) }
                }
                Text(verbatim: [m.line, m.stats].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")).font(.note).foregroundStyle(Color.faint).lineLimit(1)
            }
        } trail: {
            Text(verbatim: m.pill.0).font(.note).foregroundStyle(m.pill.1.needsPerson ? Color.you : .faint)
        }
        .opacity(m.left ? 0.6 : 1)
    }
}

/// The run's usage ledger (docs/architecture/20261206-macos_run_page.md#usage_ledger): its totals in a
/// line, the rows under it, and each subtask's and member's share on request, in the server's words
/// (`UsageWords`). A missing number is written in words and never as 0.
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_ledger
struct UsageSection: View {
    let run: RecordModel
    let st: Served.Record

    var body: some View {
        let u = run.usage.words
        VStack(alignment: .leading, spacing: 10) {
            Group {
                if run.elapsedTicks {
                    TimelineView(.periodic(from: .now, by: 1)) { ctx in total(now: ctx.date.timeIntervalSince1970 * 1000) }
                } else {
                    total(now: L.nowMs())
                }
            }
            if let line = u.reminders { Note(text: line, tone: .amber) }
            VStack(alignment: .leading, spacing: 6) {
                ForEach(u.rows) { row in KVRow(label: row.label, value: row.value).help(row.help) }
            }
            Text(verbatim: u.sessions).font(.note).foregroundStyle(Color.faint)
            Fold(L.text("每个子任务和成员用了多少")) {
                if u.subtasks.isEmpty && u.members.isEmpty { EmptyNote(L.text("还没有子任务和会话。")) }
                ForEach(u.subtasks, id: \.id) { scope in
                    row(scope.text, help: scope.help) { run.showSubtask(scope.id) } label: {
                        SubtaskId(scope.id)
                        Text(st.subtasks[scope.id]?.title ?? "").lineLimit(1)
                    }
                }
                ForEach(u.members, id: \.id) { m in
                    let w = run.who(m.id)
                    row(m.text, help: m.help) { run.panel = .member(m.id) } label: {
                        Face(w.person, size: 16)
                        Text(w.name).lineLimit(1)
                    }
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L.text("这次任务的用量明细"))
    }

    private func total(now: Double) -> some View {
        let (line, voice) = run.usageCard(at: now)
        return Text(verbatim: line).foregroundStyle(Color.dim).help(voice)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(voice)
    }

    private func row(_ text: String, help: String, action: @escaping () -> Void, @ViewBuilder label: () -> some View) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                label()
                Spacer(minLength: 8)
                Text(verbatim: text).foregroundStyle(Color.faint).lineLimit(1)
            }
            .font(.note).contentShape(Rectangle())
        }
        .buttonStyle(.plain).hoverable(Radius.chip)
        .help(help)
    }
}
