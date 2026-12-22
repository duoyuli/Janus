@testable import JanusBase
@testable import JanusState
import Testing

/// The guide opens by itself only on a Janus not set up yet, and reads the server's first steps by
/// their id (docs/architecture/20261217-macos_onboarding.md#guide).
@Test func theGuideOpensByItselfOnlyWhenAFirstStepIsLeft() {
    let steps: [JSON] = [["id": "agent", "text": "接入一个 Agent", "done": true],
                         ["id": "employees", "text": "定义数字员工", "done": false],
                         ["id": "project", "text": "新建项目", "done": false],
                         ["id": "later", "text": "以后的步骤", "done": false]]
    let progress = steps.compactMap(GetStartedProgress.init)
    #expect(progress.map(\.step) == [.agent, .employees, .project], "a step the app does not know is left out")
    #expect(progress.map(\.done) == [true, false, false])
    #expect(Guide.opensByItself(seen: false, steps: progress))
    #expect(!Guide.opensByItself(seen: true, steps: progress), "seen once, it opens only when asked")
    let ready = steps.prefix(3).map { j -> JSON in var j = j; j["done"] = true; return j }.compactMap(GetStartedProgress.init)
    #expect(!Guide.opensByItself(seen: false, steps: ready), "a Janus already set up is not shown it")
    #expect(!Guide.opensByItself(seen: false, steps: []), "nothing read from the server: nothing to guide")
}
