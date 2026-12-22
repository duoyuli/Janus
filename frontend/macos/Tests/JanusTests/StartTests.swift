import Foundation
@testable import JanusBase
@testable import JanusProjects
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// The start page's store: where it starts, who does it and why it cannot start yet
/// (docs/architecture/20261206-macos_screens.md#screens_start). Its API points at a closed port, so
/// what does go out fails at once.
@MainActor
struct StartTests {
    private func stores() -> AppStores {
        let stores = AppStores.forTests()
        let s = stores.root
        s.agents = [["id": "a", "name": "Claude Code"], ["id": "b", "name": "Codex"]]
        s.presets = [Preset(["id": "dev", "name": "研发", "lead": ["agent": "a"], "seats": [["agent": "a"], ["agent": "b"]]])]
        s.projects = [Project(["id": "p1", "name": "站点", "path": "/p1", "who": ["preset": "dev"]]),
                      Project(["id": "p2", "name": "账本", "path": "/p2", "who": ["agent": "b"]])]
        return stores
    }

    /// Who it goes to follows the project until someone is picked, and the pick is for this once.
    @Test func whoDoesItFollowsTheProject() {
        let start = self.stores().start
        start.enter(.project("p1"))
        #expect(start.who == .preset("dev") && start.team != nil)
        start.pick(.one(.agent("a")))
        #expect(start.who == .one(.agent("a")) && start.team == nil)
        start.enter(.project("p2"))
        #expect(start.who == .one(.agent("b")), "another project: its own again")
    }

    /// A temporary chat is with one person: a team picked before does not come along.
    @Test func aLooseChatIsWithOnePerson() {
        // The last chat is remembered between launches, and so between runs of these tests.
        UserDefaults.janus.removeObject(forKey: "janus.lastChat")
        let stores = self.stores()
        let start = stores.start
        start.enter(.loose)
        #expect(start.project == nil && start.who == nil && start.body == [:], "the server says why no one can")
        stores.root.temporaryWho = .agent("a")
        #expect(start.who == .one(.agent("a")), "whom the server says")
        start.pick(.preset("dev"))
        #expect(start.who?.one != nil)
        start.pick(.one(.agent("b")))
        #expect(start.body["who"] == ["agent": "b"] && start.body["project"] == .null)
    }

    @Test func itSaysWhyItCannotStart() {
        let start = self.stores().start
        start.enter(.project("p1"))
        #expect(start.hindrance == L.text("先写下想做的事"))
        start.text = "加个除法"
        #expect(start.hindrance == nil)
        start.pick(Crew(["seats": [["agent": "a"], ["agent": "b"]]]))
        #expect(start.hindrance == L.text("队伍里要有一位能当负责人的"))
    }

    /// Nothing written is lost when the start did not go through.
    @Test func whatWasWrittenStaysWhenItDoesNotStart() async {
        let stores = self.stores()
        let start = stores.start
        start.enter(.project("p2"))
        start.text = "加个除法"
        await start.start()
        #expect(start.text == "加个除法" && !start.starting && !stores.root.problems.isEmpty)
    }
}
