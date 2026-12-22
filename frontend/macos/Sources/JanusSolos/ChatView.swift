import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

/// A chat's page, the same as a task's with one on it: no timeline over the conversation, and what
/// it works in said in the composer. Bringing others in makes it a task on the same page.
// @project-doc docs/domains/20261120-chats.md#chat_app
package struct ChatView: View {
    let run: RecordModel

    package init(run: RecordModel) {
        self.run = run
    }

    package var body: some View {
        SessionPage(run: run, plan: L.text("计划"), note: run.projectName.map { L.text("直接改 \($0)") } ?? L.text("临时对话，在单独的文件夹里")) {
            EmptyView()
        } pane: { _ in
            let steps = run.shown.session(.member("lead")).plan
            PanelScroll {
                if steps.isEmpty { EmptyNote(L.text("一个人做的小事通常没有计划。它列了计划时显示在这里。")) } else { PlanSteps(steps: steps) }
            }
        }
        // Opening a chat opens its session if it was closed, so its controls are there before
        // anything is sent (docs/domains/20261120-chats.md#chat_session).
        .task(id: run.id) { await run.act(.open) }
    }
}
