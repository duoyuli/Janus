import Foundation
import JanusBase
import JanusWire

/// Going between pages: the history 返回 and 前进 walk, and the settings panes other places open.
/// The state lives on the store (`backStack`, `settingsTab`, …); `present` shows a page.
extension AppStore {
    /// Steps kept each way: enough for a session, never a growing list.
    static let historyLimit = 50

    /// The one way to a page: every jump is a step 返回 can take back.
    // @project-doc docs/architecture/20261206-macos_ui_conventions.md#navigation
    package func open(_ s: Screen) {
        // Settings fill the window: going to a page shows it, so they close.
        showingSettings = false
        if let from = screen, from != s {
            backStack.append(from)
            if backStack.count > Self.historyLimit { backStack.removeFirst() }
            forwardStack.removeAll()
        }
        present(s)
    }

    package var canGoBack: Bool { !backStack.isEmpty }

    /// 返回 (⌘[ and the bar's arrow): one step back through the pages; nothing when there is nowhere
    /// to go back to.
    package func back() {
        guard let to = backStack.popLast() else { return }
        if let from = screen { forwardStack.append(from) }
        present(to)
    }

    package func goForward() {
        guard let to = forwardStack.popLast() else { return }
        if let from = screen { backStack.append(from) }
        present(to)
    }

    /// A chat others joined is a task now, under the same id: the history names it so both ways, and
    /// the page shown is read again as one, with what was written on it and not sent yet.
    func becameRun(_ id: String) {
        let swap = { (s: Screen) in s == .solo(id) ? Screen.run(id) : s }
        backStack = backStack.map(swap)
        forwardStack = forwardStack.map(swap)
        if screen == .solo(id) {
            let chat = run
            present(.run(id))
            if let chat, chat.id == id, let run, run !== chat { run.takeDrafts(of: chat) }
        }
        Task { await loadRuns() }
    }

    /// A page that is gone (a deleted task, chat or project) leaves the history both ways; shown
    /// now, the window goes back a step, or to the start page.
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
        else { present(.start(.anywhere)) }
    }

    /// The pages of each project `gone` says is gone leave too: its own, its Loops, its memory and
    /// where something starts in it.
    package func leavePages(of gone: (String) -> Bool) {
        for s in Set(backStack + forwardStack + [screen].compactMap { $0 }) {
            switch s {
            case .project(let id), .loops(let id), .memory(let id), .start(.project(let id)): if gone(id) { leave(s) }
            default: continue
            }
        }
    }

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

    /// The team presets: the second half of Settings › 数字员工和团队.
    package func openPresets() {
        settingsPeople = .presets
        openSettings(.employees)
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
        if section == .feedback { writeFeedback() }
        openSettings(section.tab)
    }
}
