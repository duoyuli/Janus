import AppKit
import Foundation
import JanusBase
import JanusDesign
import JanusPlatform
import JanusWire
import Observation
import SwiftUI

/// Where the main window is.
package enum Screen: Hashable {
    case start(StartPlace)       // say what to do, and who does it
    case inbox                   // what everything waits on the person for
    case steward                 // the steward, apart from the projects
    case project(String)         // a project's page
    case loops(String)           // a project's Loops
    case memory(String)          // a project's memory
    case run(String)             // goal run id
    case solo(String)            // Solo id: a chat, a Loop's session, a consolidation
}

/// Where what is started goes: any project the person picks there, one it was opened in, or none.
package enum StartPlace: Hashable {
    case anywhere
    case project(String)
    case loose
}

extension Screen {
    /// The page of record `id`, a goal run's or a Solo's.
    package static func record(_ id: String, _ owner: Owner) -> Screen { owner == .solo ? .solo(id) : .run(id) }

    /// The record the screen shows, if it shows one.
    package var record: (id: String, owner: Owner)? {
        switch self {
        case .run(let id): (id, .run)
        case .solo(let id): (id, .solo)
        default: nil
        }
    }
}

/// The sections of settings panes that other places link to directly, each in its pane.
package enum SettingsSection: String, Hashable {
    /// 关于 › 更新.
    case updates
    /// 关于 › 帮助 › 反馈问题, unfolded and ready to type in.
    case feedback
    /// 权限 › 本机环境: what of the home folder agents may use.
    case hostEnv
    /// 管家 › 聊天渠道.
    case channels
    /// 管家 › 隐私: 「关于你」, who the person is, and the consent.
    case privacy
    /// 管家 › Wiki: how often it organizes, and the Git repository the wiki syncs to.
    case stewardWiki = "steward-wiki"

    var tab: AppStore.SettingsTab {
        switch self {
        case .updates, .feedback: .about
        case .hostEnv: .permissions
        case .channels, .privacy, .stewardWiki: .steward
        }
    }
}

/// Global state: setup objects (Agents, employees, presets, projects), the sidebar's records, runtimes.
/// Everything is read from the orchestrator; nothing here is the source of truth.
@Observable @MainActor
package final class AppStore {
    package let api: API
    /// The app's services and effects, shared by every store (`AppServices`).
    package let services: AppServices
    package let permissions: MacPermissions
    package var meta: JSON = .null
    package var agents: [JSON] = []
    package var employees: [Employee] = []
    package var projects: [Project] = []
    /// Teams kept to be used again, in any project.
    package var presets: [Preset] = []
    /// The projects with what was done in them lately, the loose chats and what waits or works, as
    /// the sidebar shows them (`GET /api/sidebar`).
    package var sidebar = SidebarView()
    /// The projects the person moved that the server has not answered for (`AppStore+ProjectOrder.swift`).
    @ObservationIgnored var projectMoves = ProjectMoves()
    /// The time zone Janus keeps time in, with the zones to choose from (`GET /api/time-zone`).
    package var timeZone: JSON?
    /// The time zone panel of Settings › 通用: open or not, and what is typed in its search.
    package var timeZonePick = TimeZonePick()
    /// Whether other devices may open the Artifact pages, and what Settings › 通用 says of it
    /// (`GET /api/other-devices`).
    package var otherDevices: JSON?
    /// The links for other devices under an Artifact's card, while they show.
    package var artifactLinks: ArtifactLinks?
    /// The card links were last asked for from, while it is there: an answer for another does not show.
    @ObservationIgnored var linksAskedFor: String?
    /// The tab of the panel beside the steward's conversation, nil while the panel is closed: other
    /// pages and the demonstration take the person to one.
    package var stewardTab: StewardTab? = .today {
        didSet {
            stewardPlaced = true
            if stewardTab == nil { stewardPanelFull = false }
        }
    }
    /// Whether that panel is where it was put: the page was laid out once, or a tab was opened or closed.
    @ObservationIgnored private var stewardPlaced = false

    /// The steward's page is laid out. Where the panel would cover the conversation (`narrow`), it
    /// starts without it, unless a tab was opened before: the first one included, which it starts on.
    package func placeSteward(narrow: Bool) {
        if !stewardPlaced, narrow { stewardTab = nil }
        stewardPlaced = true
    }

    /// That panel takes the page, the conversation put away.
    package var stewardPanelFull = false
    package var employeeStats: JSON = .null
    package var runtimes: JSON = .null
    /// The page the window shows.
    package var screen: Screen?
    /// The run the window shows, if it shows one.
    package var shownRun: String? { screen?.record?.id }
    package var toast: String?
    /// What 「撤销」 of that notice does, where what it says was done can be taken back.
    package private(set) var toastUndo: (@MainActor () async -> Void)?
    /// Why the server is not on its configured address (a taken port), if it is not.
    package var serverNotice: String?
    /// The goal run or chat whose title is edited in place in a list (right click › 重命名), by id.
    package var renaming: Renaming?
    /// Starts work for the pages that are not the start page (`StartsWork`), plugged in by the
    /// composition root.
    @ObservationIgnored package weak var startsWork: (any StartsWork)?
    /// The form sheet over the window, if any (`Sheets.swift`).
    package var sheet: AppSheet? {
        didSet { if let left = oldValue?.id, left != sheet?.id { sheetLeft(left) } }
    }
    /// Sheets asked for while the macOS permissions review showed, shown in order once it closes.
    @ObservationIgnored var sheetsWaiting: [AppSheet] = []
    /// The guide for setting Janus up and using it.
    package let guide = Guide()
    /// Set on the demonstration's own store only: what its steps point at (`Tour`).
    package var tourStage: TourStage?
    /// This is the demonstration's store, reading the recording: nothing reaches the system.
    var touring: Bool { api.replay != nil }
    /// What the person is writing in Settings › 关于 › 反馈, kept while they look at other panes.
    package var feedbackText = ""
    /// The box to write it in is unfolded in 关于, and the caret goes into it as it shows.
    package var feedbackOpen = false
    package var feedbackTyping = false
    /// Since when the global stream has been down, until it is open again: a moment of it is a
    /// restart, a while of it is said (`ServiceLost`).
    package var serviceLostAt: Date? {
        didSet { if serviceLostAt == nil { serviceLostClosed = false } }
    }
    /// The person closed what says so; it stays away until the service has been back.
    var serviceLostClosed = false
    /// What went wrong, newest last, each shown until it is closed (`fail`).
    package var problems: [Problem] = []
    /// Where each problem shown came from (`Raised`).
    var raised: [UUID: Raised] = [:]
    /// The reads whose failure the person closed, with what it said: the same failure stays away
    /// until that read works.
    @ObservationIgnored var closedReads: [AnyHashable: Problem] = [:]
    /// The GitHub new-issue page the last feedback or reported problem opened.
    package var feedbackLink: URL?
    /// Each chat's sheet as the person left it without creating (`closeSheet`).
    @ObservationIgnored var proposalDrafts: [String: ProposalSheet] = [:]
    /// Counts the clicks that open a proposal's sheet: only the latest one opens it.
    @ObservationIgnored var proposalAsks = 0
    package private(set) var run: RecordModel?
    /// What every run is waiting on the person for, across projects.
    package let inbox = InboxModel()

    /// The background tasks in flight, by name, so a second start replaces the first: the global
    /// stream and the runtimes' one wake (`wake`).
    @ObservationIgnored var polls: [String: Task<Void, Never>] = [:]
    /// The order of each thing's reads: an answer older than one already in is dropped (`ReadOrder`).
    @ObservationIgnored var readOrder = ReadOrder()
    /// What the global stream said changed since the last read of it, and the task reading it
    /// again a moment later (`note`).
    @ObservationIgnored var news = News()
    @ObservationIgnored var batch: Task<Void, Never>?
    /// The stores that follow the global stream along with the root, registered once by the
    /// composition root (`listen`).
    @ObservationIgnored private var listeners: [Listening] = []

    /// Register the stores that follow the global stream along with the root: the composition
    /// root does it once, with every feature's store.
    package func listen(_ stores: [any StreamListener]) {
        listeners += stores.map(Listening.init)
    }

    /// Hand notice `notice` to every store registered.
    func tell(_ notice: StreamNotice) {
        for listener in listeners { listener.take(notice) }
    }

    /// Have every store registered read again all it keeps up to date.
    func tellReadAll() async {
        for listener in listeners { await listener.store.readAll() }
    }

    /// Do `work` once at `ms` (epoch milliseconds), replacing what was set for `key`; nil sets nothing.
    /// For what the server words until a moment passes, so one wake serves every row.
    func wake(_ key: String, at ms: Double?, _ work: @escaping @MainActor () async -> Void) {
        polls[key]?.cancel()
        guard let ms else { return }
        polls[key] = Task {
            try? await Task.sleep(nanoseconds: UInt64(max(0, ms - L.nowMs()) * 1_000_000))
            if !Task.isCancelled { await work() }
        }
    }
    @ObservationIgnored private var toastTask: Task<Void, Never>?

    /// Stop what the store does on its own (the global stream, the wakes, the open run's stream):
    /// its server stopped serving, and the app lets the stores go (`AppModel.kept`).
    package func close() {
        for task in polls.values { task.cancel() }
        polls = [:]
        batch?.cancel()
        batch = nil
        run?.close()
        // The stores registered keep the root; they go with it.
        listeners.forEach { $0.close() }
        listeners = []
    }

    package init(api: API, services: AppServices, permissions: MacPermissions? = nil) {
        self.api = api
        self.services = services
        self.permissions = permissions ?? .unavailable()
    }

    // MARK: Loading

    /// The first page once started, when none is open yet: what needs the person, not a run at
    /// work. It goes behind Settings if the person opened them meanwhile, leaving them open.
    package func land() {
        guard screen == nil else { return }
        present(inbox.pending.isEmpty ? .start(.anywhere) : .inbox)
    }

    package func loadMeta() async {
        do {
            meta = try await api.get("/api/meta")
            readWorked("meta")
        } catch { fail(error, reading: "meta") }
    }

    /// How many times the lists were read: a page that lists records of its own reads them again with these.
    package private(set) var listsReads = 0

    package func loadRuns() async { await loadSidebar(told: true) }

    /// Read the sidebar again: who waits and who is at work in it follow from what happens in a
    /// record, with no `run` notice of its own. An unchanged one leaves the sidebar alone, and
    /// the pages that list records of their own unless the server told of a change (`told`).
    func loadSidebar(told: Bool) async {
        let before = sidebar
        await refresh(self, \.sidebar, "/api/sidebar", context: L.text("读取侧栏失败"), retry: { [weak self] in await self?.loadRuns() }) { [weak self] in self?.projectMoves.on(SidebarView($0)) ?? SidebarView($0) }
        guard told || sidebar != before else { return }
        // An open run waiting in the queue moves up when a run ahead of it starts or goes, which
        // writes nothing to its own log: read its place again.
        for r in [run, run?.work].compactMap({ $0 }) where r.state.run.status == .queued { await r.read() }
        listsReads += 1
        for listener in listeners { await listener.store.listsRead() }
    }

    /// Whether an app update has to wait: a run is at work, or the steward is (`stewardAtWork`).
    package func busyForUpdate() async -> Bool {
        guard let m = try? await api.get("/api/meta") else { return true }
        return !m["atWork"].array.isEmpty || m["stewardAtWork"].truthy
    }

    /// Whether quitting the server Janus started may go ahead: it cuts off nothing to ask about, as
    /// the server says now (`quitCutsOff` of `GET /api/meta`), or the person agrees to it, asked with
    /// the words `confirm` is given. The lists are not asked: they may lag behind a turn that just
    /// started. No answer counts as work.
    package func mayQuit(confirm: (String) -> Bool) async -> Bool {
        let meta = try? await api.get("/api/meta", timeout: 3)
        switch meta.map({ $0["quitCutsOff"].string }) ?? "work" {
        case nil: return true
        case "consolidation": return confirm(L.text("你开始的项目记忆整理还没完成。退出会中断它，没整理的留给下一次。"))
        default: return confirm(L.text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。"))
        }
    }
    /// What is at work or in the queue, in every project: the inbox and the menu bar list them.
    package var working: [RecordRow] { sidebar.byState.first { $0.id == "working" }?.records ?? [] }

    /// How often Help was asked for the steps of 「开始使用 Janus」: each time the sidebar opens on them.
    package var getStartedAsked = 0
    /// The digital employees by group (`employeeGroups`), as `GET /api/setup` says.
    package var servedEmployeeGroups: [JSON] = []
    /// 项目主控, for the ways straight into a chat with it (`projectHub`); nil once it is archived or gone.
    package var projectHub: ProjectHub?
    /// Who can lead a team (`leads`), in the order they take over one that has no lead.
    package var leads: [One] = []
    /// The Agent work goes to where nothing says otherwise (`defaultWho`): a temporary chat's, and
    /// what a new project starts with. Nil while no Agent can work.
    package var defaultAgent: String?
    /// The project work starts in until the person picks one (`defaultProject`): not the first of their list,
    /// which moving one would change. Nil without any.
    package var defaultProject: String?
    /// The server's limits on a team (`GET /api/setup` `limits`): how many of one digital
    /// employee work at once, and how long a project's shared context may be.
    var setupLimits: JSON = .null
    /// Setting Janus up from the person's own agent (`byAgent` of `GET /api/setup`): the line to
    /// paste into it, which names the server's own `janus` command.
    package var byAgent: JSON = .null
    /// The thumbnail whose picture shows large in a popover, if any: one at a time, and only while
    /// that thumbnail is on screen (it clears this as it goes, with the page it was on).
    package var largeImage: LargeImageKey?
    package var maxClones: Int { setupLimits["clones"].int ?? 1 }
    package var sharedContextLimit: Int { setupLimits["sharedContext"].int ?? .max }

    package func loadSetup() async {
        let n = readOrder.begin("setup")
        do {
            let s = try await api.get("/api/setup")
            // Not over a newer read's answer (`ReadOrder`).
            guard readOrder.land("setup", n) else { return }
            readWorked("setup")
            agents = s["agents"].array
            employees = s["employees"].array.map(Employee.init)
            projects = s["projects"].array.map(Project.init)
            presets = s["presets"].array.map(Preset.init)
            servedEmployeeGroups = s["employeeGroups"].array
            projectHub = ProjectHub(s["projectHub"])
            leads = s["leads"].array.compactMap { One($0) }
            defaultAgent = s["defaultWho"]["agent"].string
            defaultProject = s["defaultProject"].string
            setupLimits = s["limits"]
            byAgent = s["byAgent"]
        } catch { if !readOrder.superseded("setup", n) { fail(error, context: L.text("读取设置失败"), reading: "setup") } }
        // The pictures are shared by every store: the demonstration's would take the person's away.
        if !touring {
            services.diagrams.reads { [api] in try? await api.text("/api/diagram-page") }
            await services.avatars.sync(employees, api: api)
        }
        // How each employee's subtasks went in recent runs; the list works without it.
        employeeStats = (try? await api.get("/api/employees/stats")) ?? .null
    }

    // MARK: Navigation state

    /// Where the person came from and went back from, for 返回 and 前进 (⌘[ and ⌘], and the arrows in
    /// the toolbar): every way of going to a page (the sidebar, a row, the inbox, a notification)
    /// is one step, the same way back.
    package var backStack: [Screen] = []
    package var forwardStack: [Screen] = []

    /// The settings' panes, in their sidebar's order: the app's, who does the work (the Agents, the
    /// digital employees and the presets), what they share, the steward, and 关于.
    package enum SettingsTab: String, CaseIterable {
        case general, permissions, about, agents, employees, steward, library, usage
    }

    /// The settings page's pane. The last one opened comes back.
    package var settingsTab: SettingsTab = SettingsTab(rawValue: UserDefaults.janus.string(forKey: "janus.settingsTab") ?? "") ?? .general {
        didSet { UserDefaults.janus.set(settingsTab.rawValue, forKey: "janus.settingsTab") }
    }
    /// The resource library's tabs: skills and MCP servers, each with its own router.
    package enum LibraryKind: String, CaseIterable {
        case skill, mcp

        /// Library item `i`'s kind; nil for one this app does not know.
        package static func of(_ i: JSON) -> LibraryKind? { LibraryKind(rawValue: i["kind"].str) }
    }

    /// What Settings › 团队 shows: the digital employees, or the team presets.
    package enum PeoplePane: String, CaseIterable { case employees, presets }
    package var settingsPeople = PeoplePane.employees
    /// The digital employee that page shows; nil for the first in the list.
    package var settingsEmployee: String?

    /// How many times the library changed since launch (the global stream's `library`): what a
    /// view of it that is not the library page reads again on.
    package var libraryChanges = 0

    /// The library tab shown. The last one opened comes back.
    package var libraryKind: LibraryKind = LibraryKind(rawValue: UserDefaults.janus.string(forKey: "janus.libraryKind") ?? "") ?? .skill {
        didSet { UserDefaults.janus.set(libraryKind.rawValue, forKey: "janus.libraryKind") }
    }

    package enum AgentEditorRequest: Equatable {
        /// A new agent of `kind` on `auth`; `template` brings that auth's environment template in.
        case new(kind: String, auth: String? = nil, template: Bool = false)
        case existing(String)
    }

    /// The settings fill the main window; 返回 shows the page they were opened from again.
    package var showingSettings = false
    /// A section of a pane to scroll to once it shows; the pane clears it after scrolling.
    package var settingsSection: SettingsSection?

    /// Shows a page without touching the history.
    package func present(_ s: Screen) {
        if let (id, owner) = s.record {
            services.notifier.withdraw(run: id)
            // A chat that became a task keeps its id: it is another record, read elsewhere.
            if run?.id != id || run?.owner != owner {
                run?.close()
                let m = RecordModel(id: id, owner: owner, store: self)
                run = m
                Task { await m.read() }
            } else if screen != s, let m = run {
                // Coming back to the open run: read it again rather than trust a stream that may have stopped.
                Task { await m.read() }
            }
        }
        screen = s
    }

    // MARK: Lookups

    package func kind(_ id: String) -> JSON? { meta["kinds"].array.first { $0["id"].str == id } }
    /// One way to sign in of an agent kind, as the catalog describes it.
    func auth(_ kind: String, _ id: String) -> JSON? { self.kind(kind)?["auths"].array.first { $0["id"].str == id } }
    /// Whether the agent is set up by its environment lines (Claude's custom API).
    package func envAuth(_ kind: String, _ auth: String) -> Bool { self.auth(kind, auth)?["env"].truthy == true }
    package func agent(_ id: String) -> JSON? { agents.first { $0["id"].str == id } }
    package func employee(_ id: String) -> Employee? { employees.first { $0.id == id } }
    package func project(_ id: String) -> Project? { projects.first { $0.id == id } }
    /// What a folder is to a project: whether it is there, a Git repository, on which branch
    /// (`GET /api/projects/inspect`); nil when the server did not say.
    package func inspect(folder path: String) async -> JSON? { try? await api.get("/api/projects/inspect?path=\(API.q(path))") }
    package func preset(_ id: String) -> Preset? { presets.first { $0.id == id } }
    package var okAgents: [JSON] { agents.filter { AgentPhase.of($0) == .ok } }

    // MARK: Setup objects

    package func newEmployee(agent: String = "") {
        editEmployee(["id": "", "name": JSON(L.text("新数字员工")), "duty": "", "group": "", "agent": JSON(agent.isEmpty ? okAgents.first?["id"].str ?? "" : agent), "model": "", "effort": "", "session": [:], "lead": false, "prompt": "", "resources": []])
    }

    /// Shows an employee where it is edited: one that exists on its own page in the settings, a new
    /// one (its id empty) in a sheet over them.
    package func editEmployee(_ employee: JSON) {
        settingsPeople = .employees
        openSettings(.employees)
        if employee["id"].truthy { settingsEmployee = employee["id"].str } else { show(.employee(employee)) }
    }

    /// The kinds of setup object `/api/setup/{kind}` saves and deletes.
    package enum SetupKind: String { case agents, employees, projects, presets }

    @discardableResult
    package func save(_ kind: SetupKind, _ body: JSON) async throws -> JSON {
        let saved = try await api.post("/api/setup/\(kind.rawValue)", body)
        await loadSetup()
        return saved
    }

    /// Save project `id` as it is, with `change` made: one of its own switches, who its work goes
    /// to. Whether the server took it.
    @discardableResult
    package func change(project id: String, _ change: (inout JSON) -> Void) async -> Bool {
        guard let project = project(id) else {
            fail(Problem(title: L.text("这个项目已经不在了")))
            return false
        }
        do {
            try await save(.projects, project.body(change))
            return true
        } catch {
            fail(error)
            return false
        }
    }

    package func delete(_ kind: SetupKind, _ id: String) async throws {
        try await api.delete("/api/setup/\(kind.rawValue)/\(API.q(id))")
        await loadSetup()
    }

    /// Delete preset `id`, once the person agrees to what becomes of what goes to it, as the server says
    /// (`deleteNote`). Whether it went.
    package func remove(preset id: String) async -> Bool {
        guard let preset = preset(id) else { return false }
        guard services.effects.ask(question(L.text("删除「\(preset.name)」？"), preset.deleteNote, ok: L.text("删除"))) else { return false }
        do {
            try await delete(.presets, id)
            show(L.text("已删除 \(preset.name)"))
            return true
        } catch {
            fail(error)
            return false
        }
    }

    /// Delete a task or a chat with everything Janus kept for it. One still working is refused by the
    /// server as well: stop it first. Asks before deleting unless the person chose not to be asked
    /// again; the project's own files stay either way.
    package func deleteRecord(_ id: String, owner: Owner, title: String, project: String?, allowed: JSON) async {
        if allowed["ok"].bool == false {
            show(allowed["why"].str)
            return
        }
        guard owner == .solo ? confirmDeleteChat(title, project: project) : confirmDeleteRun(title) else { return }
        await removeRecord(id, owner, done: owner == .solo ? L.text("已删除对话") : L.text("已删除任务"))
    }

    /// Delete run or Solo `id` on the server, then let it go everywhere: the open page closes, the
    /// lists and the inbox are read again and the history forgets it. `done` says so, or the
    /// server's `note` (where the run's uncommitted changes were kept).
    private func removeRecord(_ id: String, _ owner: Owner, done: String) async {
        let reply: JSON
        do {
            reply = try await api.send(.delete, owner.path(id))
        } catch {
            fail(error, context: L.text("删除失败"))
            return
        }
        await loadRuns()
        await inbox.refresh(self)
        forget(id, owner)
        show(reply["note"].string ?? done)
    }

    /// Record `id` is deleted: its open page closes and the history forgets it.
    package func forget(_ id: String, _ owner: Owner) {
        if run?.id == id {
            run?.close()
            run = nil
        }
        leave(.record(id, owner))
    }

    // MARK: Toast

    /// Tells what was done for a moment. `undo` takes it back: the notice then has 「撤销」.
    package func show(_ msg: String, undo: (@MainActor () async -> Void)? = nil) {
        toast = msg
        toastUndo = undo
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 3_400_000_000)
            if !Task.isCancelled { self?.hideToast() }
        }
    }

    package func hideToast() {
        toast = nil
        toastUndo = nil
    }

    /// 「撤销」 on the notice, which goes at once: a second click finds nothing to take back.
    package func undoToast() async {
        guard let undo = toastUndo else { return }
        hideToast()
        await undo()
    }
}

/// The time zone panel's own state, kept by the store so a test can open it with a search typed.
package struct TimeZonePick: Equatable {
    package var open = false
    package var query = ""
}

/// Where 「让 Agent 来配置」 sits: the start page, or Settings › Agent.
package enum AgentSetupPlace: String {
    case home, settings
}
