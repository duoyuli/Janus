import AppKit
import Foundation
import Observation
import SwiftUI

/// Where the main window is.
enum Screen: Hashable {
    case inbox                 // what every run waits on the person for
    case chats                 // talk with one digital employee: start a chat, the recent ones
    case steward             // the steward, apart from teams and chats
    case home(String)          // workspace id
    case run(String)           // run id
    case newWorkspace
}

/// The sections of settings panes that other places link to directly, each in its pane.
enum SettingsSection: String, Hashable {
    /// 关于 › 更新.
    case updates
    /// 关于 › 反馈.
    case feedback
    /// 权限 › 本机环境: what of the home folder agents may use.
    case hostEnv
    /// 管家 › 微信.
    case weixin
    /// 管家 › 隐私: who the person is and what is never read.
    case privacy

    var tab: AppStore.SettingsTab {
        switch self {
        case .updates, .feedback: .about
        case .hostEnv: .permissions
        case .weixin, .privacy: .steward
        }
    }
}

/// Global state: setup objects (Agents, roles, workspaces), runs, adapters and the resource library.
/// Everything is read from the orchestrator; nothing here is the source of truth.
@Observable @MainActor
final class AppStore {
    let api: API
    let permissions: MacPermissions
    var meta: JSON = .null
    var connections: [JSON] = []
    var roles: [Role] = []
    var workspaces: [Workspace] = []
    var runs: [JSON] = []
    /// Chats with one digital employee, newest first, read a page at a time (`GET /api/runs?kind=chat`);
    /// not part of any workspace.
    let chatList: RunPager
    var chats: [JSON] { chatList.runs }
    /// Each workspace's task records, newest first, read a page at a time once its page has shown
    /// (`loadHistory`); refreshed with the other lists.
    private(set) var histories: [String: RunPager] = [:]
    /// Every run and chat that may need the person (working, delivered, stopped part-way), however
    /// many newer ones there are: what the inbox and the quit check read (`GET /api/runs?attention=1`).
    var attention: [JSON] = []
    var chatAttention: [JSON] = []
    /// Every workspace's Loops with what each is doing now (`GET /api/loops`), read again when the
    /// global stream says one changed.
    var loops: [JSON] = []
    /// Loop sessions that may ask the person something (`GET /api/runs?kind=loop&attention=1`).
    var loopAttention: [JSON] = []
    /// Consolidations of a workspace's team memory that are running or that the person has not
    /// looked at yet (`GET /api/runs?kind=consolidation&attention=1`).
    var consolidationAttention: [JSON] = []
    /// Each workspace's team memory whose page has shown (`loadMemories`): its notes and its
    /// consolidation, read again when the global stream says it changed.
    var memories: [String: JSON] = [:]
    /// What each consolidation whose page has shown changed, note by note (`loadConsolidationChanges`),
    /// read again when the team memory changes.
    var consolidationChanges: [String: JSON] = [:]
    /// The steward's page as the server writes it (`GET /api/steward`), once it has
    /// shown; read again when the global stream says the steward changed.
    var steward: JSON?
    /// The time zone Janus keeps time in, with the zones to choose from (`GET /api/time-zone`).
    var timeZone: JSON?
    /// The time zone panel of Settings › 通用: open or not, and what is typed in its search.
    var timeZonePick = TimeZonePick()
    /// The part of the steward's page shown.
    var stewardPage: StewardPage = .home
    /// The part of the context page shown.
    var stewardContext: StewardContext = .wiki
    /// The wiki page open on the context page (its name), and the page as the server last wrote it
    /// (`GET /api/steward/wiki/page`), read again with the steward's view.
    var stewardWikiName: String?
    var stewardWikiPage: JSON?
    /// A follow-up's goal opened to read and edit before it goes to a team.
    var stewardSend: FollowUpSend?
    /// What the steward's pages have open.
    let stewardPanels = StewardPanels()
    /// An account being connected to the steward, while its sheet shows.
    var stewardConnect: StewardConnect?
    /// The brief the steward's page shows; none for the latest.
    var stewardBrief: String?
    /// The goal the steward drafted for a team, opened to edit before it goes.
    var stewardGoalDraft: String?
    /// The tidying plan open in its sheet.
    var stewardPlan: String?
    /// The wiki's Git repository being connected, while its form shows.
    var stewardWikiRemote: WikiRemoteForm?
    /// What the person is writing to the steward, and the pictures pasted with it, kept while
    /// they look at other pages.
    var stewardDraft = ""
    var stewardImages: [PastedImage] = []
    /// When the try of the steward's model under way started, and how the last one went
    /// (`ok`, `text`), shown beside the button.
    var stewardTesting: Date?
    var stewardTest: JSON?
    /// The apps Notification Center has notifications of, by notifications source, as its card
    /// last read them (`GET /api/steward/sources/{id}/apps`): `apps`, or why they can't be read
    /// (`error`).
    var notificationApps: [String: JSON] = [:]
    /// Every workspace goal runs were made in, as their snapshots name it (`GET /api/runs/workspaces`).
    var runWorkspaces: [JSON] = []
    /// Workspaces deleted since, whose runs stay (`deleted` as the server marks them): listed after
    /// the others, so their runs are found.
    var pastWorkspaces: [JSON] { runWorkspaces.filter { $0["deleted"].bool == true } }
    /// The workspaces with something at work now (`working` of `GET /api/runs/workspaces`).
    var workingWorkspaces: Set<String> = []
    var roleStats: JSON = .null
    var adapters: JSON = .null
    /// The resource library (Settings › 资源库): `items` (skills and MCP servers) and `sources`.
    var library: JSON?
    /// Sources being fetched, so every screen shows the same progress.
    var updatingSources: Set<String> = []
    /// The community's picks on the library's shelves, as the service lists them.
    var picks: JSON = .null
    var screen: Screen?
    /// The run the window shows, if it shows one.
    var shownRun: String? {
        if case .run(let id) = screen { return id }
        return nil
    }
    var toast: String?
    /// Why the server is not on its configured address (a taken port), if it is not.
    var serverNotice: String?
    var goalDraft = ""
    /// Images pasted into the goal, sent with it.
    var goalImages: [PastedImage] = []
    /// Who a new chat is with (`ChatWith`). The last one picked comes back.
    var chatWith = ChatWith(UserDefaults.janus.string(forKey: "janus.chatWith") ?? "") {
        didSet {
            UserDefaults.janus.set(chatWith.stored, forKey: "janus.chatWith")
            if chatWith != oldValue { chatPicks = [:] }
        }
    }
    /// The session controls picked for a new chat, by control id (the model and the effort by
    /// theirs): its session opens with them. Not remembered, and dropped when who changes.
    var chatPicks: [String: String] = [:]
    /// Those controls at the values the chat would start with, as the server labels them
    /// (`POST /api/chats/draft`).
    var chatControls: [Conversation.Control] = []
    /// What the new-chat page has typed so far, and the images pasted with it.
    var chatDraft = ""
    var chatImages: [PastedImage] = []
    /// The project a new chat will work in; empty for a directory of its own. Not remembered: a
    /// new chat has none unless it comes from a workspace or a chat in a project.
    var chatProject = ""
    /// What the server says of `chatProject` (`GET /api/chats/project`), once it has.
    var chatProjectNote: JSON?
    /// The projects the new-chat page offers (`GET /api/chats/projects`).
    var chatProjects: [JSON] = []
    /// Workspace edited in the sheet (nil id for a new one): its folder, name and team.
    var editingWorkspace: JSON?
    /// The guide for setting Janus up and using it.
    let guide = Guide()
    /// Workspace whose shared material is edited in its own sheet; its `brief` is what the sheet
    /// opens with (the saved text, or that with a lead's suggested lines added).
    var editingBrief: JSON?
    /// Loop made or edited in the sheet (empty id for a new one).
    var editingLoop: JSON?
    /// Team memory note read or changed in the sheet.
    var editingMemory: JSON?
    /// What the person is writing in Settings › 关于 › 反馈, kept while they look at other panes.
    var feedbackText = ""
    /// Since when the global stream has been down, until it is open again: a moment of it is a
    /// restart, a while of it is said (`ServiceLost`).
    var serviceLostAt: Date?
    /// What went wrong, newest last, each shown until it is closed (`fail`).
    var problems: [Problem] = []
    /// What each problem's 「重试」 does, for the ones shown with one.
    @ObservationIgnored var problemRetries: [UUID: @MainActor () async -> Void] = [:]
    /// The GitHub new-issue page the last feedback opened.
    var feedbackLink: URL?
    /// The pages an app a test drives would have opened in the browser, oldest first
    /// (`openArtifact`).
    var artifactsOpened: [URL] = []
    /// What of the person's home agents do not see, as the settings page last read it.
    var hostEnv: JSON?
    /// The phone access switch and the paired devices, while the settings page shows them
    /// (`AppStore+Devices.swift`).
    var lanAccess: JSON?
    var devices: [JSON] = []
    /// The last command tried as the person and as an agent (`tryOnHost`).
    var hostTry: JSON?
    /// The sheet that creates the digital employees a chat proposed, while it is open.
    var proposalSheet: ProposalSheet?
    /// Each chat's sheet as the person left it without creating (`closeProposal`).
    @ObservationIgnored var proposalDrafts: [String: ProposalSheet] = [:]
    /// Counts the clicks that open a proposal's sheet: only the latest one opens it.
    @ObservationIgnored var proposalAsks = 0
    /// Automatic updates already shown: leaving the settings page and coming back does not show
    /// "已自动更新" again (docs/architecture/20261031-adapters.md#update_check).
    var autoUpdateSeen: Set<String> = []
    /// Role edited in the sheet (empty id for a new one). The sheet belongs to the settings panel,
    /// so it opens only through `editRole`, which opens the panel too.
    private(set) var editingRole: JSON?
    private(set) var run: RunModel?
    /// What every run is waiting on the person for, across workspaces.
    let inbox = InboxModel()

    /// The background tasks in flight, by name, so a second start replaces the first: the global
    /// stream and the adapters' one wake (`wake`).
    @ObservationIgnored var polls: [String: Task<Void, Never>] = [:]
    /// Whether the lists changed since the last batch of news from the global stream, gathered
    /// for one read a moment later.
    @ObservationIgnored var listsChanged = false
    @ObservationIgnored var batch: Task<Void, Never>?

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
    /// its server stopped serving, and the app lets the store go (`AppModel.kept`).
    func close() {
        for task in polls.values { task.cancel() }
        polls = [:]
        batch?.cancel()
        batch = nil
        run?.close()
    }

    init(api: API, permissions: MacPermissions? = nil) {
        self.api = api
        self.permissions = permissions ?? .unavailable()
        self.chatList = RunPager(query: "kind=\(RunKind.chat.rawValue)", api: api)
    }

    // MARK: Loading

    func boot() async {
        async let m: Void = loadMeta()
        async let r: Void = loadRuns()
        _ = await (m, r)
        await loadSetup()
        await loadLibrary()
        await inbox.refresh(self)
        followEvents()
        openGuideIfNew()
        land()
    }

    /// The first page once started, when none is open yet: what needs the person, not a run at
    /// work. It goes behind Settings if the person opened them meanwhile, leaving them open.
    func land() {
        guard screen == nil else { return }
        if !inbox.open.isEmpty || attention.contains(where: { $0["active"].truthy }) { present(.inbox) }
        else if let ws = currentWorkspace { present(.home(ws.id)) }
        else { present(.newWorkspace) }
    }

    func loadMeta() async {
        do { meta = try await api.get("/api/meta") } catch { fail(error) }
    }

    /// Read a workspace's task records the first time its page shows; later reads come with `loadRuns`.
    func loadHistory(_ workspace: String) async {
        guard histories[workspace] == nil else { return }
        let pager = RunPager(query: "workspace=\(workspace.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")", api: api)
        histories[workspace] = pager
        await pager.refresh()
    }

    func loadRuns() async {
        // Read again when the global stream says a run changed: an unchanged list leaves the sidebar alone.
        if let r = try? await api.get("/api/runs"), r["runs"].array != runs { runs = r["runs"].array }
        await chatList.refresh()
        for pager in histories.values { await pager.refresh() }
        if let r = try? await api.get("/api/runs?attention=1&limit=500"), r["runs"].array != attention { attention = r["runs"].array }
        if let r = try? await api.get("/api/runs?kind=\(RunKind.chat.rawValue)&attention=1&limit=500"), r["runs"].array != chatAttention { chatAttention = r["runs"].array }
        if let r = try? await api.get("/api/runs?kind=\(RunKind.loop.rawValue)&attention=1&limit=500"), r["runs"].array != loopAttention { loopAttention = r["runs"].array }
        if let r = try? await api.get("/api/runs?kind=\(RunKind.consolidation.rawValue)&attention=1&limit=500"), r["runs"].array != consolidationAttention { consolidationAttention = r["runs"].array }
        if let r = try? await api.get("/api/runs/workspaces") {
            if r["workspaces"].array != runWorkspaces { runWorkspaces = r["workspaces"].array }
            let working = Set(r["working"].strings)
            if working != workingWorkspaces { workingWorkspaces = working }
        }
        // An open run waiting in the queue moves up when a run ahead of it starts or goes, which
        // writes nothing to its own log: read its place again.
        if let r = run, r.state.run.status == .queued { await r.read() }
    }

    /// Whether the server has a run at work now (`atWork` of `GET /api/meta`), asked afresh rather
    /// than read from the lists, which may lag; no answer counts as at work.
    // @project-doc docs/architecture/20261031-frontend.md#auto_update
    func runsAtWork() async -> Bool {
        guard let m = try? await api.get("/api/meta") else { return true }
        return !m["atWork"].array.isEmpty
    }

    /// Goals and chats still at work: quitting the server Janus started would interrupt them.
    var working: [JSON] { (attention + chatAttention + loopAttention).filter { $0["active"].truthy } }
    /// The goals at work (the server's `active`), which the inbox and the menu bar count as
    /// "N 个任务在干活"; chats and Loops are not tasks.
    var goalsAtWork: [JSON] { attention.filter { $0["active"].truthy } }

    /// The team a new workspace starts with, and each group's (`team` of `GET /api/setup`).
    var defaultTeam: JSON = .null
    /// The steps a first goal still needs (`onboarding`) and the digital employees by group
    /// (`roleGroups`), as `GET /api/setup` says.
    var setupSteps: [JSON] = []
    var servedRoleGroups: [JSON] = []
    /// The server's limits on a workspace (`GET /api/setup` `limits`): how many of one digital
    /// employee its team runs at once, and how long its shared material may be.
    var setupLimits: JSON = .null
    /// Setting Janus up from the person's own agent (`byAgent` of `GET /api/setup`): the line to
    /// paste into it, which names the server's own `janus` command.
    var byAgent: JSON = .null
    /// Where the popover with that line is open, if anywhere.
    var agentSetupOpen: AgentSetupPlace?
    var maxClones: Int { setupLimits["clones"].int ?? 1 }
    var briefLimit: Int { setupLimits["brief"].int ?? .max }

    func loadSetup() async {
        do {
            let s = try await api.get("/api/setup")
            connections = s["connections"].array
            roles = s["roles"].array.map(Role.init)
            workspaces = s["workspaces"].array.map(Workspace.init)
            defaultTeam = s["team"]
            setupSteps = s["onboarding"].array
            servedRoleGroups = s["roleGroups"].array
            setupLimits = s["limits"]
            byAgent = s["byAgent"]
        } catch { fail(error, context: L.text("读取设置失败")) }
        await AvatarImages.shared.sync(roles, api: api)
        // How each role's tasks went in recent runs; the list works without it.
        roleStats = (try? await api.get("/api/stats/roles")) ?? .null
    }

    // MARK: Navigation state

    /// Where the person came from and went back from, for 返回 and 前进 (⌘[ and ⌘], and the arrows in
    /// the toolbar): every way of going to a page (the sidebar, a row, the inbox, a notification)
    /// is one step, the same way back.
    // @project-doc docs/architecture/20261206-macos_ui_conventions.md#navigation
    var backStack: [Screen] = []
    var forwardStack: [Screen] = []

    /// The settings panel's panes, in the sidebar's order: the app's (general, permissions,
    /// phone access), what chats and teams run on (the Agents, the digital workers, the resource
    /// library, usage), the steward, and 关于 at the foot.
    enum SettingsTab: String, CaseIterable {
        case general, permissions, devices, agents, workers, library, usage, steward, about
    }

    /// The settings page's pane. The last one opened comes back.
    var settingsTab: SettingsTab = SettingsTab(rawValue: UserDefaults.janus.string(forKey: "janus.settingsTab") ?? "") ?? .general {
        didSet { UserDefaults.janus.set(settingsTab.rawValue, forKey: "janus.settingsTab") }
    }
    /// The resource library's tabs: skills and MCP servers, each with its own router.
    enum LibraryKind: String, CaseIterable {
        case skill, mcp
    }

    /// How many times the library changed since launch (the global stream's `library`): what a
    /// view of it that is not the library page reads again on.
    var libraryChanges = 0

    /// The library tab shown. The last one opened comes back.
    var libraryKind: LibraryKind = LibraryKind(rawValue: UserDefaults.janus.string(forKey: "janus.libraryKind") ?? "") ?? .skill {
        didSet { UserDefaults.janus.set(libraryKind.rawValue, forKey: "janus.libraryKind") }
    }

    enum AgentEditorRequest: Equatable {
        /// A new agent of `kind` on `auth`; `template` brings that auth's environment template in.
        case new(kind: String, auth: String?, template: Bool)
        case existing(String)
    }
    var agentEditorRequest: AgentEditorRequest?
    /// The environment text of the agent editor while it is open, for the end-to-end state.
    var agentEditorEnv: String?
    /// What the server said of the draft in the digital employee editor while it is open
    /// (`POST /api/roles/draft`), for the end-to-end state.
    var roleEditorJudged: JSON?

    var editingMcp: McpEditing?

    /// The settings page covers the main window; closing it shows the screen underneath again.
    var showingSettings = false
    /// A section of a pane to scroll to once it shows; the pane clears it after scrolling.
    var settingsSection: SettingsSection?

    /// Shows a page without touching the history.
    func present(_ s: Screen) {
        if case .run(let id) = s {
            Notifier.shared.withdraw(run: id)
            // The sidebar follows: a run opened from the inbox, a notification or another
            // workspace's page shows its own workspace's runs around it.
            if let ws = runs.first(where: { $0["id"].str == id })?["config"]["workspace"]["id"].string, !ws.isEmpty, ws != currentWorkspaceId {
                rememberWorkspace(ws)
            }
            if run?.id != id {
                run?.close()
                let m = RunModel(id: id, store: self)
                run = m
                Task { await m.read() }
            } else if screen != s, let m = run {
                // Coming back to the open run: read it again rather than trust a stream that may have stopped.
                Task { await m.read() }
            }
        } else if case .home(let ws) = s {
            rememberWorkspace(ws)
        }
        screen = s
    }

    // MARK: Lookups

    func kind(_ id: String) -> JSON? { meta["kinds"].array.first { $0["id"].str == id } }
    /// One way to sign in of an agent kind, as the catalog describes it.
    func auth(_ kind: String, _ id: String) -> JSON? { self.kind(kind)?["auths"].array.first { $0["id"].str == id } }
    /// Whether the agent is set up by its environment lines (Claude's custom API).
    func envAuth(_ kind: String, _ auth: String) -> Bool { self.auth(kind, auth)?["env"].truthy == true }
    func connection(_ id: String) -> JSON? { connections.first { $0["id"].str == id } }
    func role(_ id: String) -> Role? { roles.first { $0.id == id } }
    func workspace(_ id: String) -> Workspace? { workspaces.first { $0.id == id } }
    var okConnections: [JSON] { connections.filter { $0["phase"].str == "ok" } }
    /// The newest goals of workspace `ws`, by the workspace the server says each is one of.
    func runs(of ws: Workspace) -> [JSON] { runs.filter { $0["workspace"].str == ws.id } }

    /// What a first task needs, in order, and what of it is done (`take` goes where each is done).
    var onboarding: [SetupProgress] { setupSteps.compactMap(SetupProgress.init) }

    /// What the service makes of folder `path` for a workspace (`GET /api/inspect`); nil when it
    /// cannot say.
    func inspectFolder(_ path: String) async -> JSON? {
        try? await api.get("/api/inspect?path=\(API.q(path))")
    }

    // MARK: Setup objects

    static let roleColors = ["#c96442", "#7b6cc2", "#3f7d5b", "#b5852b", "#2f7f8c", "#b04d6d", "#5f6b7a", "#8a6a4f"]

    func newRole(connection: String = "") {
        editRole(["id": "", "name": JSON(L.text("新数字员工")), "desc": "", "group": "", "connection": JSON(connection.isEmpty ? okConnections.first?["id"].str ?? "" : connection), "model": "", "effort": "", "session": [:], "lead": false, "color": JSON(Self.roleColors[roles.count % Self.roleColors.count]), "init": "", "prompt": "", "resources": []])
    }

    /// Opens a role in the editor, over the settings pane it belongs to.
    func editRole(_ role: JSON) {
        openSettings(.workers)
        editingRole = role
    }

    func closeRoleEditor() {
        editingRole = nil
    }

    /// The kinds of setup object `/api/setup/{kind}` saves and deletes.
    enum SetupKind: String { case connections, roles, workspaces }

    @discardableResult
    func save(_ kind: SetupKind, _ body: JSON) async throws -> JSON {
        let saved = try await api.post("/api/setup/\(kind.rawValue)", body)
        await loadSetup()
        return saved
    }

    /// Give a digital employee its own picture (the image file as chosen; the service crops it
    /// square), or take it back to its initials.
    func setAvatar(_ role: String, image: Data?) async throws {
        let path = "/api/roles/\(API.q(role))/avatar"
        if let image { _ = try await api.put(path, ["data": JSON(image.base64EncodedString())]) } else { try await api.delete(path) }
        await loadSetup()
    }

    /// Take (`adopt`) or decline the newer default text of a field the person edited on a default
    /// digital employee. Returns the role as saved.
    func seedChoice(_ role: String, _ field: String, adopt: Bool) async throws -> JSON {
        let saved = try await api.post("/api/roles/\(role)/seed", ["field": JSON(field), "adopt": JSON(adopt)])
        await loadSetup()
        return saved
    }

    func delete(_ kind: SetupKind, _ id: String) async throws {
        try await api.delete("/api/setup/\(kind.rawValue)/\(API.q(id))")
        await loadSetup()
    }

    func createRun(goal: String, workspace: String, images: [PastedImage] = []) async {
        do {
            // What the person should know before it starts (changes not committed yet, which the
            // run can start from too; another run in a directory outside git); they may go ahead.
            let pre = try await api.get("/api/runs/preflight?workspace=\(workspace.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? workspace)")
            let warnings = pre["warnings"].strings
            var carry = false
            if !pre["uncommitted"].strings.isEmpty {
                guard let picked = choose(L.text("带上还没提交的改动吗？"), warnings.joined(separator: "\n\n"),
                                          [L.text("带上这些改动"), L.text("不带，从最近的提交开始")]) else { return }
                carry = picked == 0
            } else if !warnings.isEmpty, !confirm(L.text("继续执行？"), warnings.joined(separator: "\n\n"), ok: L.text("继续"), destructive: false) {
                return
            }
            let r = try await api.post("/api/runs", ["goal": JSON(goal), "workspace": JSON(workspace), "images": .array(images.map(\.json)), "carry": .bool(carry)], timeout: images.isEmpty ? nil : 120)
            goalDraft = ""
            goalImages = []
            await loadRuns()
            open(.run(r["id"].str))
        } catch { fail(error, context: L.text("创建失败")) }
    }

    /// Delete a run with everything Janus kept for it. A run that is still working is refused by
    /// the server as well: stop it first. Asks before deleting unless the person chose not to be
    /// asked again; the workspace's own files stay either way.
    func deleteRun(_ id: String) async {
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
        await removeRun(id, done: L.text("已删除任务"))
    }

    /// A chat goes with its directory; one still talking is stopped, there is nothing to stop first.
    private func deleteChat(_ row: JSON) async {
        let id = row["id"].str
        guard confirmDeleteChat(row["title"].str, role: row["config"]["members"][0]["name"].str, project: row["project"].string) else { return }
        await removeRun(id, done: L.text("已删除对话"))
    }

    /// Delete run `id` on the server, then let it go everywhere: the open run closes, the lists and
    /// the inbox are read again and the history forgets it; `done` says so.
    private func removeRun(_ id: String, done: String) async {
        do {
            try await api.delete("/api/runs/\(id)")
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
        leave(.run(id))
        show(done)
    }

    // MARK: Toast

    /// The draft a new-workspace sheet starts from.
    static let blankWorkspace: JSON = ["id": "", "name": "", "path": "", "lead": "", "members": [], "brief": ""]

    func show(_ msg: String) {
        toast = msg
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 3_400_000_000)
            if !Task.isCancelled { self?.toast = nil }
        }
    }
}
