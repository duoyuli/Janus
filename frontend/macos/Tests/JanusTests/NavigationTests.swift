import Foundation
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// 返回 and 前进 through the pages (docs/architecture/20261206-macos_ui_conventions.md#navigation). Each test has
/// a store of its own; its API points at a closed port, and the pages used open no run.
@MainActor
struct NavigationTests {
    private func stores() -> AppStores { AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!)) }

    @Test func backAndForwardRetraceThePages() {
        let stores = self.stores()
        let s = stores.root
        s.open(.inbox)
        s.open(.start(.anywhere))
        s.open(.steward)
        #expect(s.canGoBack)
        s.back()
        #expect(s.screen == .start(.anywhere))
        s.back()
        #expect(s.screen == .inbox)
        #expect(!s.canGoBack)
        // Nowhere further back: nothing changes.
        s.back()
        #expect(s.screen == .inbox)
        s.goForward()
        #expect(s.screen == .start(.anywhere))
        s.goForward()
        #expect(s.screen == .steward)
        #expect(s.forwardStack.isEmpty)
    }

    /// A project deleted leaves the history with all of its pages, and the one shown gives way to the
    /// page before it; another project's pages stay.
    @Test func aDeletedProjectsPagesLeaveTheHistory() {
        let s = self.stores().root
        for page in [Screen.project("q"), .project("p"), .memory("p"), .inbox, .loops("p"), .start(.project("p"))] { s.open(page) }
        s.back()
        s.leavePages { $0 == "p" }
        #expect(s.screen == .inbox)
        #expect(s.backStack == [.project("q")] && s.forwardStack.isEmpty)
    }

    /// Settings fill the window: going to a page from them (试聊, a notification, a new start)
    /// closes them, so the page is what the person sees.
    @Test func goingToAPageClosesTheSettings() {
        let stores = self.stores()
        let s = stores.root
        s.open(.inbox)
        s.openSettings(.agents)
        #expect(s.showingSettings)
        s.open(.start(.anywhere))
        #expect(!s.showingSettings)
        #expect(s.screen == .start(.anywhere))
    }

    /// A section opens the pane it is in: updates and feedback in 关于, a digital
    /// employee on its own page of 数字员工和团队, a new one in the sheet over it.
    @Test func aSectionOpensItsPane() {
        let stores = self.stores()
        let s = stores.root
        s.openSettings(SettingsSection.feedback)
        #expect(s.settingsTab == .about && s.settingsSection == .feedback)
        s.openSettings(SettingsSection.updates)
        #expect(s.settingsTab == .about)
        s.openSettings(SettingsSection.hostEnv)
        #expect(s.settingsTab == .permissions)
        s.settingsPeople = .presets
        s.editEmployee(["id": "r"])
        #expect(s.settingsTab == .employees && s.settingsPeople == .employees && s.settingsEmployee == "r" && s.sheet == nil)
        s.editEmployee(["id": "", "name": ""])
        #expect(s.settingsEmployee == "r" && s.sheet?.id == "employee:")
        s.sheet = nil
        s.take(.agent)
        #expect(s.settingsTab == .agents)
        s.take(.employees)
        #expect(s.settingsTab == .employees)
    }

    @Test func theFirstPageAfterStartingLeavesSettingsOpen() {
        let stores = self.stores()
        let s = stores.root
        s.openSettings(.steward)
        s.land()
        #expect(s.showingSettings)
        #expect(s.screen == .start(.anywhere))
        s.land()
        #expect(s.screen == .start(.anywhere), "a page already open stays")
    }

    @Test func goingSomewhereNewDropsTheWayForward() {
        let stores = self.stores()
        let s = stores.root
        s.open(.inbox)
        s.open(.start(.anywhere))
        s.back()
        #expect(s.forwardStack == [.start(.anywhere)])
        s.open(.steward)
        #expect(s.forwardStack.isEmpty)
        #expect(s.backStack == [.inbox])
    }

    @Test func openingThePageShownIsNoStep() {
        let stores = self.stores()
        let s = stores.root
        s.open(.inbox)
        s.open(.inbox)
        #expect(s.backStack.isEmpty)
        #expect(!s.canGoBack)
    }

    @Test func aPageThatIsGoneLeavesTheHistory() {
        let stores = self.stores()
        let s = stores.root
        s.open(.inbox)
        s.open(.start(.anywhere))
        s.open(.inbox)
        s.open(.steward)
        s.back()
        // On the inbox, with the start page behind it and the steward ahead.
        s.leave(.start(.anywhere))
        // inbox, (start gone), inbox: the two inboxes in a row are one step, and that step is the
        // page shown, so there is nowhere back.
        #expect(s.backStack.isEmpty)
        #expect(s.forwardStack == [.steward])
        #expect(s.screen == .inbox)
    }

    @Test func leavingThePageShownGoesBackAStep() {
        let stores = self.stores()
        let s = stores.root
        s.open(.inbox)
        s.open(.start(.anywhere))
        s.leave(.start(.anywhere))
        #expect(s.screen == .inbox)
        #expect(s.backStack.isEmpty)
    }

    @Test func theHistoryStaysShort() {
        let stores = self.stores()
        let s = stores.root
        for i in 0..<(AppStore.historyLimit + 10) { s.open(i.isMultiple(of: 2) ? .inbox : .start(.anywhere)) }
        #expect(s.backStack.count == AppStore.historyLimit)
    }
}

/// A page under the settings or the demonstration is not looked at: a delivery that comes meanwhile
/// is not taken as seen.
@Test @MainActor func aCoveredPageIsNotInView() {
    let stores = AppStores.forTests()
    stores.root.open(.run("r1"))
    #expect(stores.runInView == "r1")
    stores.root.showingSettings = true
    #expect(stores.runInView == nil)
    stores.root.showingSettings = false
    #expect(stores.startTour() && stores.runInView == nil)
    stores.endTour()
    #expect(stores.runInView == "r1")
}
