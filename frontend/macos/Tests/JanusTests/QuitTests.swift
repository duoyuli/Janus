import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// Quitting asks the server what is at work now, not the lists, which may lag: a list row still
/// marked at work does not hold quitting up once the server says nothing is.
@MainActor @Test func quittingAsksTheServerNotTheLists() async throws {
    let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": [:]]], "answers": [], "followUp": "f", "run": "r"]))
    let stores = AppStores.forTests(API(replay: TourReplay(tape)))
    let s = stores.root
    s.sidebar = SidebarView(["byState": [["key": "working", "records": [["id": "c1", "owner": "solo", "atWork": true]]]]])
    #expect(s.working.count == 1)
    var asked = false
    #expect(await s.mayQuit { asked = true; return false })
    #expect(!asked)
}

/// A server that does not answer may still have work going: the person is asked, and their answer
/// stands.
@MainActor @Test func quittingWithoutAnAnswerAsksThePerson() async {
    let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
    let s = stores.root
    var asked = 0
    #expect(await !s.mayQuit { asked += 1; return false })
    #expect(await s.mayQuit { asked += 1; return true })
    #expect(asked == 2)
}

/// The steward answering or looking over what came in holds an update off until it is done; quitting
/// does not ask about it.
@MainActor @Test func anUpdateWaitsForTheStewardAndQuittingDoesNot() async throws {
    func stores(_ meta: JSON) throws -> AppStore {
        let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": ["/api/meta": 0]]],
                                          "answers": [meta], "followUp": "f", "run": "r"]))
        return AppStores.forTests(API(replay: TourReplay(tape))).root
    }
    let steward = try stores(["atWork": [], "stewardAtWork": true])
    #expect(await steward.busyForUpdate())
    #expect(await steward.mayQuit { false })
    #expect(try await stores(["atWork": ["r1"], "stewardAtWork": false]).busyForUpdate())
    #expect(try await !stores(["atWork": [], "stewardAtWork": false]).busyForUpdate())
}
