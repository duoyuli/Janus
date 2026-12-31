import AppKit
import JanusBase
import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import SwiftUI
import Testing

/// Follow-ups picked to ignore or delete together.
struct FollowUpPicksTests {
    private let page = ["a", "b", "c", "d", "e"]

    @Test func aClickTurnsOneAndShiftPicksARun() {
        var p = FollowUpPicks()
        p.turn("b", range: false, in: page)
        p.turn("d", range: true, in: page)
        #expect(p.ids == ["b", "c", "d"])
        p.turn("c", range: false, in: page)
        #expect(p.ids == ["b", "d"], "a click takes one out again")
        p.turn("a", range: true, in: page)
        #expect(p.ids == ["a", "b", "c", "d"], "upwards from the last one clicked, leaving out nothing")
    }

    @Test func shiftWithNowhereToStartFromPicksOne() {
        var p = FollowUpPicks()
        p.turn("d", range: true, in: page)
        #expect(p.ids == ["d"])
        p.keep(["a", "b", "c"])
        #expect(p.ids.isEmpty)
        p.turn("c", range: true, in: ["a", "b", "c"])
        #expect(p.ids == ["c"], "where it started is gone from the page")
    }

    @Test func aPartIsPickedWholeAndLeftWhole() {
        var p = FollowUpPicks()
        p.turn("d", range: false, in: page)
        p.turnAll(["a", "b"])
        #expect(p.ids == ["a", "b", "d"] && p.all(of: ["a", "b"]) && !p.all(of: page) && !p.all(of: []))
        p.turnAll(["a", "b"])
        #expect(p.ids == ["d"], "what is picked elsewhere stays")
        p.turnAll(["c", "d"])
        #expect(p.ids == ["c", "d"], "picked in part, it is picked whole first")
        p.pick(page)
        #expect(p.ids == Set(page))
    }

    /// Read again on the server's news, what is still there stays picked and what is gone does not.
    @MainActor @Test func whatIsStillThereStaysPicked() async {
        let server = FollowUpServer(open: ["a", "b", "c"], settled: ["d"])
        let steward = AppStores.forTests(API(replay: server)).steward
        await steward.loadSteward()
        steward.stewardPanels.picking = FollowUpPicks()
        for id in ["a", "b", "d"] { steward.turnFollowUp(id, range: false) }
        server.show(open: ["b", "c", "x"], settled: ["d", "a"])
        await steward.loadSteward()
        #expect(steward.pickedFollowUps.map(\.["id"].str) == ["b", "d", "a"], "settled meanwhile, still there")
        server.show(open: ["c"], settled: ["d"])
        await steward.loadSteward()
        #expect(steward.stewardPanels.picking?.ids == ["d"])
        server.show(open: [], settled: [])
        await steward.loadSteward()
        #expect(steward.stewardPanels.picking == nil, "nothing left to pick")
    }

    /// One request carries them all, each as the person saw it, and picking is over.
    @MainActor @Test func whatIsPickedGoesInOneRequest() async throws {
        let server = FollowUpServer(open: ["a", "b"], settled: ["d"])
        let steward = AppStores.forTests(API(replay: server)).steward
        await steward.loadSteward()
        steward.stewardPanels.picking = FollowUpPicks()
        steward.pickAllFollowUps()
        await steward.settlePicked(as: .deleted)
        #expect(steward.stewardPanels.picking == nil)
        let sent = try #require(server.sent.first)
        #expect(server.sent.count == 1 && sent.path == "POST /api/steward/follow-ups/settle")
        #expect(sent.body == ["to": "deleted", "followUps": [["id": "a", "state": "open"], ["id": "b", "state": "open"], ["id": "d", "state": "done"]]])
    }

    /// The server did not take it: what was picked still is, to try again.
    @MainActor @Test func aRefusedBatchStaysPicked() async {
        let steward = AppStores.forTests().steward
        steward.read = .loaded(FollowUpServer(open: ["a", "b"], settled: []).answer("/api/steward"))
        steward.stewardPanels.picking = FollowUpPicks()
        steward.turnFollowUp("b", range: false)
        await steward.settlePicked(as: .dismissed)
        #expect(steward.stewardPanels.picking?.ids == ["b"])
        #expect(steward.root.toast == nil && steward.root.problems.first?.context == L.text("没忽略成"))
    }

    /// 「撤销」 is the notice's own: gone with it, not left for the next one, and done once.
    @MainActor @Test func aNoticeTakesBackOnlyWhatItSays() async {
        let s = AppStores.forTests().root
        var undone: [String] = []
        s.show("删除了 2 条") { undone.append("first") }
        s.show("删除了 2 条") { undone.append("second") }
        #expect(s.toastUndoes)
        await s.undoToast()
        await s.undoToast()
        #expect(undone == ["second"] && s.toast == nil)
        s.show("删除了 1 条") { undone.append("third") }
        s.show("已复制")
        #expect(!s.toastUndoes)
        await s.undoToast()
        #expect(undone == ["second"])
    }
}

extension RealWindow {
    /// While some are picked, a row turns wherever it is clicked, and 「做完了」 is not there to be clicked by mistake.
    @MainActor @Test func aRowIsPickedWhereverItIsClicked() async throws {
        let server = FollowUpServer(open: ["a"], settled: [])
        let stores = AppStores.forTests(API(replay: server))
        await stores.steward.loadSteward()
        let view = stores.steward.view?["followUps"] ?? .null
        let page = Clicked(StewardFollowUps(store: stores.root, steward: stores.steward, followUps: view), width: 500)
        defer { page.window.close() }
        await page.settle()
        stores.steward.stewardPanels.picking = FollowUpPicks()
        await page.settle()
        // Under the heading: the box, the words, the room beside them.
        for (n, x) in [17.0, 60, 450].enumerated() {
            try page.click(x, 52)
            await page.settle()
            #expect(stores.steward.stewardPanels.picking?.ids == (n.isMultiple(of: 2) ? ["a"] : []), "at \(x)")
        }
        #expect(server.sent.isEmpty, "nothing was marked done")
    }
}

/// A steward with follow-ups `open` and `settled`, by id; what was sent to it is kept.
private final class FollowUpServer: ServedReplay, @unchecked Sendable {
    private let lock = NSLock()
    private var shown: (open: [String], settled: [String])
    private var asked: [(path: String, body: JSON)] = []

    init(open: [String], settled: [String]) { shown = (open, settled) }

    func show(open: [String], settled: [String]) { lock.withLock { shown = (open, settled) } }
    var sent: [(path: String, body: JSON)] { lock.withLock { asked } }

    func answer(_ path: String) -> JSON {
        let (open, settled) = lock.withLock { shown }
        let rows = { (ids: [String], state: String) in JSON.array(ids.map { ["id": JSON($0), "text": JSON("跟进 \($0)"), "state": JSON(state)] }) }
        return ["followUps": ["open": rows(open, "open"), "settled": rows(settled, "done")]]
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) { lock.withLock { asked.append(("\(method) \(path)", body)) } }
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
