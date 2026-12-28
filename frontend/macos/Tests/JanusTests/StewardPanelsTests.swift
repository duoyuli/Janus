import Foundation
@testable import JanusWire
@testable import JanusState
@testable import JanusSteward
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
