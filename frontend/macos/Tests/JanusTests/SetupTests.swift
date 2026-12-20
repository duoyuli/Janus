import Foundation
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// The team editor's limits and choices are the server's (`GET /api/setup`): a member's clones up
/// to `limits.clones`, the lead's up to `limits.leadClones`, and only the digital employees it
/// marks `memberChoice` can be taken in.
@MainActor
struct SetupTests {
    private func stores() -> AppStores { AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!)) }

    @Test func theTeamEditorTakesItsLimitsAndChoicesFromTheServer() {
        let stores = self.stores()
        let s = stores.root
        s.setupLimits = ["clones": 8, "leadClones": 1, "sharedContext": 8000]
        #expect(s.cloneLimit(lead: false) == 8 && s.cloneLimit(lead: true) == 1)
        s.setupLimits = ["clones": 8, "leadClones": 3]
        #expect(s.cloneLimit(lead: true) == 3, "the lead's limit is the one served, not one the app keeps")
        #expect(Employee(["id": "a", "agent": "cx", "memberChoice": true]).memberChoice)
        #expect(!Employee(["id": "b", "agent": "gone", "memberChoice": false]).memberChoice,
                "bound to an Agent Janus no longer has: the server says it cannot be taken in")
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
