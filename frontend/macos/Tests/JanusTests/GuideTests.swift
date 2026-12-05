import Testing
@testable import Janus

/// The guide opens by itself only on a Janus not set up yet, reads the server's first steps by
/// their id, and comes back to the page a step was left from (docs/architecture/20261031-frontend.md#guide).
@Test func theGuideOpensByItselfOnlyWhenAFirstStepIsLeft() {
    let steps: [JSON] = [["id": "agent", "text": "接入一个 Agent", "done": true],
                         ["id": "team", "text": "定义数字员工", "done": false],
                         ["id": "workspace", "text": "新建工作区", "done": false],
                         ["id": "later", "text": "以后的步骤", "done": false]]
    let progress = steps.compactMap(SetupProgress.init)
    #expect(progress.map(\.step) == [.agent, .team, .workspace], "a step the app does not know is left out")
    #expect(progress.map(\.done) == [true, false, false])
    #expect(Guide.opensByItself(seen: false, steps: progress))
    #expect(!Guide.opensByItself(seen: true, steps: progress), "seen once, it opens only when asked")
    let ready = steps.prefix(3).map { j -> JSON in var j = j; j["done"] = true; return j }.compactMap(SetupProgress.init)
    #expect(!Guide.opensByItself(seen: false, steps: ready), "a Janus already set up is not shown it")
    #expect(!Guide.opensByItself(seen: false, steps: []), "nothing read from the server: nothing to guide")
}

@Test func everyFirstStepHasAPageInOrder() {
    #expect(GuidePage.allCases.compactMap(\.step) == SetupStep.allCases)
    #expect(GuidePage.welcome.previous == nil && GuidePage.welcome.next == .agent)
    #expect(GuidePage.use.next == nil && GuidePage.use.previous == .workspace)
}

@MainActor @Test func aStepLeftFromComesBackOnce() {
    let guide = Guide()
    guide.open(.team)
    guide.leave(for: .team)
    #expect(guide.page == nil && guide.away == .team)
    // Not back before the sheet is gone and the step taken.
    guide.comeBack()
    #expect(guide.page == nil)
    #expect(guide.taken() == .team)
    #expect(guide.taken() == nil, "the step is taken once")
    guide.comeBack()
    #expect(guide.page == .team && guide.away == nil)
    guide.page = nil
    guide.comeBack()
    #expect(guide.page == nil, "closing what the person opened on their own does not bring the guide back")
    guide.open(.welcome)
    guide.leave(for: .welcome)
    #expect(guide.page == .welcome && guide.taken() == nil, "a page without a step stays open")
}
