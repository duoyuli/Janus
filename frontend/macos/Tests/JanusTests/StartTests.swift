import Foundation
@testable import JanusBase
@testable import JanusProjects
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// The start page's store: where it starts, who does it and why it cannot start yet. Its API points
/// at a closed port, so what does go out fails at once.
@MainActor
struct StartTests {
    private func stores() -> AppStores {
        let stores = AppStores.forTests()
        let s = stores.root
        s.agents = [["id": "a", "name": "Claude Code"], ["id": "b", "name": "Codex"]]
        s.presets = [Preset(["id": "dev", "name": "研发", "lead": ["agent": "a"], "seats": [["agent": "a"], ["agent": "b"]]])]
        s.projects = [Project(["id": "p1", "name": "站点", "path": "/p1", "who": ["agent": "a"]]),
                      Project(["id": "p2", "name": "账本", "path": "/p2", "who": ["agent": "b"]])]
        s.defaultProject = "p1"
        return stores
    }

    /// Who it goes to follows the project until someone is picked, and the pick is for this once.
    @Test func whoDoesItFollowsTheProject() {
        let start = self.stores().start
        start.enter(.project("p1"))
        #expect(start.who == .one(.agent("a")) && start.team == nil)
        start.pick(.preset("dev"))
        #expect(start.who == .preset("dev") && start.team != nil)
        start.enter(.project("p2"))
        #expect(start.who == .one(.agent("b")), "another project: its own again")
    }

    /// The page asks for the project's files as the person writes, and for nothing where there is no project: what
    /// was offered in another one goes.
    @Test func filesAreOfferedOnlyInAProject() async {
        let start = self.stores().start
        start.enter(.project("p1"))
        start.take(offered: ["rows": [["label": "@a.md", "completion": "看 @a.md ", "caret": 8]]], before: "看 @a", after: "")
        start.text = "看 @a"
        #expect(start.suggestions?.fits(start.text, at: nil) == true)
        start.enter(.loose)
        start.suggest()
        #expect(start.suggestions == nil)
    }

    /// 项目主控 straight from a project: the start page there, set to it, the caret in the box even where
    /// that page is shown already, what was written kept, and nothing started.
    @Test func theProjectHubIsOneClickAwayInAProject() throws {
        let stores = self.stores(), start = stores.start, s = stores.root
        s.employees = [Employee(["id": "project-hub", "name": "小林", "fixed": true])]
        s.projectHub = ProjectHub(["employee": "project-hub", "line": "说要什么", "talk": "和小林聊"])
        start.text = "整理账本"
        let projectHub = try #require(s.projectHub)
        for n in 1...2 {
            s.startsWork?.prepare(projectHub, in: "p2")
            #expect(start.prepared == n && s.screen == .start(.project("p2")))
            #expect(start.who == .one(.employee("project-hub")) && start.project?.id == "p2" && start.text == "整理账本")
        }
        #expect(!start.starting)
        #expect(ProjectHub(.null) == nil, "archived or gone: no way there is offered")
    }

    /// A preset changed for this once is still that preset's, to save, keep apart or put back.
    @Test func aChangedPresetSaysWhichItIsFrom() throws {
        let start = self.stores().start
        start.enter(.project("p1"))
        start.pick(.preset("dev"))
        var crew = try #require(start.team)
        #expect(crew.preset == "dev")
        crew.seats[1].job = "写测试"
        start.pick(crew)
        guard case .team(let changed)? = start.who else { Issue.record("still the preset"); return }
        #expect(changed.preset == "dev" && changed.seats[1].job == "写测试")
        crew.seats[1].job = ""
        start.pick(crew)
        #expect(start.who == .preset("dev"), "as it was: the preset again")
    }

    /// Staying on an Agent out of quota is asked again only of other people.
    @Test func whoStandsInStaysSettledForTheSamePeople() throws {
        let start = self.stores().start
        start.enter(.project("p1"))
        start.pick(.preset("dev"))
        start.swap = [:]
        var crew = try #require(start.team)
        crew.seats[1].job = "写"
        start.pick(crew)
        #expect(start.swap == [:], "a word on what they are there for")
        crew.seats[1] = Seat(who: .employee("new"))
        start.pick(crew)
        #expect(start.swap == nil, "other people: asked again")
    }

    /// A temporary chat is with one person: a team picked before does not come along.
    @Test func aLooseChatIsWithOnePerson() {
        let stores = self.stores()
        let start = stores.start
        start.enter(.loose)
        #expect(start.project == nil && start.who == nil && start.body == [:], "the server says why no one can")
        stores.root.defaultAgent = "a"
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

    /// Whoever 招聘顾问 creates for a team put together here joins it: the page is back as it was
    /// left, even when another project's was opened in between.
    @Test func whoWasRecruitedJoinsTheTeam() {
        let stores = self.stores(), start = stores.start, s = stores.root
        s.employees = [Employee(["id": "new", "name": "新人", "agent": "a"])]
        start.enter(.project("p1"))
        start.recruiting = .init(chat: "c1", place: .project("p1"), project: "p1", who: .one(.agent("a")))
        #expect(start.recruits("c1") && !start.recruits("c2"))
        start.enter(.project("p2"))
        start.join(["new"])
        #expect(start.project?.id == "p1" && s.screen == .start(.project("p1")))
        #expect(start.team?.seats.map(\.who) == [.agent("a"), .employee("new")])
        #expect(!start.recruits("c1"), "once")
    }

    /// The team went ahead without waiting: whoever is created later has nothing left to join. A
    /// start from another page leaves it.
    @Test func whoIsRecruitedAfterTheStartJoinsNothing() {
        let start = self.stores().start
        start.recruiting = .init(chat: "c1", place: .project("p1"), project: "p1", who: .one(.agent("a")))
        start.enter(.project("p2"))
        start.started()
        #expect(start.recruits("c1"))
        start.enter(.project("p1"))
        start.started()
        #expect(!start.recruits("c1"))
    }

    /// Until one is picked it starts in the project the server names, wherever the person put that in their list.
    @Test func sortingTheProjectsDoesNotChangeWhereItStarts() {
        let start = self.stores().start
        start.enter(.anywhere)
        #expect(start.project?.id == "p1")
        start.root.projects.reverse()
        #expect(start.root.projects.first?.id == "p2" && start.project?.id == "p1")
        start.pick(project: "p2")
        #expect(start.project?.id == "p2")
    }

    /// A team picked in the settings goes to a project, also when a temporary chat was picked last.
    @Test func aPreparedTeamWorksInAProject() {
        let start = self.stores().start
        start.enter(.anywhere)
        start.pick(project: nil)
        start.prepare(.preset("dev"), in: nil)
        #expect(start.project != nil && start.who == .preset("dev"))
        start.pick(project: nil)
        start.prepare(.one(.agent("a")), in: nil)
        #expect(start.project == nil && start.who == .one(.agent("a")), "one person can go on in a temporary chat")
    }

    /// Started right after a pick, it goes by what the server says of that (nothing, here), not of
    /// what was picked before.
    @Test func itStartsWithWhatWasPickedLast() async throws {
        let server = FakeStart()
        let start = AppStores.forTests(API(replay: server)).start
        start.root.agents = [["id": "a"], ["id": "b"]]
        start.root.presets = [Preset(["id": "dev", "name": "研发", "lead": ["agent": "a"], "seats": [["agent": "a"], ["agent": "b"]]])]
        start.root.projects = [Project(["id": "p1", "name": "站点", "path": "/p1", "who": ["agent": "a"]])]
        start.enter(.project("p1"))
        start.pick(.preset("dev"))
        start.text = "加个除法"
        start.take(["team": true, "uncommitted": ["files": ["a.md"], "line": "带上 1 个没提交的改动", "canCarry": true], "swap": ["b": "a"]], of: start.body)
        #expect(start.draft?.uncommitted?.files == ["a.md"] && start.current != nil)
        start.pick(.one(.agent("b")))
        #expect(start.draft != nil && start.current == nil, "still shown, and about the team")
        await start.start()
        let sent = try #require(server.started)
        #expect(sent["who"] == ["agent": "b"] && sent["carry"].isNull && sent["swap"] == [:], "\(sent)")
    }
}

/// A server that answers nothing and keeps what was started.
private final class FakeStart: ServedReplay, @unchecked Sendable {
    /// Written and read by the one test that has it.
    private(set) var started: JSON?
    func answer(_ path: String) -> JSON { [:] }
    func wrote(_ method: String, _ path: String, _ body: JSON) { if path == "/api/start" { started = body } }
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
