import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

/// How an Agent's account stands: that it ran out the last time it was used, until the person says
/// it is back or the next reply does, and each window its runtime last reported, in the service's
/// words (`quota`). Not shown for one that has neither (`has`).
// @project-doc docs/domains/20261031-run_lifecycle.md#quota_status
struct QuotaFact: View {
    let agents: AgentsStore
    let agent: JSON

    static func has(_ agent: JSON) -> Bool { agent["outOfQuotaAt"].double != nil || agent["quota"].truthy }

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            if let at = agent["outOfQuotaAt"].double {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(L.text("上次用到时用完了（\(L.ago(at, L.nowMs()))）")).foregroundStyle(Color.you)
                    Button(L.text("已经恢复")) { Task { await agents.quotaBack(agent["id"].str) } }.buttonStyle(.textLink)
                        .help(L.text("不再提示。之后用到时还是没有额度，会再告诉你"))
                }
            }
            let windows = agent["quota"]["windows"].array
            if !windows.isEmpty {
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 16, verticalSpacing: 4) {
                    ForEach(Array(windows.enumerated()), id: \.offset) { _, w in
                        GridRow {
                            Text(w["name"].str)
                            Text(w["used"].str).monospacedDigit().foregroundStyle(w.tone() == .amber ? Color.you : .primary)
                            Text(w["resets"].str).foregroundStyle(Color.dim)
                        }
                    }
                }
            }
            if agent["quota"].truthy {
                Text(agent["quota"]["note"].str).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
