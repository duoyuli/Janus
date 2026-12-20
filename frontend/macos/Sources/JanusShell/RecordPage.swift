import JanusBase
import JanusDesign
import JanusRuns
import JanusSession
import JanusSolos
import JanusState
import SwiftUI

/// An open record, laid out by its kind: a chat, a Loop's session, a consolidation of the team
/// memory, or a goal run (`RunView`); its title, its toolbar, and where links in it open.
struct RecordPage: View {
    let run: RecordModel
    let loops: LoopsStore
    let memory: MemoryStore

    var body: some View {
        Group {
            if let err = run.loadError, !run.loaded {
                ProblemPage(problem: err, store: run.store) { await run.read() }
            } else if !run.loaded {
                ProgressView(L.text("正在读取…")).frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if run.isChat {
                // A chat is one conversation: no workbench, audit or member pages.
                ChatView(run: run)
            } else if run.isLoop {
                // A Loop's session: the Loop's page.
                LoopView(run: run, loops: loops)
            } else if run.isConsolidation {
                // A consolidation of the team memory: one turn of the lead over the memories.
                ConsolidationView(run: run, memory: memory)
            } else {
                RunView(run: run)
            }
        }
        .navigationTitle(run.state.page.title)
        .navigationSubtitle(run.state.page.subtitle ?? "")
        .toolbar {
            if run.isChat {
                ChatToolbar(run: run)
            } else if !run.isLoop && !run.isConsolidation {
                RunToolbar(run: run)
            }
        }
        // Links to local Markdown files in agent prose open in Janus.
        .environment(\.openURL, OpenURLAction { DocLinks.handle($0, store: run.store, source: run.docs) })
    }
}
