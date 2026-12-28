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
    #expect(await s.mayQuit { _ in asked = true; return false })
    #expect(!asked)
}

/// A server that does not answer may still have work going: the person is asked, and their answer
/// stands.
@MainActor @Test func quittingWithoutAnAnswerAsksThePerson() async {
    let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
    let s = stores.root
    var asked = 0
    #expect(await !s.mayQuit { words in asked += 1; return words != L.text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。") })
    #expect(await s.mayQuit { _ in asked += 1; return true })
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
    #expect(await steward.mayQuit { _ in false })
    // So does a consolidation Janus started on its own: the server names nothing to ask about.
    let own = try stores(["atWork": ["c1"], "stewardAtWork": false, "quitCutsOff": nil])
    #expect(await own.busyForUpdate())
    #expect(await own.mayQuit { _ in false })
    #expect(try await stores(["atWork": ["r1"], "stewardAtWork": false]).busyForUpdate())
    #expect(try await !stores(["atWork": [], "stewardAtWork": false]).busyForUpdate())
}

/// Quitting asks with the words for what it cuts off: work, or only the consolidation the person
/// started, which nothing goes on with when Janus is next opened.
@MainActor @Test func quittingSaysWhatItCutsOff() async throws {
    for (cutsOff, said) in [("work", L.text("还有任务或对话在跑。退出会中断它们；下次打开 Janus 时，任务自动接着做。")),
                            ("consolidation", L.text("你开始的项目记忆整理还没完成。退出会中断它，没整理的留给下一次。"))] {
        let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": ["/api/meta": 0]]],
                                          "answers": [["atWork": ["r1"], "quitCutsOff": JSON(cutsOff)]], "followUp": "f", "run": "r"]))
        let s = AppStores.forTests(API(replay: TourReplay(tape))).root
        var asked: [String] = []
        #expect(await !s.mayQuit { asked.append($0); return false })
        #expect(asked == [said])
        #expect(await s.mayQuit { _ in true })
    }
}
