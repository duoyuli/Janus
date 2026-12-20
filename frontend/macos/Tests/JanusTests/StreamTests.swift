import Foundation
import Testing
@testable import JanusBase
@testable import JanusKit
@testable import JanusWire

/// What the global stream follows, read again when it opens, lags or ends: its notices sent
/// meanwhile are gone, so everything they would have read again is read here. The store plays a
/// recording that answers `{}` to every path, so what was read again shows as emptied.
@MainActor
struct StreamTests {
    private func store() throws -> AppStore {
        let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": [:]]], "answers": [], "followUp": "f", "run": "r"]))
        return AppStore(api: API(replay: TourReplay(tape)), services: .forTests())
    }

    @Test func readingAllCoversWhatTheNoticesWouldHaveRead() async throws {
        let s = try store()
        s.library = ["resources": [["id": "old"]]]
        s.memories["t1"] = ["memories": [["id": "m1"]]]
        s.consolidationChanges["c1"] = ["changes": [["id": "m1"]]]
        s.phoneAccess = .loaded(["enabled": true])
        s.devices = [["id": "d1"]]
        s.employees = [Employee(["id": "e1"])]
        await s.readAll()
        #expect(s.library == [:], "the library shown")
        #expect(s.memories["t1"] == [:], "a team memory shown")
        #expect(s.consolidationChanges["c1"] == [:], "a consolidation's changes shown")
        #expect(s.devices.isEmpty && s.phoneAccess == .loaded([:]), "the paired devices shown")
        #expect(s.employees.isEmpty, "the setup")
    }

    /// The service unreachable is told by its kind, not by the words of its title.
    @Test func theServiceGoneIsKnownByItsKind() {
        #expect(Problem.of(APIError(status: 0, message: "refused")).kind == .unreachable)
        #expect(Problem.of(APIError(status: 500, message: "boom")).kind == .local)
        #expect(Problem(["title": "连不上 Janus 服务"])?.kind == .served, "the server's own words with the same title are not it")
    }
}
