import JanusBase
import JanusDesign
import JanusProjects
import JanusRuns
import JanusSettings
import JanusSolos
import JanusState
import JanusSteward
import SwiftUI

/// The form sheet the window shows (`AppStore.sheet`), each by what it opens on. The window has
/// this one place for sheets, so opening one from another (a memory's line taken into the shared
/// context) replaces it rather than waiting for it to close.
struct SheetRouter: View {
    let stores: AppStores
    private var agents: AgentsStore { stores.agents }
    private var library: LibraryStore { stores.library }
    private var memory: MemoryStore { stores.memory }
    private var loops: LoopsStore { stores.loops }
    private var steward: StewardStore { stores.steward }
    let sheet: AppSheet
    private var store: AppStore { stores.root }

    var body: some View {
        form.environment(\.noticeHost, store)
    }

    @ViewBuilder private var form: some View {
        switch sheet {
        case .guide: GuideSheet(stores: stores)
        case .newProject: NewProjectSheet(store: store, start: stores.start)
        case .project(let p): ProjectSheet(store: store, project: p)
        case .sharedContext(let d): SharedContextSheet(store: store, draft: d)
        case .preset(let d): PresetSheet(store: store, start: stores.start, original: d)
        case .loop(let l): LoopEditor(store: store, loops: loops, original: l)
        case .memory(let m): MemoryEditor(store: store, memory: memory, original: m)
        case .employee(let e): EmployeeEditor(store: store, agents: agents, original: e)
        case .agent(let d): AgentEditor(store: store, agents: agents, draft: d)
        case .skill(let d): SkillEditor(store: store, library: library, draft: d)
        case .mcp(let e):
            McpEditor(store: store, library: library, start: e.edit, item: e.item, json: e.json, note: e.note, remove: e.item.map { i in { library.remove(i) } })
        case .proposal: ProposalSheetView(store: store)
        case .followUpSend: StewardFollowUpSendSheet(store: store, steward: steward)
        case .routine(let r): StewardRoutineSheet(store: store, steward: steward, original: r)
        case .wikiPage(let p): StewardWikiEditor(steward: steward, page: p)
        case .connect: StewardConnectSheet(store: store, steward: steward)
        case .goal(let run): GoalSheet(run: run)
        case .whatsNew(let w): WhatsNewSheet(store: store, whatsNew: w)
        }
    }

    private func gone(_ text: String) -> some View {
        VStack(spacing: 12) {
            Text(text).foregroundStyle(Color.dim)
            Button(L.text("关闭")) { store.closeSheet() }
        }
        .padding(24).frame(width: 360)
    }
}
