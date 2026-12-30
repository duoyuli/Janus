@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
import JanusWire
import Testing

/// The steward hands work off: where it goes without asking, and how a draft and a follow-up stand
/// before they go.
@MainActor struct StewardHandoffTests {
    private let stores = AppStores.forTests()
    private var steward: StewardStore { stores.steward }
    private let draft: JSON = ["id": "d1", "goal": "Filter the list", "project": "ledger", "who": ["preset": "dev"]]

    /// `ledger` goes to one Agent, `notes` to another.
    private func projects() {
        stores.root.projects = [Project(["id": "ledger", "name": "ledger", "who": ["agent": "codex"]]),
                                Project(["id": "notes", "name": "notes", "who": ["agent": "claude"]])]
    }

    /// Each project has a switch, once the steward works: not before its model and consent, and not
    /// for a project the server does not list.
    @Test func aProjectHasASwitchOnceTheStewardWorks() {
        let rows: JSON = [["id": "ledger", "autoDispatch": true], ["id": "notes", "autoDispatch": false]]
        #expect(steward.autoDispatches("ledger") == nil, "nothing read yet")
        steward.read = .loaded(["setup": ["step": "consent"], "projects": ["rows": rows]])
        #expect(steward.autoDispatches("ledger") == nil, "it does not work yet")
        steward.read = .loaded(["setup": ["step": nil], "projects": ["rows": rows]])
        #expect(steward.autoDispatches("ledger") == true && steward.autoDispatches("notes") == false)
        #expect(steward.autoDispatches("gone") == nil)
    }

    /// A draft goes as the steward wrote it but for what the person changed, and one changed back is
    /// as if never touched.
    @Test func aDraftKeepsWhatThePersonChanged() {
        #expect(steward.draftChoice(draft).who == .preset("dev") && steward.draftChoice(draft).project == "ledger")
        steward.changeDraft(draft) { $0.goal = "Filter by customer" }
        #expect(steward.draftChoice(draft).goal == "Filter by customer")
        steward.changeDraft(draft) { $0.goal = "Filter the list" }
        #expect(steward.stewardPanels.drafts.isEmpty)
    }

    /// Moved to another project, a piece of work goes to whom that project's work goes to; moved out
    /// of every project it stays with one person, and never with a team.
    @Test func whoDoesItFollowsTheProject() {
        projects()
        steward.read = .loaded(["followUps": ["temporaryWho": ["agent": "codex"]]])
        #expect(steward.whoIn("notes", was: .preset("dev")) == .one(.agent("claude")))
        #expect(steward.whoIn(nil, was: .one(.agent("claude"))) == .one(.agent("claude")))
        #expect(steward.whoIn(nil, was: .preset("dev")) == .one(.agent("codex")), "a chat in no project is with one person")
    }

    /// A follow-up opens in the project it is about, with whom Janus suggests, and can go once it
    /// says what to do and, in no project, who with.
    @Test func aFollowUpOpensReadyToGo() {
        projects()
        steward.prepareFollowUpSend(["id": "f1", "goal": "Send the report", "project": ["id": "ledger"], "suggest": ["employee": "writer"]])
        #expect(steward.stewardSend == FollowUpSend(id: "f1", project: "ledger", who: .one(.employee("writer")), goal: "Send the report"))
        #expect(stores.root.sheet?.id == "follow-up:f1" && steward.stewardSend?.ready == true)
        steward.prepareFollowUpSend(["id": "f2", "goal": "Send the report", "project": ["id": "ledger"]])
        #expect(steward.stewardSend?.who == .one(.agent("codex")), "no one suggested: whom the project's work goes to")
        #expect(!FollowUpSend(id: "f3", project: "ledger", who: nil, goal: "  ").ready)
        #expect(!FollowUpSend(id: "f3", project: nil, who: nil, goal: "Send").ready)
    }
}
