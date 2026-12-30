import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusSolos
import JanusState
import JanusWire
import Testing

/// The Loop form: what a new one starts with, how a Loop reads into it, and what saving sends.
struct LoopDraftTests {
    @Test func aNewLoopStartsEmptyAndLooksEveryMorning() {
        let new = LoopDraft(["id": "", "project": "p1"])
        #expect(new.name.isEmpty && new.prompt.isEmpty)
        #expect(new.when.often == .daily && new.when.schedule?.cron == "0 9 * * *")
    }

    @Test func aLoopReadsIntoItsFormAndBack() {
        let loop: JSON = ["id": "l1", "name": "看 CI", "prompt": "看主分支",
                          "schedule": ["cron": "5 20 * * 0"], "scheduleShape": ["kind": "weekly", "day": 0, "hour": 20, "minute": 5]]
        let draft = LoopDraft(loop)
        #expect(draft.when.often == .weekly && draft.when.weekday == 0)
        // 接口人 does every Loop: who does it is nothing to send, and the server refuses fields it does not know.
        #expect(draft.body == ["name": "看 CI", "prompt": "看主分支", "schedule": ["cron": "5 20 * * 0"]])
        #expect(LoopDraft(["id": "l2", "schedule": .null]).when.schedule == nil, "one that looks only when called")
        // An expression of no common shape is kept as it was written.
        let odd = LoopDraft(["id": "l3", "schedule": ["cron": "0 9,17 * * *"], "scheduleShape": ["kind": "cron", "cron": "0 9,17 * * *"]])
        #expect(odd.when.often == .cron && odd.when.schedule?.cron == "0 9,17 * * *")
    }

    @Test func itSaysWhatIsStillToFillIn() {
        var draft = LoopDraft(["id": ""])
        #expect(draft.missing != nil, "what to look at")
        draft.prompt = "看 CI"
        #expect(draft.missing == nil)
    }
}

/// Which Loop a project's page shows. The store's API points at a closed port; nothing is read.
@MainActor
struct LoopsPageTests {
    @Test func theLoopPickedIsShownWhileItIsTheProjects() {
        let loops = AppStores.forTests().loops
        loops.read = .init(loops: [["id": "a", "project": "p1"], ["id": "b", "project": "p1", "solo": "s1"], ["id": "c", "project": "p2"]])
        #expect(loops.shown(in: "p1")?["id"].str == "a", "the first, with none picked")
        loops.picked = "b"
        #expect(loops.shown(in: "p1")?["id"].str == "b")
        #expect(loops.shown(in: "p2")?["id"].str == "c", "one picked in another project is not shown here")
        #expect(loops.shown(in: "p3") == nil)
        #expect(loops.loop(ofRun: "s1")?["id"].str == "b")
    }

    @Test func thereIsMoreOfALogOnlyWhileAsManyCameAsWereAsked() {
        let wake: JSON = ["at": 1]
        #expect(LoopsStore.Log(loop: "a", limit: 2, wakes: [wake, wake]).more)
        #expect(!LoopsStore.Log(loop: "a", limit: 2, wakes: [wake]).more)
        #expect(!LoopsStore.Log(loop: "a", limit: LoopsStore.Log.most, wakes: Array(repeating: wake, count: LoopsStore.Log.most)).more, "the server gives no more")
    }
}

/// 接口人 out of reach stops every Loop: it is said once, where the Loops are.
@MainActor struct StoppedLoopsTests {
    @Test func theLoopsSayWhyTheyStopped() {
        let stores = AppStores.forTests()
        #expect(stores.loops.stopped == nil)
        stores.loops.read = .init(loops: [["id": "l1"]], stopped: Problem(["title": "接口人用不了，值班都停了", "owner": "user"]))
        #expect(stores.loops.stopped?.title == "接口人用不了，值班都停了" && stores.loops.loops.count == 1)
    }
}
