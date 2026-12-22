import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// What the global stream follows, read again when it opens, lags or ends: its notices sent
/// meanwhile are gone, so everything they would have read again is read here. The store plays a
/// recording that answers `{}` to every path, so what was read again shows as emptied.
@MainActor
struct StreamTests {
    private func stores() throws -> AppStores {
        let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": [:]]], "answers": [], "followUp": "f", "run": "r"]))
        return AppStores.forTests(API(replay: TourReplay(tape)))
    }

    @Test func readingAllCoversWhatTheNoticesWouldHaveRead() async throws {
        let stores = try stores()
        let s = stores.root
        let library = stores.library
        let memory = stores.memory
        library.library = ["resources": [["id": "old"]]]
        memory.memories["p1"] = ["memories": [["id": "m1"]]]
        memory.consolidationChanges["c1"] = ["changes": [["id": "m1"]]]
        s.employees = [Employee(["id": "e1"])]
        await s.readAll()
        #expect(library.library == [:], "the library shown")
        #expect(memory.memories["p1"] == [:], "a project memory shown")
        #expect(memory.consolidationChanges["c1"] == [:], "a consolidation's changes shown")
        #expect(s.employees.isEmpty, "the setup")
    }

    /// Who waits and who is at work in the sidebar follow from a record's events, so any news reads
    /// it again; the pages that list records of their own read again only when it changed, or the
    /// server told that a record's line did.
    @Test func anyNewsReadsTheSidebarAndThePagesFollowWhenItChanged() async throws {
        let s = try stores().root
        s.sidebar = SidebarView(["loose": [["id": "c1", "owner": "solo", "waiting": 1]]])
        await s.loadSidebar(told: false)
        #expect(s.sidebar.loose.isEmpty && s.listsReads == 1, "it changed")
        await s.loadSidebar(told: false)
        #expect(s.listsReads == 1, "it did not")
        await s.loadSidebar(told: true)
        #expect(s.listsReads == 2, "a record's line did")
    }

    /// The service unreachable is told by its kind, not by the words of its title.
    @Test func theServiceGoneIsKnownByItsKind() {
        #expect(Problem.of(APIError(status: 0, message: "refused")).kind == .unreachable)
        #expect(Problem.of(APIError(status: 500, message: "boom")).kind == .local)
        #expect(Problem(["title": "连不上 Janus 服务"])?.kind == .served, "the server's own words with the same title are not it")
    }
}
