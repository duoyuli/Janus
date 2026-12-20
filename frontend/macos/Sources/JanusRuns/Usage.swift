import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

// The usage ledger on the run page (docs/architecture/20261206-macos_run_page.md#usage_ledger). The
// numbers come from `Served.Record.usage`; these views only lay them out.

/// The run's usage ledger, opened from the run card's summary line (W1 F3). It is the expanded
/// body only: the summary line already names the totals and their completeness, so the body does
/// not repeat the card title, the completeness capsule or the reminders. Its rows and the subtask and
/// member detail are the server's words (`UsageWords`). A missing number is written in words and
/// never as 0.
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_ledger
struct UsageSection: View {
    let run: RecordModel
    let st: Served.Record
    /// The second-level subtask and member list, closed until asked for.
    @Local private var detail = false

    var body: some View {
        let u = run.usage
        VStack(alignment: .leading, spacing: 9) {
            Divider()
            ForEach(u.words.rows) { row in
                KVRow(label: row.label, value: row.value).help(row.help)
            }
            HStack(spacing: 8) {
                Text(verbatim: u.words.sessions).font(.caption).foregroundStyle(.secondary)
                Spacer()
                FoldButton(open: detail, accent: true) { detail.toggle() } label: {
                    Text(detail ? L.text("收起明细") : L.text("子任务与成员明细")).font(.callout)
                }
                .help(L.text("按子任务和成员拆开看用量"))
                .accessibilityLabel(detail ? L.text("收起子任务与成员明细") : L.text("展开子任务与成员明细"))
            }
            if detail { details(u.words) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L.text("这次任务的用量明细"))
    }

    @ViewBuilder private func details(_ u: UsageWords) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            if u.subtasks.isEmpty && u.members.isEmpty {
                Text(L.text("还没有子任务和会话。")).font(.caption).foregroundStyle(.secondary)
            }
            ForEach(u.subtasks, id: \.id) { scope in
                Button { run.show(.subtask(scope.id)) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        SubtaskTag(id: scope.id)
                        Text(st.subtasks[scope.id]?.title ?? "").font(.callout).lineLimit(1)
                        Spacer(minLength: 8)
                        Text(verbatim: scope.text).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .contentShape(Rectangle())
                    .hoverable(Radius.control)
                }
                .buttonStyle(.plain)
                .help(scope.help)
            }
            if !u.subtasks.isEmpty && !u.members.isEmpty { Divider() }
            ForEach(u.members, id: \.id) { member in
                Button { run.page = .member(member.id) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        let w = run.who(member.id)
                        Avatar(initials: w.initials, color: w.color, size: 14, employee: w.employee)
                        Text(w.name).font(.callout).lineLimit(1)
                        if member.id == "lead", w.name != L.text("负责人") { Text(L.text("负责人")).font(.caption2).foregroundStyle(.secondary) }
                        Spacer(minLength: 8)
                        Text(verbatim: member.text).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .contentShape(Rectangle())
                    .hoverable(Radius.control)
                }
                .buttonStyle(.plain)
                .help(member.help)
            }
        }
        .padding(.leading, 4)
    }
}
