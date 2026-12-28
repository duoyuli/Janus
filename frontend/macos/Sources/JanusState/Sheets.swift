import Foundation
import JanusBase
import JanusPlatform
import JanusWire

/// The form sheet over the window: one at a time, each with what it opens on. Every sheet the app
/// opens is a case here, shown in one place (`SheetRouter`), so two can never ask for the window at
/// once.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#overlays
package enum AppSheet: Identifiable {
    /// The guide for a new Janus.
    case guide
    /// A new project, a project's settings, its shared context, a preset, a Loop, a project memory's entry.
    case newProject
    case project(Project)
    case sharedContext(SharedContextDraft)
    case preset(PresetDraft)
    case loop(JSON)
    case memory(JSON)
    /// A new digital employee, an Agent (as drafted), a skill and an MCP server of the library: sheets
    /// over the settings.
    case employee(JSON)
    case agent(JSON)
    case skill(JSON)
    case mcp(AppStore.McpEditing)
    /// The digital employees a chat proposed, as the person ticks and changes them.
    case proposal(AppStore.ProposalSheet)
    /// A steward's follow-up going to a project or a chat.
    case followUpSend(FollowUpSend)
    /// A routine of the steward's being changed, as its row was when opened.
    case routine(JSON)
    /// A wiki page's Markdown, as it was when opened.
    case wikiPage(JSON)
    /// An account being connected to the steward, as its sheet goes through it.
    case connect(StewardConnect)
    /// A task's goal, to read whole and change.
    case goal(RecordModel)
    /// What the versions of Janus changed, to read.
    case whatsNew(WhatsNew)

    /// The same sheet while it shows, whatever is changed in it: another id replaces it.
    package var id: String {
        switch self {
        case .guide: "guide"
        case .newProject: "new-project"
        case .project(let p): "project:\(p.id)"
        case .sharedContext(let d): "shared-context:\(d.project)"
        case .preset(let d): "preset:\(d.id)"
        case .loop(let l): "loop:\(l["id"].str)"
        case .memory(let m): "memory:\(m["id"].str)"
        case .employee(let e): "employee:\(e["id"].str)"
        case .agent(let a): "agent:\(a["id"].str)"
        case .skill(let s): "skill:\(s["id"].str)"
        case .mcp(let e): "mcp:\(e.id)"
        case .proposal(let p): "proposal:\(p.chat):\(p.proposal.id)"
        case .followUpSend(let s): "follow-up:\(s.id)"
        case .routine(let r): "routine:\(r["n"].int ?? 0)"
        case .wikiPage(let p): "wiki:\(p["name"].str)"
        case .connect(let c): "connect:\(c.preset["preset"].str)"
        case .goal(let run): "goal:\(run.id)"
        case .whatsNew: "whats-new"
        }
    }
}

/// What changed as its sheet opens: the newer version first, then the one running, and which of them
/// shows. A check that finds another version while it is read changes nothing in it.
package struct WhatsNew: Equatable {
    package let versions: [VersionNotes]
    package var shown = 0
    package init(_ versions: [VersionNotes]) { self.versions = versions }
}

/// A project's shared context as its sheet opens: the saved text, or that with lines added.
package struct SharedContextDraft: Equatable {
    package let project: String
    package let text: String
    package init(project: String, text: String) {
        self.project = project
        self.text = text
    }
}

/// A preset as its sheet opens: one saved (its id), or a team to keep as a new one.
package struct PresetDraft: Equatable {
    /// Empty for a new one.
    package let id: String
    package var name: String
    package var crew: Crew
    /// The task whose team is kept, told once it is; nil from Settings and the start page.
    package let from: String?
    package init(id: String = "", name: String = "", crew: Crew, from: String? = nil) {
        self.id = id
        self.name = name
        self.crew = crew
        self.from = from
    }
    /// The preset `p` as its sheet opens on it.
    package init(_ p: Preset) { self.init(id: p.id, name: p.name, crew: p.crew) }
}

extension AppStore {
    /// Show `sheet`, in place of the one showing. While the macOS permissions review is up (a
    /// sheet of the window shown before the pages), it waits and shows once that closes.
    package func show(_ sheet: AppSheet) {
        if permissions.reviewPresented {
            sheetsWaiting.append(sheet)
            return
        }
        self.sheet = sheet
    }

    /// The person closed the sheet (Cancel, Esc, its own button): what closing it keeps, then
    /// the next one waiting. A proposal keeps what was ticked and changed for the next time it
    /// opens; the guide is not shown by itself again; a connection under way is given up.
    package func closeSheet() {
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
    package func showWaiting() {
        guard !permissions.reviewPresented, sheet == nil, !sheetsWaiting.isEmpty else { return }
        sheet = sheetsWaiting.removeFirst()
    }

    /// What one kind of sheet opens on while it shows; setting it opens that sheet (or changes
    /// it in place while it shows), and nil closes it if it is the one showing. A feature's store
    /// reads and sets its own sheets with these.
    package func sheet<T>(_ read: (AppSheet) -> T?) -> T? { sheet.flatMap(read) }

    package func setSheet<T>(_ value: T?, _ make: (T) -> AppSheet, _ read: (AppSheet) -> T?) {
        if let value {
            if sheet.flatMap(read) != nil { sheet = make(value) } else { show(make(value)) }
        } else if sheet.flatMap(read) != nil {
            sheet = nil
        }
    }

    /// The new employee being written in the sheet. It opens only through `editEmployee`, which opens
    /// the settings under it.
    package var editingEmployee: JSON? { sheet { if case .employee(let e) = $0 { e } else { nil } } }
    /// The sheet that creates the digital employees a chat proposed, while it is open.
    package var proposalSheet: ProposalSheet? {
        get { sheet { if case .proposal(let p) = $0 { p } else { nil } } }
        set { setSheet(newValue, AppSheet.proposal) { if case .proposal(let p) = $0 { p } else { nil } } }
    }
    /// What the versions changed, while its sheet is open.
    package var whatsNew: WhatsNew? {
        get { sheet { if case .whatsNew(let w) = $0 { w } else { nil } } }
        set { setSheet(newValue, AppSheet.whatsNew) { if case .whatsNew(let w) = $0 { w } else { nil } } }
    }
    /// The guide is showing.
    package var guideShown: Bool { if case .guide = sheet { true } else { false } }
}
