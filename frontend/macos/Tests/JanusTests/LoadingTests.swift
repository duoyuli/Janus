import Foundation
@testable import JanusBase
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import Testing

/// Reading for a page and changing things on the server (`State/Loading.swift`). The store's API
/// points at a closed port, so every request fails as the service gone does.
@MainActor
struct LoadingTests {
    private func stores() -> AppStores { AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!)) }

    /// A refresh that fails keeps what was read and says so, with 「重试」, instead of nothing.
    @Test func aFailedRefreshKeepsWhatWasReadAndSaysSo() async throws {
        let stores = self.stores()
        let s = stores.root
        let loops = stores.loops
        loops.read = .init(loops: [["id": "l1"]])
        await loops.loadLoops()
        #expect(loops.loops == [["id": "l1"]])
        let p = try #require(s.problems.last)
        #expect(p.context == L.text("读取值班失败") && p.kind == .unreachable)
        #expect(s.raised[p.id]?.retry != nil)
    }

    /// Whether Loops work hangs on 项目主控 and its Agent, so a change of either reads them again.
    @Test(arguments: [StreamNotice.employees, .agent("codex")])
    func loopsAreReadAgainWithTheProjectHub(notice: StreamNotice) async throws {
        let stores = self.stores()
        await stores.loops.heard([.presets])
        #expect(stores.root.problems.isEmpty)
        await stores.loops.heard([notice])
        #expect(try #require(stores.root.problems.last).context == L.text("读取值班失败"))
    }

    /// The lists' reads that fail together show as one card, not one per list.
    @Test func theListsFailAsOne() async {
        let stores = self.stores()
        let s = stores.root
        await s.loadRuns()
        #expect(s.problems.count == 1)
    }

    /// The steward's page that could not be read says why with 「重试」 instead of spinning, and the
    /// global stream reads it again (it was asked for); one read before keeps showing when a later
    /// read fails, which says so as a card.
    @Test func theStewardNotReadSaysWhyAndIsReadAgain() async throws {
        let stores = self.stores()
        let s = stores.root
        let steward = stores.steward
        #expect(!steward.read.asked)
        await steward.loadSteward()
        let p = try #require(steward.read.problem)
        #expect(p.context == L.text("读取管家失败") && steward.read.asked && s.problems.isEmpty)
        steward.read = .loaded(["name": "Janus"])
        await steward.loadSteward()
        #expect(steward.view?["name"] == "Janus")
        #expect(s.problems.last?.context == L.text("读取管家失败"))
    }

    /// The setup page holds the steward's pages back until it has a model and consent.
    @Test func theSetupHoldsThePagesUntilConsent() {
        #expect(StewardSetupStage.of(["setup": ["step": "model"]])?.holdsPages == true)
        #expect(StewardSetupStage.of(["setup": ["step": "consent"]])?.holdsPages == true)
        #expect(StewardSetupStage.of(["setup": ["step": "sources"]])?.holdsPages == false)
        #expect(StewardSetupStage.of(["setup": ["step": nil]]) == nil)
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

    /// An answer goes in unless a read started after it has put its own in: the older answer
    /// arriving last is dropped, but a newer read that never answers (cancelled, failed) leaves the
    /// older one to go in. Reads of other things do not count.
    @Test func anOlderAnswerGoesInUnlessANewerOneIsIn() {
        var order = ReadOrder()
        let older = order.begin("setup")
        let newer = order.begin("setup")
        let other = order.begin("loops")
        let newerIn = order.land("setup", newer)
        let olderIn = order.land("setup", older)
        let otherIn = order.land("loops", other)
        #expect(newerIn && !olderIn && order.superseded("setup", older) && otherIn)

        let first = order.begin("steward")
        _ = order.begin("steward")  // cancelled: never answers
        #expect(!order.superseded("steward", first))
        let firstIn = order.land("steward", first)
        #expect(firstIn)
    }

    /// What agents see of the person's home, when it could not be read, says so on its page.
    @Test func hostEnvNotReadSaysWhy() async {
        let hostEnv = stores().hostEnv
        await hostEnv.loadHostEnv()
        #expect(hostEnv.hostEnv.problem?.context == L.text("读取本机环境失败") && hostEnv.hostEnv.asked)
    }

    /// A change refused says so under its context, and what shows it is read again either way.
    @Test func aRefusedChangeSaysSoAndReadsAgain() async {
        let stores = self.stores()
        let s = stores.root
        var reread = 0
        let r = await s.mutate(.post, "/api/steward/organize", failed: "没开始归纳") { reread += 1 }
        #expect(r == nil && reread == 1)
        #expect(s.problems.last?.context == "没开始归纳")
    }

    /// Each method goes out as itself; a delete sends no body.
    @Test func aChangeGoesOutWithItsMethod() async throws {
        let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": [:]]], "answers": [], "followUp": "f", "run": "r"]))
        let replay = TourReplay(tape)
        let stores = AppStores.forTests(API(replay: replay))
        let s = stores.root
        var wrote: [String] = []
        replay.onWrite { m, p, b in wrote.append("\(m) \(p) \(b == [:] ? "" : "body")") }
        await s.mutate(.put, "/api/a", ["x": 1])
        await s.mutate(.delete, "/api/b", ["x": 1])
        await s.mutate(.post, "/api/c")
        for _ in 0..<50 where wrote.count < 3 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(wrote == ["PUT /api/a body", "DELETE /api/b ", "POST /api/c "])
    }
}
