import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

/// A member's page in a run: who it is, its subtasks, and its whole conversation.
struct MemberView: View {
    let run: RecordModel
    let memberId: String

    var body: some View {
        let st = run.shown
        let w = run.who(memberId)
        let subtasks = st.orderedSubtasks.filter { $0.member == memberId }
        // A page of its own that scrolls, like the subtask page: content taller than the window
        // must not push the window's layout around.
        ScrollView {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 12) {
                Avatar(initials: w.initials, color: w.color, size: 34, employee: w.employee)
                VStack(alignment: .leading, spacing: 2) {
                    Text(w.name).font(.display(.title2))
                    Text([w.agentName, w.model].filter { !$0.isEmpty }.joined(separator: " · ")).foregroundStyle(.secondary)
                }
                Spacer()
            }
            AdaptiveColumns(side: 300) {
                // A fixed height like the subtask page: the conversation scrolls inside its card,
                // not the page around it.
                SessionCard(run: run, st: st, title: L.text("会话"), info: st.session(.member(memberId)), target: .member(memberId))
                    .frame(height: 640)
                Card(padding: 12) {
                    HStack { Text(L.text("负责的子任务")).font(.headline); Spacer(); Text(verbatim: L.text("\(subtasks.count) 个")).font(.caption).foregroundStyle(.secondary) }
                    if subtasks.isEmpty { Text(memberId == "lead" ? L.text("负责人管规划和协调。") : L.text("还没有分配子任务。")).font(.callout).foregroundStyle(.secondary) }
                    ForEach(subtasks, id: \.id) { t in
                        let (l, tone) = t.pill
                        HStack {
                            Button(String("\(t.id) \(t.title)")) { run.show(.subtask(t.id)) }.buttonStyle(.link).lineLimit(2)
                            Spacer()
                            Pill(l, tone)
                        }
                    }
                }
            }
        }
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        }
    }
}
