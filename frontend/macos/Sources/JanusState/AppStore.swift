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
    case inbox                 // what every run waits on the person for
    case newChat               // start a chat with an Agent or a digital employee
    case steward             // the steward, apart from teams and chats
    case home(String)          // team id
    case run(String)           // goal run id
    case solo(String)          // Solo id: a chat, a Loop's session, a consolidation
    case newTeam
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
    /// 关于 › 反馈.
    case feedback
    /// 权限 › 本机环境: what of the home folder agents may use.
    case hostEnv
    /// 管家 › 微信.
    case wechat
    /// 管家 › 隐私: who the person is and what is never read.
    case privacy
    /// 管家 › 资源库: whether the steward may use the library.
    case stewardLibrary = "steward-library"
    /// 管家 › Shell: whether the steward may run commands.
    case stewardShell = "steward-shell"

    var tab: AppStore.SettingsTab {
        switch self {
        case .updates, .feedback: .about
        case .hostEnv: .permissions
        case .wechat, .privacy, .stewardLibrary, .stewardShell: .steward
        }
    }
}

/// Global state: setup objects (Agents, employees, teams), runs, runtimes and the resource library.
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
    package var teams: [Team] = []
    package var runs: [JSON] = []
    /// Chats with one digital employee, newest first, read a page at a time (`GET /api/solos?kind=chat`);
    /// not part of any team.
    package let chatList: RecordPager
    package var chats: [JSON] { chatList.runs }
    /// Every run and chat that may need the person (working, delivered, stopped part-way), however
    /// many newer ones there are: what the inbox and the quit check read (`GET /api/runs?attention=1`).
    package var attention: [JSON] = []
    var chatAttention: [JSON] = []
    /// Loop sessions that may ask the person something (`GET /api/solos?kind=loop&attention=1`).
    var loopAttention: [JSON] = []
    /// The time zone Janus keeps time in, with the zones to choose from (`GET /api/time-zone`).
    package var timeZone: JSON?
    /// The time zone panel of Settings › 通用: open or not, and what is typed in its search.
    package var timeZonePick = TimeZonePick()
    /// The part of the steward's page shown, and of its context page: where other pages and the
    /// demonstration take the person (`showStewardBackstage`).
    package var stewardPage: StewardPage = .conversation
    /// The part of the context page shown.
    package var stewardBackstage: StewardBackstage = .wiki
    package var employeeStats: JSON = .null
    package var runtimes: JSON = .null
    /// The page the window shows.
    package var screen: Screen?
    /// The run the window shows, if it shows one.
    package var shownRun: String? { screen?.record?.id }
    package var toast: String?
    /// Why the server is not on its configured address (a taken port), if it is not.
    package var serverNotice: String?
    /// The goal run or chat whose title is edited in place in a list (right click › 重命名), by id.
    package var renaming: String?
    /// Starts chats for the pages that are not the chats' own (`StartsChats`), plugged in by the
    /// composition root.
    @ObservationIgnored package weak var startsChats: (any StartsChats)?
    /// The form sheet over the window, if any (`Sheets.swift`).
    package var sheet: AppSheet?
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
    /// Since when the global stream has been down, until it is open again: a moment of it is a
    /// restart, a while of it is said (`ServiceLost`).
    package var serviceLostAt: Date?
    /// What went wrong, newest last, each shown until it is closed (`fail`).
    package var problems: [Problem] = []
    /// What each problem's 「重试」 does, for the ones shown with one.
    @ObservationIgnored var problemRetries: [UUID: @MainActor () async -> Void] = [:]
    /// The GitHub new-issue page the last feedback or reported problem opened.
    package var feedbackLink: URL?
    /// Each chat's sheet as the person left it without creating (`closeSheet`).
    @ObservationIgnored var proposalDrafts: [String: ProposalSheet] = [:]
    /// Counts the clicks that open a proposal's sheet: only the latest one opens it.
    @ObservationIgnored var proposalAsks = 0
    package private(set) var run: RecordModel?
    /// What every run is waiting on the person for, across teams.
    package let inbox = InboxModel()

    /// The background tasks in flight, by name, so a second start replaces the first: the global
    /// stream and the runtimes' one wake (`wake`).
    @ObservationIgnored var polls: [String: Task<Void, Never>] = [:]
    /// The order of each thing's reads: an answer older than one already in is dropped (`ReadOrder`).
    @ObservationIgnored var readOrder = ReadOrder()
    /// Whether the lists changed since the last batch of news from the global stream, gathered
    /// for one read a moment later.
    @ObservationIgnored var listsChanged = false
    @ObservationIgnored var batch: Task<Void, Never>?
    /// The stores that follow the global stream along with the root, registered once by the
    /// composition root (`listen`).
    @ObservationIgnored private var listeners: [any StreamListener] = []

    /// Register the stores that follow the global stream along with the root: the composition
    /// root does it once, with every feature's store.
    package func listen(_ stores: [any StreamListener]) {
        listeners += stores
    }

    /// Hand notice `notice` to every store registered.
    func tell(_ notice: StreamNotice) async {
        for listener in listeners { await listener.heard(notice) }
    }

    /// Have every store registered read again all it keeps up to date.
    func tellReadAll() async {
        for listener in listeners { await listener.readAll() }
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
        listeners = []
    }

    package init(api: API, services: AppServices, permissions: MacPermissions? = nil) {
        self.api = api
        self.services = services
        self.permissions = permissions ?? .unavailable()
        self.chatList = RecordPager(list: "/api/solos?kind=\(RecordKind.chat.rawValue)", api: api)
    }

    // MARK: Loading

    /// The first page once started, when none is open yet: what needs the person, not a run at
    /// work. It goes behind Settings if the person opened them meanwhile, leaving them open.
    package func land() {
        guard screen == nil else { return }
        if !inbox.pending.isEmpty || attention.contains(where: { $0["atWork"].truthy }) { present(.inbox) }
        else if let team = currentTeam { present(.home(team.id)) }
        else { present(.newTeam) }
    }

    package func loadMeta() async {
        do { meta = try await api.get("/api/meta") } catch { fail(error) }
    }

    package func loadRuns() async {
        // Read again when the global stream says a run changed: an unchanged list leaves the sidebar
        // alone. Each read that fails says so under one context, so they show as one card.
        let context = L.text("读取任务列表失败")
        let again: @MainActor () async -> Void = { [weak self] in await self?.loadRuns() }
        let runs: (JSON) -> [JSON] = { $0["runs"].array }
        await refresh(self, \.runs, "/api/runs", context: context, retry: again, runs)
        await chatList.refresh()
        await refresh(self, \.attention, "/api/runs?attention=1&limit=500", context: context, retry: again, runs)
        await refresh(self, \.chatAttention, "/api/solos?kind=\(RecordKind.chat.rawValue)&attention=1&limit=500", context: context, retry: again, runs)
        await refresh(self, \.loopAttention, "/api/solos?kind=\(RecordKind.loop.rawValue)&attention=1&limit=500", context: context, retry: again, runs)
        // An open run waiting in the queue moves up when a run ahead of it starts or goes, which
        // writes nothing to its own log: read its place again.
        if let r = run, r.state.run.status == .queued { await r.read() }
        for listener in listeners { await listener.listsRead() }
    }

    /// Whether the server has a run at work now (`atWork` of `GET /api/meta`), asked afresh rather
    /// than read from the lists, which may lag; no answer counts as at work.
    // @project-doc docs/architecture/20261031-frontend.md#auto_update
    package func runsAtWork(timeout: TimeInterval? = nil) async -> Bool {
        guard let m = try? await api.get("/api/meta", timeout: timeout) else { return true }
        return !m["atWork"].array.isEmpty
    }

    /// Whether quitting the server Janus started may go ahead: nothing is at work as the server says
    /// now (a goal, a chat answering or waiting on an approval, a Loop), or the person agrees to
    /// interrupt it. The lists are not asked: they may lag behind a turn that just started.
    package func mayQuit(confirm: () -> Bool) async -> Bool {
        await !runsAtWork(timeout: 3) || confirm()
    }
    /// The goals at work (the server's `atWork`), which the inbox and the menu bar count as
    /// "N 个任务在干活"; chats and Loops are not counted there.
    package var goalsAtWork: [JSON] { attention.filter { $0["atWork"].truthy } }

    /// The lead and members a new team starts with, and each group's (`newTeam` of `GET /api/setup`).
    package var newTeam: JSON = .null
    /// The steps of Get Started (`getStarted`) and the digital employees by group
    /// (`employeeGroups`), as `GET /api/setup` says.
    var servedGetStarted: [JSON] = []
    package var servedEmployeeGroups: [JSON] = []
    /// The server's limits on a team (`GET /api/setup` `limits`): how many of one digital
    /// employee its team runs at once, and how long its shared context may be.
    var setupLimits: JSON = .null
    /// Setting Janus up from the person's own agent (`byAgent` of `GET /api/setup`): the line to
    /// paste into it, which names the server's own `janus` command.
    package var byAgent: JSON = .null
    /// The thumbnail whose picture shows large in a popover, if any: one at a time, and only while
    /// that thumbnail is on screen (it clears this as it goes, with the page it was on).
    package var largeImage: LargeImageKey?
    package var maxClones: Int { setupLimits["clones"].int ?? 1 }
    /// The most clones a team member may have: the lead's own limit for the lead (`leadClones`).
    package func cloneLimit(lead: Bool) -> Int { lead ? setupLimits["leadClones"].int ?? 1 : maxClones }
    package var sharedContextLimit: Int { setupLimits["sharedContext"].int ?? .max }

    package func loadSetup() async {
        let n = readOrder.begin("setup")
        do {
            let s = try await api.get("/api/setup")
            // Not over a newer read's answer (`ReadOrder`).
            guard readOrder.land("setup", n) else { return }
            agents = s["agents"].array
            employees = s["employees"].array.map(Employee.init)
            teams = s["teams"].array.map(Team.init)
            newTeam = s["newTeam"]
            servedGetStarted = s["getStarted"].array
            servedEmployeeGroups = s["employeeGroups"].array
            setupLimits = s["limits"]
            byAgent = s["byAgent"]
        } catch { if !readOrder.superseded("setup", n) { fail(error, context: L.text("读取设置失败")) } }
        // The pictures are shared by every store: the demonstration's would take the person's away.
        if !touring { await services.avatars.sync(employees, api: api) }
        // How each employee's subtasks went in recent runs; the list works without it.
        employeeStats = (try? await api.get("/api/employees/stats")) ?? .null
    }

    // MARK: Navigation state

    /// Where the person came from and went back from, for 返回 and 前进 (⌘[ and ⌘], and the arrows in
    /// the toolbar): every way of going to a page (the sidebar, a row, the inbox, a notification)
    /// is one step, the same way back.
    // @project-doc docs/architecture/20261206-macos_ui_conventions.md#navigation
    package var backStack: [Screen] = []
    package var forwardStack: [Screen] = []

    /// The settings panel's panes, in the sidebar's order: the app's (general, permissions,
    /// phone access), what chats and teams run on (the Agents, the digital employees, the resource
    /// library, usage), the steward, and 关于 at the foot.
    package enum SettingsTab: String, CaseIterable {
        case general, permissions, phoneAccess, agents, employees, library, usage, steward, about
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

    /// The settings page covers the main window; closing it shows the screen underneath again.
    package var showingSettings = false
    /// A section of a pane to scroll to once it shows; the pane clears it after scrolling.
    package var settingsSection: SettingsSection?

    /// Shows a page without touching the history.
    package func present(_ s: Screen) {
        if let (id, owner) = s.record {
            services.notifier.withdraw(run: id)
            // The sidebar follows: a run opened from the inbox, a notification or another
            // team's page shows its own team's runs around it.
            if let teamId = runs.first(where: { $0["id"].str == id })?["snapshot"]["team"]["id"].string, !teamId.isEmpty, teamId != currentTeamId {
                rememberTeam(teamId)
            }
            if run?.id != id {
                run?.close()
                let m = RecordModel(id: id, owner: owner, store: self)
                run = m
                Task { await m.read() }
            } else if screen != s, let m = run {
                // Coming back to the open run: read it again rather than trust a stream that may have stopped.
                Task { await m.read() }
            }
        } else if case .home(let id) = s {
            rememberTeam(id)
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
    package func team(_ id: String) -> Team? { teams.first { $0.id == id } }
    package var okAgents: [JSON] { agents.filter { AgentPhase.of($0) == .ok } }
    /// The newest goals of team `team`, by the team the server says each is one of.
    package func runs(of team: Team) -> [JSON] { runs.filter { $0["team"].str == team.id } }

    /// Get Started: what a first run needs, in order, and what of it is done (`take` goes where
    /// each is done).
    package var getStarted: [GetStartedProgress] { servedGetStarted.compactMap(GetStartedProgress.init) }

    // MARK: Setup objects

    package static let employeeColors = ["#c96442", "#7b6cc2", "#3f7d5b", "#b5852b", "#2f7f8c", "#b04d6d", "#5f6b7a", "#8a6a4f"]

    package func newEmployee(agent: String = "") {
        editEmployee(["id": "", "name": JSON(L.text("新数字员工")), "duty": "", "group": "", "agent": JSON(agent.isEmpty ? okAgents.first?["id"].str ?? "" : agent), "model": "", "effort": "", "session": [:], "lead": false, "color": JSON(Self.employeeColors[employees.count % Self.employeeColors.count]), "initials": "", "prompt": "", "resources": []])
    }

    /// Opens an employee in the editor, over the settings pane it belongs to.
    package func editEmployee(_ employee: JSON) {
        openSettings(.employees)
        show(.employee(employee))
    }

    package func closeEmployeeEditor() {
        if editingEmployee != nil { sheet = nil }
    }

    /// The kinds of setup object `/api/setup/{kind}` saves and deletes.
    package enum SetupKind: String { case agents, employees, teams }

    @discardableResult
    package func save(_ kind: SetupKind, _ body: JSON) async throws -> JSON {
        let saved = try await api.post("/api/setup/\(kind.rawValue)", body)
        await loadSetup()
        return saved
    }

    /// Turn team `id`'s own switch `key` (`aboutYou`, `readCommits`) on or off: the team is saved as
    /// it is, with that switch changed.
    package func setTeamSwitch(_ id: String, _ key: String, _ on: Bool) async {
        guard let team = team(id) else { return }
        var body = Team.body(team.json, sharedContext: team.sharedContext)
        body[key] = JSON(on)
        do { _ = try await save(.teams, body) } catch { fail(error) }
    }

    package func delete(_ kind: SetupKind, _ id: String) async throws {
        try await api.delete("/api/setup/\(kind.rawValue)/\(API.q(id))")
        await loadSetup()
    }

    /// Delete a run with everything Janus kept for it. A run that is still working is refused by
    /// the server as well: stop it first. Asks before deleting unless the person chose not to be
    /// asked again; the team's own files stay either way.
    package func deleteRun(_ id: String) async {
        if let chat = chats.first(where: { $0["id"].str == id }) ?? (run?.id == id && run?.isChat == true ? run?.runJSON : nil) {
            await deleteChat(chat)
            return
        }
        let row = runs.first { $0["id"].str == id }
        // Whether the server lets it go: the open run's view is fresher than the listed row.
        let delete = run?.id == id && run?.loaded == true ? run?.state.allowed.answers["delete"] : row?["delete"]
        if let delete, delete["ok"].bool == false {
            show(delete["why"].str)
            return
        }
        let title = row?["title"].string ?? (run?.id == id ? run?.state.title ?? "" : "")
        guard confirmDeleteRun(title) else { return }
        // A run's page or a consolidation's: deleted where it lives; from a list, a goal.
        await removeRun(id, run?.id == id ? run?.owner ?? .run : .run, done: L.text("已删除任务"))
    }

    /// A chat goes with its directory; one still talking is stopped, there is nothing to stop first.
    private func deleteChat(_ row: JSON) async {
        let id = row["id"].str
        guard confirmDeleteChat(row["title"].str, employee: row["snapshot"]["members"][0]["name"].str, project: row["project"].string) else { return }
        await removeRun(id, .solo, done: L.text("已删除对话"))
    }

    /// Delete run or Solo `id` on the server, then let it go everywhere: the open page closes, the
    /// lists and the inbox are read again and the history forgets it; `done` says so.
    /// Delete a run or a chat. The server's `note` (where the run's uncommitted changes were kept)
    /// takes the place of `done`.
    private func removeRun(_ id: String, _ owner: Owner, done: String) async {
        let reply: JSON
        do {
            reply = try await api.send(.delete, owner.path(id))
        } catch {
            fail(error, context: L.text("删除失败"))
            return
        }
        if run?.id == id {
            run?.close()
            run = nil
        }
        await loadRuns()
        await inbox.refresh(self)
        leave(.record(id, owner))
        show(reply["note"].string ?? done)
    }

    // MARK: Toast

    /// The draft a new-team sheet starts from.
    package static let blankTeam: JSON = ["id": "", "name": "", "path": "", "lead": "", "members": [], "sharedContext": ""]

    package func show(_ msg: String) {
        toast = msg
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 3_400_000_000)
            if !Task.isCancelled { self?.toast = nil }
        }
    }
}

/// The time zone panel's own state, kept by the store so a test can open it with a search typed.
package struct TimeZonePick: Equatable {
    package var open = false
    package var query = ""
}

/// Where 「让 Agent 来配置」 sits: the Get Started bar, or Settings › Agent.
package enum AgentSetupPlace: String {
    case home, settings
}

extension Team {
    /// What keeps it from running, one per cause, as the server says, with the settings pane that fixes it.
    package var problems: [(text: String, action: String, tab: AppStore.SettingsTab)] {
        json["problems"].array.map { ($0["text"].str, $0["action"].str, AppStore.SettingsTab(rawValue: $0["tab"].str) ?? .agents) }
    }
}
