import AppKit
import JanusBase
import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import SwiftUI
import Testing

/// Folders just added stay marked for their own moment: a second add does not clear the first's
/// marks early, and the first's time running out does not clear a folder added again since.
@MainActor @Test func twoAddsKeepTheirOwnFreshMarks() async throws {
    let p = StewardPanels()
    p.freshFor = .milliseconds(200)
    p.markFresh(["/a"])
    try await Task.sleep(for: .milliseconds(120))
    p.markFresh(["/b", "/a"])
    #expect(Set(p.freshFolders.keys) == ["/a", "/b"])
    try await Task.sleep(for: .milliseconds(120))
    #expect(Set(p.freshFolders.keys) == ["/a", "/b"], "the first add's time is up, but /a was added again since")
    try await Task.sleep(for: .milliseconds(400))
    #expect(p.freshFolders.isEmpty)
}

/// Kinds of wiki pages fold for good on this Mac, the journal from the start. The page open beside the list
/// is always in it: alone under a folded kind, after the first few when it is among the rest.
@MainActor @Test func theWikiListFoldsAndKeepsThePageOpen() {
    let steward = AppStores.forTests().steward
    #expect(steward.wikiFolded == ["journal"])
    steward.foldWiki("journal")
    steward.foldWiki("person")
    #expect(AppStores.forTests(relaunched: true).steward.wikiFolded == ["person"], "kept for the next launch")

    let page = { (name: String) -> JSON in ["name": JSON("人/" + name), "title": JSON(name)] }
    let group: JSON = ["kind": "person", "top": [page("甲"), page("乙")], "rest": [page("丙"), page("丁")]]
    let listed = { (folded: Bool, whole: Bool) in
        StewardWiki.listed(group, folded: folded, whole: whole, open: steward.shows).map { $0["title"].str }
    }
    #expect(listed(true, true) == [] && listed(false, false) == ["甲", "乙"] && listed(false, true) == ["甲", "乙", "丙", "丁"])
    steward.stewardWikiName = "人/丁"
    #expect(listed(true, false) == ["丁"] && listed(false, false) == ["甲", "乙", "丁"] && listed(false, true) == ["甲", "乙", "丙", "丁"])
    // Asked for by its title alone, as a link writes it: the server says which page it is.
    steward.stewardWikiName = "乙"
    steward.stewardWikiPage = page("乙")
    #expect(listed(true, false) == ["乙"] && listed(false, false) == ["甲", "乙"])
}

/// A page past the first five that is open is listed already: 「还有 N 个」 does not count it, and with no
/// other there is nothing to ask for.
@MainActor @Test(arguments: [(5, nil, 0), (6, nil, 1), (6, 6, 0), (7, 7, 1), (7, 1, 2)] as [(Int, Int?, Int)])
func whatIsLeftDoesNotCountThePageThatIsOpen(pages: Int, open: Int?, left: Int) {
    let rows = { (of: Range<Int>) in JSON.array(of.map { ["name": JSON("人/\($0)"), "title": JSON("\($0)")] }) }
    let group: JSON = ["kind": "person", "top": rows(1..<6), "rest": rows(6..<pages + 1)]
    let shows = { (p: JSON) in p["name"].str == open.map { "人/\($0)" } }
    let listed = { (whole: Bool) in StewardWiki.listed(group, folded: false, whole: whole, open: shows).count }
    #expect(StewardWiki.left(group, open: shows) == left && listed(true) - listed(false) == left)
}

/// In a narrow window the steward's page starts without the panel that would cover the conversation,
/// unless a tab was opened before it was there: the first tab, which it starts on, counts as well.
@MainActor @Test func theStewardsPanelStaysWhereItWasPut() {
    func store() -> AppStore { AppStore(api: API(base: URL(string: "http://127.0.0.1:9")!), services: .forTests()) }
    let fresh = store()
    fresh.placeSteward(narrow: true)
    #expect(fresh.stewardTab == nil)
    fresh.stewardTab = .today
    fresh.placeSteward(narrow: true)
    #expect(fresh.stewardTab == .today, "opened after")

    let taken = store()
    taken.stewardTab = .today
    taken.placeSteward(narrow: true)
    #expect(taken.stewardTab == .today, "taken there before the page was laid out")

    let wide = store()
    wide.placeSteward(narrow: false)
    wide.placeSteward(narrow: true)
    #expect(wide.stewardTab == .today, "a window made narrow later")
}

/// Every tab of the steward's panel is in sight where they do not fit on one row: the rest go on another.
@MainActor @Test func theStewardsTabsAreAllInSight() async throws {
    var row: CGFloat = 0
    func height(_ width: CGFloat) async throws -> CGFloat {
        let host = NSHostingView(rootView: StewardTabs(tab: .today) { _ in } needs: { row = $0 }.frame(width: width).fixedSize(horizontal: false, vertical: true))
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: .milliseconds(100))
        return host.fittingSize.height
    }
    let one = try await height(2000)
    try #require(row > 0 && one > 0)
    #expect(try await height(row) == one, "they fit on one row")
    #expect(try await height(row - 1) > 2 * one, "the last goes on a second row")
}

/// 「重新连接」 opens the ways to connect where there is a choice or something to fill in, and begins at once with
/// one way that asks for nothing.
@MainActor @Test(arguments: [(1, 0, false), (1, 1, true), (2, 0, true)]) func connectingAgainLetsThemChooseHow(ways: Int, inputs: Int, opens: Bool) async {
    let server = KeptServer()
    let steward = AppStores.forTests(API(replay: server)).steward
    let way = { (n: Int) -> JSON in ["id": JSON("way-\(n)"), "inputs": .array((0..<inputs).map { ["key": JSON("k\($0)")] })] }
    await steward.connectChannelAgain(["id": "feishu", "ways": .array((0..<ways).map(way))])
    #expect(steward.stewardPanels.channelOpen == (opens ? ["feishu"] : []))
    #expect(server.asked == (opens ? [] : ["/api/steward/channels/feishu/connect"]))
}

/// The sessions kept are asked for by what the person looks for, and by how many are shown.
@MainActor @Test func keptSessionsAreFoundByWords() async {
    let server = KeptServer()
    let steward = AppStores.forTests(API(replay: server)).steward
    await steward.loadKeptSessions()
    #expect(steward.keptSessions.value?["rows"].array.count == 2)
    steward.stewardPanels.keptWords = "登录 & 401"
    await steward.loadKeptSessions(most: 60)
    #expect(steward.keptSessions.value?["rows"].array.map { $0["title"].str } == ["登录一直 401"])
}

/// Two sessions kept, one of them about signing in.
private final class KeptServer: ServedReplay {
    /// What was asked of it that changes something.
    nonisolated(unsafe) private(set) var asked: [String] = []

    func answer(_ path: String) -> JSON {
        guard let url = URLComponents(string: path), url.path == "/api/steward/sessions" else { return [:] }
        let words = url.queryItems?.first { $0.name == "words" }?.value ?? ""
        let login: JSON = ["n": 1, "title": "登录一直 401", "sub": "shop"], picture: JSON = ["n": 2, "title": "换一张图", "sub": "shop"]
        return ["rows": words.isEmpty ? [login, picture] : words == "登录 & 401" ? [login] : [], "next": nil, "empty": nil]
    }
    func wrote(_ method: String, _ path: String, _ body: JSON) { asked.append(path) }
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
