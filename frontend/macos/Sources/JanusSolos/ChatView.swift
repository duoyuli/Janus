import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

/// A chat's page, the same as a task's with one on it: no timeline over the conversation, and what
/// it works in said in the composer. Bringing others in makes it a task on the same page. `beside`
/// draws the work it handed out that the panel shows, a chat or a task.
package struct ChatView<Beside: View>: View {
    let run: RecordModel
    @ViewBuilder let beside: (RecordModel) -> Beside

    package init(run: RecordModel, @ViewBuilder beside: @escaping (RecordModel) -> Beside) {
        self.run = run
        self.beside = beside
    }

    package var body: some View {
        let page = run.shown.page
        SessionPage(run: run, plan: L.text("计划"), note: page.note ?? page.copy?.note ?? run.projectName.map { L.text("直接改 \($0)") } ?? L.text("临时对话，在单独的文件夹里")) {
            EmptyView()
        } pane: { open in
            if case .work = open {
                if let work = run.work { beside(work).id(work.id) }
            } else {
                ChatPlan(run: run)
            }
        }
        .opensChat(run)
    }
}

/// What a chat's agent said it would do, step by step.
package struct ChatPlan: View {
    let run: RecordModel

    package init(run: RecordModel) { self.run = run }

    package var body: some View {
        let steps = run.shown.session(.member("lead")).plan
        PanelScroll {
            if steps.isEmpty { EmptyNote(L.text("一个人做的小事通常没有计划。它列了计划时显示在这里。")) } else { PlanSteps(steps: steps) }
        }
    }
}

extension View {
    /// Looking at a chat opens its session if it was closed, so its controls are there before
    /// anything is sent.
    package func opensChat(_ run: RecordModel) -> some View {
        task(id: run.loaded && run.isChat ? run.id : nil) { if run.loaded, run.isChat { await run.act(.open) } }
    }
}
