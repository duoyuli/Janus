import JanusBase
import JanusDesign
import JanusRuns
import JanusSession
import JanusSolos
import JanusState
import SwiftUI

/// An open record, laid out by its kind: a chat, a Loop's session, a consolidation of a project's
/// memory, or a task; and where links in it open.
struct RecordPage: View {
    let run: RecordModel
    let loops: LoopsStore
    let memory: MemoryStore

    var body: some View {
        Group {
            if let err = run.loadError, !run.loaded {
                opening { ProblemPage(problem: err, store: run.store) { await run.read() } }
            } else if !run.loaded {
                opening { ProgressView(L.text("正在读取…")) }
            } else if run.isChat {
                ChatView(run: run) { WorkBeside(host: run, work: $0) }
            } else if run.isLoop {
                LoopSessionView(run: run, loops: loops)
            } else if run.isConsolidation {
                ConsolidationView(run: run, memory: memory)
            } else {
                RunView(run: run)
            }
        }
        .id(run.id)
        .linksOpen(from: run)
    }

    private func opening(@ViewBuilder _ content: () -> some View) -> some View {
        VStack(spacing: 6) {
            Bar { EmptyView() }
            content().frame(maxWidth: .infinity, maxHeight: .infinity).pane()
        }
    }
}

/// A piece of work handed out, in the panel beside the conversation that did: a chat or a task.
private struct WorkBeside: View {
    let host: RecordModel
    let work: RecordModel

    var body: some View {
        let chat = work.isChat
        let plan = !chat ? L.text("验收标准") : work.shown.session(.member("lead")).plan.isEmpty ? nil : L.text("计划")
        WorkPanel(host: host, work: work, plan: plan, queued: !chat && QueuedWork.holds(work)) { open in
            if let open {
                if chat { ChatPlan(run: work) } else { RunPane(run: work, open: open) }
            } else {
                QueuedWork(run: work)
            }
        }
        .opensChat(work)
        .linksOpen(from: work)
    }
}

private extension View {
    /// Links to local Markdown files in agent prose open in Janus; a path is seen from where they work.
    func linksOpen(from run: RecordModel) -> some View {
        let folder = run.shown.run.workdir
        return environment(\.proseFolder, URL(fileURLWithPath: folder.isEmpty ? "/" : folder, isDirectory: true))
            .environment(\.openURL, OpenURLAction { DocLinks.handle($0, store: run.store, source: run.docs) })
    }
}
