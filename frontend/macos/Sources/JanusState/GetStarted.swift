import JanusBase
import JanusWire

extension AppStore {
    /// Whether the start page is the one of a Janus without a project, which has the steps of
    /// 「开始使用 Janus」 itself: the sidebar leaves them to it.
    package var onFirstPage: Bool { screen == .start(.anywhere) && projects.isEmpty }

    /// Take the person where a step is done.
    package func take(_ go: GetStarted.Go) {
        switch go {
        case .agents: openSettings(.agents)
        case .newProject: show(.newProject)
        case .start(let project): open(.start(.project(project)))
        case .record(let id, let owner): open(.record(id, owner))
        }
    }

    /// The person closed the list: it stays away until Help brings it back, which is said.
    package func closeGetStarted() async {
        guard await openGetStarted(false) else { return }
        show(L.text("需要时从「帮助 › 开始使用清单」再打开"))
    }

    /// The list, as the Help menu and Settings › 关于 open it: with the settings closed and the
    /// sidebar open, where it is.
    package func showGetStarted() async {
        guard await openGetStarted(true) else { return }
        showingSettings = false
        getStartedAsked += 1
    }

    private func openGetStarted(_ open: Bool) async -> Bool {
        await mutate(.put, "/api/get-started", ["open": .bool(open)], failed: L.text("改「开始使用」清单失败")) { await loadSidebar(told: false) } != nil
    }
}
