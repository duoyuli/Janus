import JanusBase
import JanusSettings
import JanusSolos
import JanusState
import JanusSteward
import SwiftUI

/// The form sheet the window shows (`AppStore.sheet`), each by what it opens on. The window has
/// this one place for sheets, so opening one from another (a memory's line taken into the shared
/// context) replaces it rather than waiting for it to close.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#overlays
struct SheetRouter: View {
    let stores: AppStores
    private var teams: TeamsStore { stores.teams }
    private var agents: AgentsStore { stores.agents }
    private var library: LibraryStore { stores.library }
    private var memory: MemoryStore { stores.memory }
    private var loops: LoopsStore { stores.loops }
    private var steward: StewardStore { stores.steward }
    let sheet: AppSheet
    private var store: AppStore { stores.root }

    var body: some View {
        switch sheet {
        case .guide: GuideSheet(stores: stores)
        case .team(let t): TeamEditor(store: store, teams: teams, original: t)
        case .sharedContext(let t): SharedContextEditor(store: store, original: t)
        case .loop(let l): LoopEditor(store: store, loops: loops, original: l)
        case .memory(let m): MemoryEditor(store: store, memory: memory, original: m)
        case .employee(let e): EmployeeEditor(store: store, agents: agents, original: e)
        case .agent(let d): AgentEditor(store: store, agents: agents, draft: d)
        case .skill(let d): SkillEditor(store: store, library: library, draft: d)
        case .mcp(let e):
            McpEditor(store: store, library: library, start: e.edit, item: e.item, json: e.json, note: e.note, remove: e.item.map { i in { library.removeMcp(i) } })
        case .proposal: ProposalSheetView(store: store)
        case .stewardDraft(let id):
            let teams = steward.view?["teams"] ?? .null
            if let d = teams["drafts"].array.first(where: { $0["id"].str == id }) {
                StewardDraftSheet(store: store, steward: steward, draft: d, teams: teams) { steward.stewardGoalDraft = nil }
            } else {
                // Sent, let go or lapsed meanwhile.
                gone(L.text("这个草稿已经处理过了"))
            }
        case .stewardPlan(let id):
            if let p = steward.view?["today"]["tidyPlans"].array.first(where: { $0["id"].str == id }) {
                StewardPlanSheet(steward: steward, plan: p) { steward.stewardPlan = nil }
            } else {
                // Run, set aside or replaced meanwhile.
                gone(L.text("这份收拾方案已经处理过了"))
            }
        case .followUpSend: StewardFollowUpSendSheet(store: store, steward: steward)
        case .wikiPage(let p): StewardWikiEditor(steward: steward, page: p)
        case .connect: StewardConnectSheet(store: store, steward: steward)
        }
    }

    private func gone(_ text: String) -> some View {
        VStack(spacing: 12) {
            Text(text).foregroundStyle(.secondary)
            Button(L.text("关闭")) { store.closeSheet() }
        }
        .padding(24).frame(width: 360)
    }
}
