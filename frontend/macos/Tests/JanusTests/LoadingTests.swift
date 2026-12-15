import Foundation
import Testing
@testable import Janus

/// Reading for a page and changing things on the server (`Core/Loading.swift`). The store's API
/// points at a closed port, so every request fails as the service gone does.
@MainActor
struct LoadingTests {
    private func store() -> AppStore { AppStore(api: API(base: URL(string: "http://127.0.0.1:9")!)) }

    /// A refresh that fails keeps what was read and says so, with 「重试」, instead of nothing.
    @Test func aFailedRefreshKeepsWhatWasReadAndSaysSo() async throws {
        let s = store()
        s.loops = [["id": "l1"]]
        await s.loadLoops()
        #expect(s.loops == [["id": "l1"]])
        let p = try #require(s.problems.last)
        #expect(p.context == L.text("读取值班失败") && p.kind == .unreachable)
        #expect(s.problemRetries[p.id] != nil)
    }

    /// The lists' reads that fail together show as one card, not one per list.
    @Test func theListsFailAsOne() async {
        let s = store()
        await s.loadRuns()
        #expect(s.problems.count == 1)
    }

    /// The steward's page that could not be read says why with 「重试」 instead of spinning, and the
    /// global stream reads it again (it was asked for); one read before keeps showing when a later
    /// read fails, which says so as a card.
    @Test func theStewardNotReadSaysWhyAndIsReadAgain() async throws {
        let s = store()
        #expect(!s.stewardRead.asked)
        await s.loadSteward()
        let p = try #require(s.stewardRead.problem)
        #expect(p.context == L.text("读取管家失败") && s.stewardRead.asked && s.problems.isEmpty)
        s.stewardRead = .loaded(["name": "Janus"])
        await s.loadSteward()
        #expect(s.steward?["name"] == "Janus")
        #expect(s.problems.last?.context == L.text("读取管家失败"))
    }

    /// The setup page holds the steward's pages back until it has a model and consent.
    @Test func theSetupHoldsThePagesUntilConsent() {
        #expect(StewardSetupStep.of(["setup": ["step": "model"]])?.holdsPages == true)
        #expect(StewardSetupStep.of(["setup": ["step": "consent"]])?.holdsPages == true)
        #expect(StewardSetupStep.of(["setup": ["step": "sources"]])?.holdsPages == false)
        #expect(StewardSetupStep.of(["setup": ["step": nil]]) == nil)
    }

    /// A page's own read is read or failed under its context in one value; a read cut short
    /// answers nothing, so it cannot overwrite a newer one.
    @Test func aPagesReadIsOneValue() async {
        let read = await Loadable.read("读取用量失败") { 3 }
        #expect(read?.value == 3)
        let failed = await Loadable<Int>.read("读取用量失败") { throw APIError(status: 500, message: "boom") }
        #expect(failed?.problem?.context == "读取用量失败" && failed?.value == nil)
        let cut = Task { @MainActor in
            withUnsafeCurrentTask { $0?.cancel() }
            return await Loadable<Int>.read("x") { throw CancellationError() }
        }
        #expect(await cut.value == nil)
    }

    /// Phone access that could not be read says so on its page and is read again by the stream;
    /// the switch's own failure is a card.
    @Test func phoneAccessNotReadSaysWhy() async {
        let s = store()
        await s.loadDevices()
        #expect(s.phoneAccess.problem?.context == L.text("读取手机访问失败") && s.phoneAccess.asked)
        await s.setPhoneAccess(true)
        #expect(s.problems.contains { $0.context == L.text("切换手机访问失败") })
    }
}
