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
                ChatView(run: run)
            } else if run.isLoop {
                LoopSessionView(run: run, loops: loops)
            } else if run.isConsolidation {
                ConsolidationView(run: run, memory: memory)
            } else {
                RunView(run: run)
            }
        }
        .id(run.id)
        // Links to local Markdown files in agent prose open in Janus; a path is seen from where they work.
        .environment(\.proseFolder, URL(fileURLWithPath: run.shown.run.workdir.isEmpty ? "/" : run.shown.run.workdir, isDirectory: true))
        .environment(\.openURL, OpenURLAction { DocLinks.handle($0, store: run.store, source: run.docs) })
    }

    private func opening(@ViewBuilder _ content: () -> some View) -> some View {
        VStack(spacing: 6) {
            Bar { EmptyView() }
            content().frame(maxWidth: .infinity, maxHeight: .infinity).pane()
        }
    }
}
