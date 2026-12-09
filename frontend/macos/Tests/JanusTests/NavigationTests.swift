import Foundation
import Testing
@testable import Janus

/// 返回 and 前进 through the pages (docs/architecture/20261206-macos_ui_conventions.md#navigation). Each test has
/// a store of its own; its API points at a closed port, and the pages used open no run.
@MainActor
struct NavigationTests {
    private func store() -> AppStore { AppStore(api: API(base: URL(string: "http://127.0.0.1:9")!)) }

    @Test func backAndForwardRetraceThePages() {
        let s = store()
        s.open(.inbox)
        s.open(.chats)
        s.open(.newWorkspace)
        #expect(s.canGoBack)
        s.back()
        #expect(s.screen == .chats)
        s.back()
        #expect(s.screen == .inbox)
        #expect(!s.canGoBack)
        // Nowhere further back: nothing changes.
        s.back()
        #expect(s.screen == .inbox)
        s.goForward()
        #expect(s.screen == .chats)
        s.goForward()
        #expect(s.screen == .newWorkspace)
        #expect(s.forwardStack.isEmpty)
    }

    /// Settings float over the window: going to a page from them (试聊, a notification, 新对话)
    /// closes them, so the page is what the person sees.
    @Test func goingToAPageClosesTheSettings() {
        let s = store()
        s.open(.inbox)
        s.openSettings(.agents)
        #expect(s.showingSettings)
        s.open(.chats)
        #expect(!s.showingSettings)
        #expect(s.screen == .chats)
    }

    /// A section opens the pane it is in: updates and feedback in 关于, an employee over 数字员工.
    @Test func aSectionOpensItsPane() {
        let s = store()
        s.openSettings(SettingsSection.feedback)
        #expect(s.settingsTab == .about && s.settingsSection == .feedback)
        s.openSettings(SettingsSection.updates)
        #expect(s.settingsTab == .about)
        s.openSettings(SettingsSection.hostEnv)
        #expect(s.settingsTab == .permissions)
        s.editEmployee(["id": "r"])
        #expect(s.settingsTab == .employees)
        s.take(.agent)
        #expect(s.settingsTab == .agents)
        s.take(.employees)
        #expect(s.settingsTab == .employees)
    }

    @Test func theFirstPageAfterStartingLeavesSettingsOpen() {
        let s = store()
        s.openSettings(.steward)
        s.land()
        #expect(s.showingSettings)
        #expect(s.screen == .newWorkspace)
        s.land()
        #expect(s.screen == .newWorkspace, "a page already open stays")
    }

    @Test func goingSomewhereNewDropsTheWayForward() {
        let s = store()
        s.open(.inbox)
        s.open(.chats)
        s.back()
        #expect(s.forwardStack == [.chats])
        s.open(.newWorkspace)
        #expect(s.forwardStack.isEmpty)
        #expect(s.backStack == [.inbox])
    }

    @Test func openingThePageShownIsNoStep() {
        let s = store()
        s.open(.inbox)
        s.open(.inbox)
        #expect(s.backStack.isEmpty)
        #expect(!s.canGoBack)
    }

    @Test func aPageThatIsGoneLeavesTheHistory() {
        let s = store()
        s.open(.inbox)
        s.open(.chats)
        s.open(.inbox)
        s.open(.newWorkspace)
        s.back()
        // On the inbox, with the chats page behind it and the new workspace ahead.
        s.leave(.chats)
        // inbox, (chats gone), inbox: the two inboxes in a row are one step, and that step is the
        // page shown, so there is nowhere back.
        #expect(s.backStack.isEmpty)
        #expect(s.forwardStack == [.newWorkspace])
        #expect(s.screen == .inbox)
    }

    @Test func leavingThePageShownGoesBackAStep() {
        let s = store()
        s.open(.inbox)
        s.open(.chats)
        s.leave(.chats)
        #expect(s.screen == .inbox)
        #expect(s.backStack.isEmpty)
    }

    @Test func theHistoryStaysShort() {
        let s = store()
        for i in 0..<(AppStore.historyLimit + 10) { s.open(i.isMultiple(of: 2) ? .inbox : .chats) }
        #expect(s.backStack.count == AppStore.historyLimit)
    }
}
