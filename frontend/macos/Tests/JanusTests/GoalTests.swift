import Foundation
@testable import JanusShell
@testable import JanusWire
import Testing

/// 交给负责人 on a team's page: while a goal is being handed over (the check before it, the
/// person's answer, the request), sending again starts nothing. The store's API points at a
/// closed port, so a goal that does go out fails at once.
@MainActor
struct GoalTests {
    private func stores() -> AppStores { AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!)) }

    @Test func aGoalSentAgainWhileTheFirstIsGoingOutStartsNothing() async {
        let stores = self.stores()
        let s = stores.root
        let teams = stores.teams
        teams.startingRun = true
        await teams.createRun(goal: "加个除法", team: "t")
        // Nothing went out: no request failed, and the first one is still going.
        #expect(s.problems.isEmpty)
        #expect(teams.startingRun)

        teams.startingRun = false
        await teams.createRun(goal: "加个除法", team: "t")
        // This one went out (and met the closed port); once it is done, the button is back.
        #expect(!s.problems.isEmpty)
        #expect(!teams.startingRun)
    }
}
