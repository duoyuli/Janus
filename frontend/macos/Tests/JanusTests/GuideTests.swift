@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

private func list(_ steps: [JSON]) -> GetStarted? {
    GetStarted(["title": "开始使用 Janus", "count": "1 / 4", "steps": .array(steps)])
}

/// The guide opens by itself only while the list of first steps shows with one left.
@Test func theGuideOpensByItselfOnlyWhenAFirstStepIsLeft() {
    let started = list([["id": "agent", "done": true], ["id": "project", "done": false, "next": true, "go": ["to": "newProject"]]])
    #expect(Guide.opensByItself(seen: false, list: started))
    #expect(!Guide.opensByItself(seen: true, list: started), "seen once, it opens only when asked")
    #expect(!Guide.opensByItself(seen: false, list: list([["id": "agent", "done": true]])), "everything done")
    #expect(!Guide.opensByItself(seen: false, list: nil), "a Janus used before an update, or nothing read")
    #expect(GetStarted(.null) == nil && list([]) == nil, "no list: nothing shows")
}

/// Each step opens where it is taken; one this app does not know goes nowhere.
@MainActor @Test func aFirstStepOpensWhereItIsTaken() {
    let s = AppStores.forTests().root
    let steps = list([["id": "a", "go": ["to": "agents"]], ["id": "p", "go": ["to": "newProject"]],
                      ["id": "t", "go": ["to": "start", "project": "p1"]], ["id": "r", "go": ["to": "record", "owner": "solo", "id": "c1"]],
                      ["id": "x", "go": ["to": "somewhere"]]])?.steps ?? []
    #expect(steps.map(\.go) == [.agents, .newProject, .start(project: "p1"), .record("c1", .solo), nil])
    s.take(.agents)
    #expect(s.showingSettings && s.settingsTab == .agents)
    s.showingSettings = false
    s.take(.newProject)
    #expect(s.sheet != nil)
    s.closeSheet()
    s.take(.start(project: "p1"))
    #expect(s.screen == .start(.project("p1")) && !s.onFirstPage)
}

/// The start page of a Janus without a project has the steps itself, so the sidebar does not say
/// them again; a temporary chat's start page has none.
@MainActor @Test func theStepsShowInOnePlaceAtATime() {
    let s = AppStores.forTests().root
    s.open(.start(.anywhere))
    #expect(s.onFirstPage)
    s.open(.start(.loose))
    #expect(!s.onFirstPage)
}
