import Foundation
import JanusBase

/// The form sheet over the window: one at a time, each with what it opens on
/// (docs/architecture/20261206-macos_ui_conventions.md#overlays). Every sheet the app opens is a
/// case here, shown in one place (`SheetRouter`), so two can never ask for the window at once.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#overlays
enum AppSheet: Identifiable {
    /// The guide for a new Janus.
    case guide
    /// A team (`AppStore.blankTeam` for a new one), its shared context, a Loop, a team memory's entry.
    case team(JSON)
    case sharedContext(JSON)
    case loop(JSON)
    case memory(JSON)
    /// A digital employee, an Agent (as drafted), a skill and an MCP server of the library: sheets of
    /// the settings panel, over it.
    case employee(JSON)
    case agent(JSON)
    case skill(JSON)
    case mcp(AppStore.McpEditing)
    /// The digital employees a chat proposed, as the person ticks and changes them.
    case proposal(AppStore.ProposalSheet)
    /// A goal the steward drafted for a team, a tidying plan (by id), a follow-up going to a team.
    case stewardDraft(String)
    case stewardPlan(String)
    case followUpSend(FollowUpSend)
    /// A wiki page's Markdown, as it was when opened.
    case wikiPage(JSON)
    /// An account being connected to the steward, as its sheet goes through it.
    case connect(StewardConnect)

    /// The same sheet while it shows, whatever is changed in it: another id replaces it.
    var id: String {
        switch self {
        case .guide: "guide"
        case .team(let t): "team:\(t["id"].str)"
        case .sharedContext(let t): "shared-context:\(t["id"].str)"
        case .loop(let l): "loop:\(l["id"].str)"
        case .memory(let m): "memory:\(m["id"].str)"
        case .employee(let e): "employee:\(e["id"].str)"
        case .agent(let a): "agent:\(a["id"].str)"
        case .skill(let s): "skill:\(s["id"].str)"
        case .mcp(let e): "mcp:\(e.id)"
        case .proposal(let p): "proposal:\(p.chat):\(p.proposal.id)"
        case .stewardDraft(let id): "steward-draft:\(id)"
        case .stewardPlan(let id): "steward-plan:\(id)"
        case .followUpSend(let s): "follow-up:\(s.id)"
        case .wikiPage(let p): "wiki:\(p["name"].str)"
        case .connect(let c): "connect:\(c.preset["preset"].str)"
        }
    }
}

extension AppStore {
    /// Show `sheet`, in place of the one showing. While the macOS permissions review is up (a
    /// sheet of the window shown before the pages), it waits and shows once that closes.
    func show(_ sheet: AppSheet) {
        if permissions.reviewPresented {
            sheetsWaiting.append(sheet)
            return
        }
        self.sheet = sheet
    }

    /// The person closed the sheet (Cancel, Esc, its own button): what closing it keeps, then
    /// the next one waiting. A proposal keeps what was ticked and changed for the next time it
    /// opens; the guide is not shown by itself again; a connection under way is given up.
    func closeSheet() {
        switch sheet {
        case .proposal(let p): proposalDrafts[p.chat] = p
        case .guide: guide.seen = true
        case .connect(let c): if let flow = c.flowId { Task { await dropConnect(flow) } }
        default: break
        }
        sheet = nil
        showWaiting()
    }

    /// The sheets that waited for the permissions review, now that it closed.
    func showWaiting() {
        guard !permissions.reviewPresented, sheet == nil, !sheetsWaiting.isEmpty else { return }
        sheet = sheetsWaiting.removeFirst()
    }

    /// What one kind of sheet opens on while it shows; setting it opens that sheet (or changes
    /// it in place while it shows), and nil closes it if it is the one showing. A feature's store
    /// reads and sets its own sheets with these.
    func sheet<T>(_ read: (AppSheet) -> T?) -> T? { sheet.flatMap(read) }

    func setSheet<T>(_ value: T?, _ make: (T) -> AppSheet, _ read: (AppSheet) -> T?) {
        if let value {
            if sheet.flatMap(read) != nil { sheet = make(value) } else { show(make(value)) }
        } else if sheet.flatMap(read) != nil {
            sheet = nil
        }
    }

    var editingTeam: JSON? {
        get { sheet { if case .team(let t) = $0 { t } else { nil } } }
        set { setSheet(newValue, AppSheet.team) { if case .team(let t) = $0 { t } else { nil } } }
    }
    /// Team whose shared context is edited in its own sheet; its `sharedContext` is what the sheet
    /// opens with (the saved text, or that with a lead's suggested lines added).
    var editingSharedContext: JSON? {
        get { sheet { if case .sharedContext(let t) = $0 { t } else { nil } } }
        set { setSheet(newValue, AppSheet.sharedContext) { if case .sharedContext(let t) = $0 { t } else { nil } } }
    }
    /// Loop made or edited in the sheet (empty id for a new one).
    var editingLoop: JSON? {
        get { sheet { if case .loop(let l) = $0 { l } else { nil } } }
        set { setSheet(newValue, AppSheet.loop) { if case .loop(let l) = $0 { l } else { nil } } }
    }
    /// A team memory's entry read or changed in the sheet.
    var editingMemory: JSON? {
        get { sheet { if case .memory(let m) = $0 { m } else { nil } } }
        set { setSheet(newValue, AppSheet.memory) { if case .memory(let m) = $0 { m } else { nil } } }
    }
    /// Employee edited in the sheet (empty id for a new one). The sheet belongs to the settings
    /// panel, so it opens only through `editEmployee`, which opens the panel too.
    var editingEmployee: JSON? { sheet { if case .employee(let e) = $0 { e } else { nil } } }
    var editingMcp: McpEditing? {
        get { sheet { if case .mcp(let e) = $0 { e } else { nil } } }
        set { setSheet(newValue, AppSheet.mcp) { if case .mcp(let e) = $0 { e } else { nil } } }
    }
    /// The sheet that creates the digital employees a chat proposed, while it is open.
    var proposalSheet: ProposalSheet? {
        get { sheet { if case .proposal(let p) = $0 { p } else { nil } } }
        set { setSheet(newValue, AppSheet.proposal) { if case .proposal(let p) = $0 { p } else { nil } } }
    }
    /// The guide is showing.
    var guideShown: Bool { if case .guide = sheet { true } else { false } }
}
