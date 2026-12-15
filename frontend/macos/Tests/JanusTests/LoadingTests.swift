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
}
