import JanusBase
import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import Testing

/// The briefs page: what of its list shows, and what happens to it when that goes.
@MainActor struct StewardBriefsTests {
    private let server = BriefsServer()
    private func steward() -> StewardStore { AppStores.forTests(API(replay: server)).steward }

    /// The daily brief is what it starts on; a row opens what it stands for, at its latest.
    @Test func aRowOpensWhatItStandsFor() async {
        let steward = steward()
        await steward.loadSteward()
        #expect(steward.stewardPanels.brief == .daily && steward.view?["briefRows"].array.map(BriefPick.init(row:)) == [.daily, .item(5), .item(3)])
        await steward.openRoutine(3, draft: "older")
        #expect(steward.root.stewardTab == .briefs && steward.drafts(of: 3).value?["draft"]["id"].str == "older")
        await steward.openBrief(.item(3))
        #expect(steward.drafts(of: 3).value?["draft"]["id"].str == "latest")
        #expect(steward.drafts(of: 4).value == nil, "what one wrote is never shown as another's")
        await steward.openBrief(.daily)
        #expect(steward.stewardPanels.brief == .daily)
    }

    /// A change agreed to goes on to what it changed; a routine that is gone, to the daily brief.
    @Test func whatIsGoneGivesWay() async {
        let steward = steward()
        await steward.loadSteward()
        await steward.openBrief(.item(5))
        server.rows = [3]
        await steward.loadSteward()
        #expect(steward.stewardPanels.brief == .item(3))
        #expect(steward.drafts(of: 3).value?["draft"]["id"].str == "latest")
        server.rows = []
        await steward.loadSteward()
        #expect(steward.stewardPanels.brief == .daily)
    }

    /// Written now, the new one shows, though an earlier one was picked.
    @Test func whatIsWrittenNowShows() async {
        let steward = steward()
        await steward.loadSteward()
        await steward.openRoutine(3, draft: "older")
        await steward.actOnRoutine(3, .run)
        #expect(steward.drafts(of: 3).value?["draft"]["id"].str == "latest")
        await steward.openRoutine(3, draft: "older")
        await steward.actOnRoutine(3, .pause)
        #expect(steward.drafts(of: 3).value?["draft"]["id"].str == "older", "only writing one leaves the one picked")
    }

    /// New until the person has it before them: not behind another app, under the settings or on another page.
    @Test func onlyWhatIsLookedAtIsSeen() async {
        let steward = steward()
        server.fresh = true
        await steward.loadSteward()
        steward.root.open(.steward)
        await steward.openBrief(.item(3))
        await steward.seeBrief(front: false)
        steward.root.showingSettings = true
        await steward.seeBrief(front: true)
        steward.root.showingSettings = false
        steward.root.stewardTab = .wiki
        await steward.seeBrief(front: true)
        #expect(server.seen.isEmpty)
        steward.root.stewardTab = .briefs
        await steward.seeBrief(front: true)
        await steward.seeBrief(front: true)
        #expect(server.seen == ["/api/steward/briefs/latest/seen"])
    }

    /// Asking for another takes the keyboard to the conversation beside it; over the conversation the page
    /// stays, with a way there.
    @Test func anotherIsAskedForInTheConversation() {
        let steward = steward()
        steward.addBrief(over: true)
        #expect(steward.stewardPanels.brief == .add && steward.stewardPanels.writes == 0)
        steward.addBrief(over: false)
        #expect(steward.stewardPanels.writes == 1 && steward.stewardDraft.isEmpty)
    }

    /// Turned off, the daily brief keeps its time: only what changed is sent.
    @Test func turningItOffSaysNothingOfItsTime() async {
        let steward = steward()
        await steward.setStewardBrief(on: false)
        await steward.setStewardBrief(at: "07:45", to: ["briefWechat": true])
        #expect(server.wrote == [["briefOn": false], ["briefAt": "07:45", "briefWechat": true]])
    }
}

/// A daily brief, a proposal to change routine 3, and routine 3, those of `rows`.
private final class BriefsServer: ServedReplay, @unchecked Sendable {
    var rows = [5, 3]
    /// Whether routine 3 wrote something not looked at.
    var fresh = false
    private(set) var wrote: [JSON] = []
    private(set) var seen: [String] = []

    func answer(_ path: String) -> JSON {
        if path.hasPrefix("/api/steward/routines/3/drafts") {
            return ["days": [["id": "latest"], ["id": "older"]], "draft": ["id": path.hasSuffix("draft=older") ? "older" : "latest"]]
        }
        guard path.hasPrefix("/api/steward") else { return [:] }
        let list: [JSON] = [["kind": "daily", "n": nil]] + rows.map { ["kind": $0 == 5 ? "proposal" : "routine", "n": JSON($0), "fresh": .bool($0 == 3 && fresh)] }
        return ["briefRows": .array(list), "routines": ["list": rows.contains(3) ? [["n": 3]] : [], "proposals": rows.contains(5) ? [["n": 5, "replaces": 3]] : []]]
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {
        if path == "/api/steward/settings" { wrote.append(body) }
        if path.hasSuffix("/seen") { seen.append(path) }
    }

    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
