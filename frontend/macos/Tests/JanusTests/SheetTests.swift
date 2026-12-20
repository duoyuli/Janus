import Foundation
@testable import JanusPlatform
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// The window's one form sheet (`AppSheet`): opening one from another replaces it, and what was
/// asked for while the macOS permissions review showed waits for it to close. The store's API
/// points at a closed port; no page reads anything.
@MainActor
struct SheetTests {
    @Test func aSheetOpenedFromAnotherReplacesIt() {
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
        let s = stores.root
        let memory = stores.memory
        memory.editingMemory = ["id": "m1", "team": "t1"]
        #expect(s.sheet?.id == "memory:m1")
        s.editingSharedContext = ["id": "t1"]
        #expect(s.sheet?.id == "shared-context:t1" && memory.editingMemory == nil, "no wait for the first to close")
        memory.editingMemory = nil
        #expect(s.editingSharedContext != nil, "closing another kind closes nothing")
        s.editingSharedContext = nil
        #expect(s.sheet == nil)
    }

    /// An employee editor going away clears only what the server told it: one taken down and the
    /// next put up at once go out of order on a loaded Mac, and the old one's going cleared the new
    /// one's word for as long as it stayed open (the pi scenario waited 60 s for 「负责人判断」).
    @Test func anEmployeeEditorGoingAwayClearsOnlyItsOwnWord() {
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
        let s = stores.root
        let agents = stores.agents
        let (old, new) = (UUID(), UUID())
        agents.employeeEditorJudged = (old, ["canLead": false])
        agents.employeeEditorJudged = (new, ["canLead": true])
        agents.employeeEditorGone(old)
        #expect(agents.employeeEditorJudged?.judged["canLead"] == true)
        agents.employeeEditorGone(new)
        #expect(agents.employeeEditorJudged == nil)
    }

    /// A change made in a sheet stays in it: the same sheet, changed in place.
    @Test func aChangeInASheetKeepsIt() {
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
        let s = stores.root
        let steward = stores.steward
        steward.stewardSend = FollowUpSend(id: "f1", to: .team(id: "t1", name: "A"), goal: "x")
        steward.stewardSend?.goal = "y"
        #expect(steward.stewardSend?.goal == "y" && s.sheet?.id == "follow-up:f1")
    }

    /// Connecting an account is a sheet of the router like the rest: what the person types stays
    /// in it, another sheet replaces it, and closing it ends it.
    @Test func connectingAnAccountIsOneOfTheSheets() {
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
        let s = stores.root
        let memory = stores.memory
        let steward = stores.steward
        steward.openConnect(["preset": "github", "steps": [["key": "about"], ["key": "login"]]])
        #expect(s.sheet?.id == "connect:github")
        steward.stewardConnect?.address = "a@b.c"
        steward.stewardConnect?.step += 1
        #expect(steward.stewardConnect?.address == "a@b.c" && steward.stewardConnect?.key == "login" && s.sheet?.id == "connect:github")
        s.closeSheet()
        #expect(steward.stewardConnect == nil && s.sheet == nil)
        steward.openConnect(["preset": "gmail"])
        memory.editingMemory = ["id": "m1"]
        #expect(steward.stewardConnect == nil && s.sheet?.id == "memory:m1", "no second sheet over the window")
    }

    /// The guide asked for at launch shows once the permissions review closes, not over it.
    @Test func theGuideWaitsForThePermissionsReview() {
        let permissions = MacPermissions(installation: .init(bundleID: "local.janus.test", requirement: ""), system: .init(
            allowed: { _ in false }, requestScreen: { false }, openSettings: { _ in true }, revealApp: {}, relaunch: {}))
        permissions.prepareForLaunch()
        #expect(permissions.reviewPresented)
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!), permissions: permissions)
        let s = stores.root
        let seen = s.guide.seen
        defer { s.guide.seen = seen }
        s.show(.guide)
        #expect(s.sheet == nil)
        permissions.dismissReview()
        s.showWaiting()
        #expect(s.guideShown)
        s.closeGuide()
        #expect(s.sheet == nil && s.guide.seen)
    }
}
