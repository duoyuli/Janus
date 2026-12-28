import Foundation
@testable import JanusBase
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
        memory.editingMemory = ["id": "m1", "project": "p1"]
        #expect(s.sheet?.id == "memory:m1")
        s.show(.sharedContext(SharedContextDraft(project: "p1", text: "")))
        #expect(s.sheet?.id == "shared-context:p1" && memory.editingMemory == nil, "no wait for the first to close")
        memory.editingMemory = nil
        #expect(s.sheet?.id == "shared-context:p1", "closing another kind closes nothing")
        s.closeSheet()
        #expect(s.sheet == nil)
    }

    /// A change made in a sheet stays in it: the same sheet, changed in place.
    @Test func aChangeInASheetKeepsIt() {
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
        let s = stores.root
        let steward = stores.steward
        steward.stewardSend = FollowUpSend(id: "f1", project: "p1", who: .preset("a"), goal: "x")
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

    /// Signing an account in again waits for its server; a sheet the person opened meanwhile stays, and
    /// they are told why the other did not open.
    @Test func signingInAgainTakesNoSheetAway() async {
        let stores = AppStores.forTests(API(replay: StewardServer()))
        let s = stores.root
        let steward = stores.steward
        await steward.loadSteward()
        let source: JSON = ["id": "g", "name": "GitHub", "connector": ["preset": "github"]]
        stores.memory.editingMemory = ["id": "m1"]
        await steward.connectAgain(source, at: "login")
        #expect(s.sheet?.id == "memory:m1" && steward.stewardConnect == nil)
        #expect(s.toast?.contains("GitHub") == true)
        s.closeSheet()
        await steward.connectAgain(source, at: "login")
        #expect(s.sheet?.id == "connect:github" && steward.stewardConnect?.key == "login")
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

/// A steward that knows one kind of account.
private final class StewardServer: ServedReplay, @unchecked Sendable {
    func answer(_ path: String) -> JSON {
        ["setup": ["presets": [["preset": "github", "steps": [["key": "about"], ["key": "login"]]]]]]
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
