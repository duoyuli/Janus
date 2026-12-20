import Foundation
import JanusBase
import JanusWire

/// Going between pages: the history 返回 and 前进 walk, and the settings panes other places open.
/// The state lives on the store (`backStack`, `settingsTab`, …); `present` shows a page.
extension AppStore {
    /// Steps kept each way: enough for a session, never a growing list.
    static let historyLimit = 50

    package func open(_ s: Screen) {
        // Settings float over the window: going to a page shows it, so they close.
        showingSettings = false
        if let from = screen, from != s {
            backStack.append(from)
            if backStack.count > Self.historyLimit { backStack.removeFirst() }
            forwardStack.removeAll()
        }
        present(s)
    }

    /// Whether 返回 first steps out of the open run's inner page: a subtask's or a member's page, or a
    /// collaborator's session in the middle of the workbench.
    private var runStepsBack: Bool {
        guard case .run = screen, let r = run, !r.isChat, !r.isLoop else { return false }
        return r.page.isDetail || r.sessionTab != nil
    }

    package var canGoBack: Bool { runStepsBack || !backStack.isEmpty }

    /// 返回 (⌘[ and the toolbar's arrow): out of the run's inner page, otherwise to the page before.
    package func back() {
        if runStepsBack, let r = run {
            if r.sessionTab != nil && !r.page.isDetail { r.sessionTab = nil } else { r.show(.workbench) }
            return
        }
        goBack()
    }

    /// One step back through the pages; nothing when there is nowhere to go back to.
    func goBack() {
        guard let to = backStack.popLast() else { return }
        if let from = screen { forwardStack.append(from) }
        present(to)
    }

    package func goForward() {
        guard let to = forwardStack.popLast() else { return }
        if let from = screen { backStack.append(from) }
        present(to)
    }

    /// A page that is gone (a deleted run, chat or team) leaves the history both ways; shown
    /// now, the window goes back a step, or to the team's page (the inbox without one).
    package func leave(_ s: Screen) {
        // Two steps to the same page in a row are one.
        let squeeze = { (xs: [Screen]) in xs.filter { $0 != s }.reduce(into: [Screen]()) { acc, x in if acc.last != x { acc.append(x) } } }
        backStack = squeeze(backStack)
        forwardStack = squeeze(forwardStack)
        // A step to the page already shown goes nowhere.
        if backStack.last == screen { backStack.removeLast() }
        if forwardStack.last == screen { forwardStack.removeLast() }
        guard screen == s else { return }
        if let to = backStack.popLast() { present(to) }
        else if let team = currentTeam { present(.home(team.id)) }
        else { present(.inbox) }
    }

    var currentTeamId: String {
        get { UserDefaults.janus.string(forKey: "janus.team") ?? "" }
    }
    func rememberTeam(_ id: String) { UserDefaults.janus.set(id, forKey: "janus.team") }
    package var currentTeam: Team? { team(currentTeamId) ?? teams.first }

    /// Open the agent editor over Settings › Agent: on a new agent, or on one by id.
    package func editAgent(_ request: AgentEditorRequest) {
        openSettings(.agents)
        switch request {
        case let .new(kind, auth, template): show(.agent(agentDraft(kind, auth: auth, template: template)))
        case let .existing(id): if let agent = agent(id) { show(.agent(agent)) }
        }
    }

    /// A new agent of `kind` on `auth` (its first when none), with that auth's environment
    /// template when `template`.
    private func agentDraft(_ kind: String, auth: String?, template: Bool) -> JSON {
        let k = self.kind(kind)
        let auth = auth ?? k?["auths"][0]["id"].str ?? ""
        let env = template ? self.auth(kind, auth)?["template"].str ?? "" : ""
        return ["kind": JSON(kind), "auth": JSON(auth), "name": k?["name"] ?? "", "api": "openai-completions", "prompt": "", "envText": JSON(env)]
    }

    package func openLibrary(_ kind: LibraryKind) {
        libraryKind = kind
        openSettings(.library)
    }

    package func openSettings(_ tab: SettingsTab) {
        settingsTab = tab
        showingSettings = true
    }

    /// Opens a pane scrolled to one of its sections.
    package func openSettings(_ section: SettingsSection) {
        settingsSection = section
        openSettings(section.tab)
    }
}
