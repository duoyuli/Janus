import JanusBase
import SwiftUI

/// The form sheet the window shows (`AppStore.sheet`), each by what it opens on. The window has
/// this one place for sheets, so opening one from another (a memory's line taken into the shared
/// context) replaces it rather than waiting for it to close.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#overlays
struct SheetRouter: View {
    let stores: AppStores
    let sheet: AppSheet
    private var store: AppStore { stores.root }

    var body: some View {
        switch sheet {
        case .guide: GuideSheet(stores: stores)
        case .team(let t): TeamEditor(store: store, original: t)
        case .sharedContext(let t): SharedContextEditor(store: store, original: t)
        case .loop(let l): LoopEditor(store: store, original: l)
        case .memory(let m): MemoryEditor(store: store, original: m)
        case .employee(let e): EmployeeEditor(store: store, original: e)
        case .agent(let d): AgentEditor(store: store, draft: d)
        case .skill(let d): SkillEditor(store: store, draft: d)
        case .mcp(let e):
            McpEditor(store: store, start: e.edit, item: e.item, json: e.json, note: e.note, remove: e.item.map { i in { store.removeMcp(i) } })
        case .proposal: ProposalSheetView(store: store)
        case .stewardDraft(let id):
            let teams = store.steward?["teams"] ?? .null
            if let d = teams["drafts"].array.first(where: { $0["id"].str == id }) {
                StewardDraftSheet(store: store, draft: d, teams: teams) { store.stewardGoalDraft = nil }
            } else {
                // Sent, let go or lapsed meanwhile.
                gone(L.text("这个草稿已经处理过了"))
            }
        case .stewardPlan(let id):
            if let p = store.steward?["today"]["tidyPlans"].array.first(where: { $0["id"].str == id }) {
                StewardPlanSheet(store: store, plan: p) { store.stewardPlan = nil }
            } else {
                // Run, set aside or replaced meanwhile.
                gone(L.text("这份收拾方案已经处理过了"))
            }
        case .followUpSend: StewardFollowUpSendSheet(store: store)
        case .wikiPage(let p): StewardWikiEditor(store: store, page: p)
        case .connect: StewardConnectSheet(store: store)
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
