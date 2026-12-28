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
    func answer(_ path: String) -> JSON {
        guard let url = URLComponents(string: path), url.path == "/api/steward/sessions" else { return [:] }
        let words = url.queryItems?.first { $0.name == "words" }?.value ?? ""
        let login: JSON = ["n": 1, "title": "登录一直 401", "sub": "shop"], picture: JSON = ["n": 2, "title": "换一张图", "sub": "shop"]
        return ["rows": words.isEmpty ? [login, picture] : words == "登录 & 401" ? [login] : [], "next": nil, "empty": nil]
    }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
