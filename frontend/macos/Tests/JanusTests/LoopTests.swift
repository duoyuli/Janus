import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusSolos
import JanusState
import JanusWire
import Testing

/// The Loop form: what a new one starts with, how a Loop reads into it, and what saving sends.
struct LoopDraftTests {
    private let project = Project(["id": "p1", "name": "ledger", "who": ["preset": "dev"]])
    private let lead = One.employee("lead")

    @Test func aNewLoopStartsWithWhoTheProjectsWorkGoesTo() {
        let ofTeam = LoopDraft(["id": "", "project": "p1"], project: project, lead: lead)
        #expect(ofTeam.by == lead && ofTeam.finds == .other && ofTeam.to == .preset("dev"), "a team's lead watches and hands it to the team")
        let ofOne = LoopDraft(["id": ""], project: Project(["id": "p2", "who": ["agent": "claude"]]), lead: nil)
        #expect(ofOne.by == .agent("claude") && ofOne.finds == .own && ofOne.to == .one(.agent("claude")))
        let ofNobody = LoopDraft(["id": ""], project: Project(["id": "p3"]), lead: nil)
        #expect(ofNobody.by == nil && ofNobody.finds == .told && ofNobody.to == nil)
        #expect(ofTeam.when.often == .daily && ofTeam.when.schedule?.cron == "0 9 * * *")
    }

    /// The server refuses a Loop that leaves `to` out, so that none quietly stops handing work out.
    @Test func savingAlwaysSaysWhoGetsWhatItFinds() {
        var draft = LoopDraft(["id": ""], project: project, lead: lead)
        draft.prompt = "看 CI"
        #expect(draft.body["to"] == ["preset": "dev"] && draft.body["by"] == ["employee": "lead"])
        draft.finds = .own
        #expect(draft.body["to"] == ["employee": "lead"])
        draft.finds = .told
        guard case .object(let sent) = draft.body else { Issue.record("not an object"); return }
        #expect(sent["to"] == .null, "only the person is said, not left out")
        draft.finds = .other
        #expect(draft.to == .preset("dev"), "looking at another choice keeps the one picked")
    }

    @Test func aLoopReadsIntoItsFormAndBack() {
        let loop: JSON = ["id": "l1", "name": "看 CI", "prompt": "看主分支", "by": ["agent": "claude"], "to": ["agent": "claude"],
                          "schedule": ["cron": "5 20 * * 0"], "scheduleShape": ["kind": "weekly", "day": 0, "hour": 20, "minute": 5]]
        let draft = LoopDraft(loop, project: project, lead: lead)
        #expect(draft.finds == .own && draft.when.often == .weekly && draft.when.weekday == 0)
        for key in ["name", "prompt", "by", "to", "schedule"] { #expect(draft.body[key] == loop[key], "\(key) goes back as it came") }
        #expect(LoopDraft(["id": "l2", "schedule": .null], project: project, lead: lead).when.schedule == nil, "one that looks only when called")
        // An expression of no common shape is kept as it was written.
        let odd = LoopDraft(["id": "l3", "schedule": ["cron": "0 9,17 * * *"], "scheduleShape": ["kind": "cron", "cron": "0 9,17 * * *"]], project: project, lead: lead)
        #expect(odd.when.often == .cron && odd.when.schedule?.cron == "0 9,17 * * *")
    }

    @Test func itSaysWhatIsStillToFillIn() {
        var draft = LoopDraft(["id": ""], project: nil, lead: nil)
        #expect(draft.missing != nil, "what to look at")
        draft.prompt = "看 CI"
        #expect(draft.missing != nil, "who watches")
        draft.by = .agent("claude")
        #expect(draft.missing == nil)
        draft.finds = .other
        #expect(draft.missing != nil, "who it goes to")
    }
}

/// Which Loop a project's page shows. The store's API points at a closed port; nothing is read.
@MainActor
struct LoopsPageTests {
    @Test func theLoopPickedIsShownWhileItIsTheProjects() {
        let loops = AppStores.forTests().loops
        loops.loops = [["id": "a", "project": "p1"], ["id": "b", "project": "p1", "solo": "s1"], ["id": "c", "project": "p2"]]
        #expect(loops.shown(in: "p1")?["id"].str == "a", "the first, with none picked")
        loops.picked = "b"
        #expect(loops.shown(in: "p1")?["id"].str == "b")
        #expect(loops.shown(in: "p2")?["id"].str == "c", "one picked in another project is not shown here")
        #expect(loops.shown(in: "p3") == nil)
        #expect(loops.loop(ofRun: "s1")?["id"].str == "b")
    }

    @Test func thereIsMoreOfALogOnlyWhileAsManyCameAsWereAsked() {
        let wake: JSON = ["at": 1]
        #expect(LoopsStore.Log(loop: "a", limit: 2, wakes: [wake, wake]).more)
        #expect(!LoopsStore.Log(loop: "a", limit: 2, wakes: [wake]).more)
        #expect(!LoopsStore.Log(loop: "a", limit: LoopsStore.Log.most, wakes: Array(repeating: wake, count: LoopsStore.Log.most)).more, "the server gives no more")
    }
}
