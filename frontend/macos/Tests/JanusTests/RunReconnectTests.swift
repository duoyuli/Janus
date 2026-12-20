import Foundation
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// A run page whose service went away keeps trying until it answers: each failure in a row waits
/// longer, and the global stream opening again sends the waiting read at once. The store's API
/// points at a closed port, so every read fails.
@MainActor
struct RunReconnectTests {
    /// The stores made here, kept to the end of the tests as the app's lives as long as the app: a
    /// run holds its store `unowned`, and a read already on its way when a test ends still asks it
    /// whether the run is open (it crashed reading a store already gone).
    private static var kept: [AppStore] = []

    private func store() -> AppStore {
        let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
        let s = stores.root
        Self.kept.append(s)
        return s
    }

    @Test func theWaitDoublesUpToTheCap() {
        let b = Backoff(base: .seconds(2), cap: .seconds(30))
        #expect((1...6).map { b.delay(after: $0) } == [.seconds(2), .seconds(4), .seconds(8), .seconds(16), .seconds(30), .seconds(30)])
        #expect(b.delay(after: 0) == .seconds(2))
    }

    /// The first read fails and the next ones are tried on their own, not once and then never.
    @Test func aRunThatCannotBeReadIsTriedAgainAndAgain() async throws {
        let s = store()
        s.present(.run("r1"))
        // Closing the run stops its retries, which would otherwise go on through the other tests.
        defer { s.run?.close() }
        let run = try #require(s.run)
        run.backoff = Backoff(base: .milliseconds(10), cap: .milliseconds(20))
        // Waiting for the next try, not in the middle of one (a retry that sets out stops waiting).
        for _ in 0..<200 where run.failures < 3 || run.retrying == nil { try await Task.sleep(for: .milliseconds(10)) }
        #expect(run.failures >= 3, "the page keeps reading while the run is open")
        #expect(run.loadError != nil)
        #expect(run.retrying == .whole)
    }

    /// A run no longer open stops trying.
    @Test func aClosedRunStopsTrying() async throws {
        let s = store()
        s.present(.run("r1"))
        // Closing the run stops its retries, which would otherwise go on through the other tests.
        defer { s.run?.close() }
        let run = try #require(s.run)
        run.backoff = Backoff(base: .milliseconds(10), cap: .milliseconds(10))
        for _ in 0..<200 where run.failures < 1 { try await Task.sleep(for: .milliseconds(10)) }
        s.present(.run("r2"))
        let after = run.failures
        try await Task.sleep(for: .milliseconds(100))
        #expect(run.failures <= after + 1, "a retry already set out may fail once more, then none")
    }

    /// The service answering again does not wait out the backoff: the read goes at once.
    @Test func theServiceBackReadsAtOnce() async throws {
        let s = store()
        s.present(.run("r1"))
        // Closing the run stops its retries, which would otherwise go on through the other tests.
        defer { s.run?.close() }
        let run = try #require(s.run)
        run.backoff = Backoff(base: .seconds(60), cap: .seconds(60))
        for _ in 0..<200 where run.failures < 1 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(run.retrying == .whole)
        run.serviceBack()
        #expect(run.failures == 0 && run.retrying == nil)
        for _ in 0..<200 where run.failures < 1 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(run.failures == 1, "read at once, not a minute later")
    }
}
