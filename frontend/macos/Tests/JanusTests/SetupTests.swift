import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// The limits of who works together and an Agent's check are the server's (`GET /api/setup`).
@MainActor
struct SetupTests {
    private func stores() -> AppStores { AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!)) }

    @Test func aPresetTakesItsLimitsFromTheServer() {
        let stores = self.stores()
        let s = stores.root
        s.setupLimits = ["clones": 8, "sharedContext": 8000]
        #expect(s.maxClones == 8 && s.sharedContextLimit == 8000)
        s.setupLimits = ["clones": 3]
        #expect(s.maxClones == 3, "the limit is the one served, not one the app keeps")
    }

    /// A new project and a temporary chat start with the one Agent the server names; a project's own is an
    /// Agent too, and saving it says so.
    @Test func workGoesToAnAgentByDefault() async {
        let s = AppStores.forTests(API(replay: SetupReply(["defaultWho": ["agent": "a"], "projects": [["id": "p", "who": ["agent": "b"]], ["id": "q", "who": .null]]]))).root
        await s.loadSetup()
        #expect(s.defaultAgent == "a" && s.projects.map(\.agent) == ["b", nil])
        #expect(s.project("p")?.body { _ in }["who"] == ["agent": "b"])
        let none = AppStores.forTests(API(replay: SetupReply(["defaultWho": .null]))).root
        await none.loadSetup()
        #expect(none.defaultAgent == nil, "no Agent can work yet")
    }

    /// Shared context that is over the limit already (put together from several teams) can be saved
    /// as it is or shorter, and no longer; the rule the server refuses by.
    @Test func sharedContextOverTheLimitMayOnlyShrink() {
        let s = self.stores().root
        s.setupLimits = ["sharedContext": 4]
        let project = Project(["id": "p", "sharedContext": "123456"])
        #expect(s.sharedContextLength("1234", of: project) == (false, true))
        #expect(s.sharedContextLength("12345\n", of: project) == (true, true))
        #expect(s.sharedContextLength("1234567", of: project) == (true, false))
        #expect(s.sharedContextLength("12345", of: nil) == (true, false))
    }

    /// A team with no lead is led by the first the server lists of those in it, and whoever leads
    /// already goes on. One who can lead no more stays, and it says who could instead.
    @Test func whoLeadsATeamIsTheServersOrder() {
        let s = self.stores().root
        s.leads = [.employee("pm"), .agent("a"), .agent("b")]
        let crew = Crew(lead: nil, seats: [Seat(who: .agent("b")), Seat(who: .agent("a")), Seat(who: .employee("dev"))])
        #expect(s.settled(crew).lead == .agent("a"))
        #expect(s.toggled(.employee("pm"), in: s.settled(crew)).lead == .agent("a"))
        #expect(s.settled(Crew(lead: nil, seats: [Seat(who: .employee("dev"))])).lead == nil)
        #expect(s.leadProblem(s.settled(crew)) == nil)
    }

    /// The team of a preset kept when its lead still could: nobody takes over unasked.
    @Test func aLeadWhoCanLeadNoMoreStaysUntilThePersonPicksAnother() {
        let s = self.stores().root
        s.agents = [["id": "gk", "name": "Grok", "kind": "grok"], ["id": "cx", "name": "Codex", "kind": "codex"], ["id": "pi", "name": "Pi", "kind": "pi"]]
        s.leads = [.agent("cx")]
        let gk = One.agent("gk"), cx = One.agent("cx"), pi = One.agent("pi")
        let kept = Crew(lead: gk, seats: [Seat(who: gk), Seat(who: cx, clones: 2)], preset: "duo")
        #expect(s.settled(kept) == kept)
        #expect(s.leadProblem(kept) == L.text("\("Grok") 不能当负责人，可以把 \("Codex") 设为负责人"))
        let more = s.toggled(pi, in: kept)
        #expect(more.lead == gk && more.has(pi), "someone joining changes nothing of who leads")
        #expect(s.leadProblem(s.toggled(cx, in: more)) == L.text("\("Grok") 不能当负责人，要加一位能当的，比如 \("Codex")"))
        s.leads = []
        #expect(s.leadProblem(kept) == L.text("\("Grok") 不能当负责人，要加一位能当的"))
        s.leads = [cx]
        #expect(s.toggled(gk, in: more).lead == cx, "they are out of it")
        // Alone, one leads nobody: whoever joins can.
        let alone = s.settled(Crew(lead: gk, seats: [Seat(who: gk)]))
        #expect(alone.lead == nil && s.toggled(cx, in: alone).lead == cx)
    }

    /// The editors' lines about an Agent's check are the server's: a link that starts a check, or
    /// a line that only says how things stand; none where the check has read what they stand for.
    @Test func anAgentsCheckLinesReadAsServed() {
        let failed = CheckHint(["text": "检查没通过，再查一次", "tone": "gray", "check": true])
        #expect(failed?.text == "检查没通过，再查一次" && failed?.check == true)
        let reading = CheckHint(["text": "正在检查 CX，读取它的权限模式…", "tone": "amber", "check": false])
        #expect(reading?.check == false && reading?.tone == .amber)
        #expect(CheckHint(.null) == nil, "the check read them: nothing to say")
    }
}

/// A server that answers `GET /api/setup` with one reply.
private final class SetupReply: ServedReplay {
    let setup: JSON
    init(_ setup: JSON) { self.setup = setup }
    func answer(_ path: String) -> JSON { path.hasPrefix("/api/setup") ? setup : [:] }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
