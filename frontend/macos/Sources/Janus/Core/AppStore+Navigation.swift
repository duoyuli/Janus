import Foundation

/// Going between pages: the history 返回 and 前进 walk, and the settings panes other places open.
/// The state lives on the store (`backStack`, `settingsTab`, …); `present` shows a page.
extension AppStore {
    /// Steps kept each way: enough for a session, never a growing list.
    static let historyLimit = 50

    func open(_ s: Screen) {
        // Settings float over the window: going to a page shows it, so they close.
        showingSettings = false
        if let from = screen, from != s {
            backStack.append(from)
            if backStack.count > Self.historyLimit { backStack.removeFirst() }
            forwardStack.removeAll()
        }
        present(s)
    }

    /// Whether 返回 first steps out of the open run's inner page: a task's or an agent's page, or a
    /// collaborator's session in the group's place.
    private var runStepsBack: Bool {
        guard case .run = screen, let r = run, !r.isChat, !r.isLoop else { return false }
        return r.page.isDetail || r.focus != nil
    }

    var canGoBack: Bool { runStepsBack || !backStack.isEmpty }

    /// 返回 (⌘[ and the toolbar's arrow): out of the run's inner page, otherwise to the page before.
    func back() {
        if runStepsBack, let r = run {
            if r.focus != nil && !r.page.isDetail { r.focus = nil } else { r.show(.board) }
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

    func goForward() {
        guard let to = forwardStack.popLast() else { return }
        if let from = screen { backStack.append(from) }
        present(to)
    }

    /// A page that is gone (a deleted run, chat or workspace) leaves the history both ways; shown
    /// now, the window goes back a step, or to the workspace's page (the inbox without one).
    func leave(_ s: Screen) {
        // Two steps to the same page in a row are one.
        let squeeze = { (xs: [Screen]) in xs.filter { $0 != s }.reduce(into: [Screen]()) { acc, x in if acc.last != x { acc.append(x) } } }
        backStack = squeeze(backStack)
        forwardStack = squeeze(forwardStack)
        // A step to the page already shown goes nowhere.
        if backStack.last == screen { backStack.removeLast() }
        if forwardStack.last == screen { forwardStack.removeLast() }
        guard screen == s else { return }
        if let to = backStack.popLast() { present(to) }
        else if let ws = currentWorkspace { present(.home(ws.id)) }
        else { present(.inbox) }
    }

    var currentWorkspaceId: String {
        get { UserDefaults.janus.string(forKey: "janus.ws") ?? "" }
    }
    func rememberWorkspace(_ id: String) { UserDefaults.janus.set(id, forKey: "janus.ws") }
    var currentWorkspace: Workspace? { workspace(currentWorkspaceId) ?? workspaces.first }

    func editAgent(_ request: AgentEditorRequest) {
        agentEditorRequest = request
        openSettings(.agents)
    }

    func openLibrary(_ kind: LibraryKind) {
        libraryKind = kind
        openSettings(.library)
    }

    func openSettings(_ tab: SettingsTab) {
        settingsTab = tab
        showingSettings = true
    }

    /// Opens a pane scrolled to one of its sections.
    func openSettings(_ section: SettingsSection) {
        settingsSection = section
        openSettings(section.tab)
    }
}
