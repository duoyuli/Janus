import Foundation
import Testing
@testable import JanusKit

/// The team editor's limits and choices are the server's (`GET /api/setup`): a member's clones up
/// to `limits.clones`, the lead's up to `limits.leadClones`, and only the digital employees it
/// marks `memberChoice` can be taken in.
@MainActor
struct SetupTests {
    private func store() -> AppStore { AppStore(api: API(base: URL(string: "http://127.0.0.1:9")!)) }

    @Test func theTeamEditorTakesItsLimitsAndChoicesFromTheServer() {
        let s = store()
        s.setupLimits = ["clones": 8, "leadClones": 1, "sharedContext": 8000]
        #expect(s.cloneLimit(lead: false) == 8 && s.cloneLimit(lead: true) == 1)
        s.setupLimits = ["clones": 8, "leadClones": 3]
        #expect(s.cloneLimit(lead: true) == 3, "the lead's limit is the one served, not one the app keeps")
        #expect(Employee(["id": "a", "agent": "cx", "memberChoice": true]).memberChoice)
        #expect(!Employee(["id": "b", "agent": "gone", "memberChoice": false]).memberChoice,
                "bound to an Agent Janus no longer has: the server says it cannot be taken in")
    }
}
