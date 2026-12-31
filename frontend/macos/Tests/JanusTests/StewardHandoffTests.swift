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
    private let draft: JSON = ["id": "d1", "goal": "Filter the list", "project": "ledger", "who": ["employee": "project-hub"]]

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
        #expect(steward.draftChoice(draft).who == .one(.employee("project-hub")) && steward.draftChoice(draft).project == "ledger")
        steward.changeDraft(draft) { $0.goal = "Filter by customer" }
        #expect(steward.draftChoice(draft).goal == "Filter by customer")
        steward.changeDraft(draft) { $0.goal = "Filter the list" }
        #expect(steward.stewardPanels.drafts.isEmpty)
    }

    /// A draft for 项目主控 keeps to 项目主控 in another project and to an Agent outside every project; whom the
    /// person named was named for one place, so another place asks again.
    @Test func aDraftMovedAsksAgainWhoDoesIt() {
        projects()
        steward.read = .loaded(["projects": ["projectHub": ["who": ["employee": "project-hub"]]], "followUps": ["temporaryWho": ["agent": "codex"]]])
        steward.moveDraft(draft, to: "notes")
        #expect(steward.draftChoice(draft).who == .one(.employee("project-hub")) && steward.toProjectHub(steward.draftChoice(draft)))
        steward.moveDraft(draft, to: nil)
        #expect(steward.draftChoice(draft).who == .one(.agent("codex")) && !steward.toProjectHub(steward.draftChoice(draft)))
        steward.moveDraft(draft, to: "ledger")
        #expect(steward.stewardPanels.drafts.isEmpty, "back where it was")

        let named: JSON = ["id": "d2", "goal": "Filter the list", "project": "ledger", "who": ["agent": "codex"], "how": "直接在你的文件夹里改", "to": "在 ledger 里交给 Codex"]
        #expect(steward.draftGoes(named) == "在 ledger 里交给 Codex", "as the server says it")
        #expect(steward.draftNote(named)?.text == "直接在你的文件夹里改" && steward.draftNote(named)?.waits == false)
        steward.moveDraft(named, to: "notes")
        #expect(steward.draftChoice(named).who == nil && steward.draftNote(named)?.waits == true)
        #expect(steward.draftGoes(named).hasPrefix("notes"))
        steward.changeDraft(named) { $0.who = .preset("dev") }
        stores.root.presets = [Preset(["id": "dev", "name": "产品研发"])]
        #expect(steward.draftGoes(named).contains("notes") && steward.draftGoes(named).hasSuffix("产品研发"), "as its card says it")
        #expect(steward.draftNote(named) == nil, "what happens there was said of whom the steward named")
        steward.moveDraft(named, to: "ledger")
        #expect(steward.draftChoice(named).who == .one(.agent("codex")))
    }

    /// A name goes into the line as it reads in its language.
    @Test func whereADraftGoesReadsAsALine() {
        #expect(StewardStore.fill("交给 <p> 的 <w>", ["<p>": "ledger", "<w>": "项目主控"]) == "交给 ledger 的项目主控")
        #expect(StewardStore.fill("在 <p> 里交给 <w>", ["<p>": "账本", "<w>": "Codex"]) == "在账本里交给 Codex")
        #expect(StewardStore.fill("In <p>, to <w>", ["<p>": "账本", "<w>": "Codex"]) == "In 账本, to Codex")
    }

    /// A question is answered with the card of that request of that work, though another work's has the same
    /// key; one answered has none.
    @Test func whatWorkAsksIsAnsweredWithItsOwnCard() {
        let card = { (id: String) -> JSON in ["key": JSON("\(id)/q1"), "kind": "question", "of": ["id": JSON(id), "owner": "solo", "title": JSON(id)]] }
        let ask = { (id: String, you: Bool) -> Shown.Asked in
            Shown.Asked(["key": "q1", "code": "#4", "you": .bool(you), "from": [["text": "来自「"], ["text": JSON(id), "open": ["kind": "record", "id": JSON(id), "owner": "solo"]]]])
        }
        #expect(!steward.showsWork)
        steward.read = .loaded(["cards": [card("w1"), card("w2")], "messages": [["id": "m1", "kind": "team", "asked": [["key": "q1"]]]]])
        #expect(steward.card(of: ask("w2", true))?.key == "w2/q1" && steward.card(of: ask("w3", true)) == nil)
        #expect(steward.card(of: ask("w1", false)) == nil && steward.showsWork)
    }

    /// With 项目主控 deleted, a draft for it says so in its place.
    @Test func aDraftForAProjectHubThatIsGoneSaysSo() {
        projects()
        steward.read = .loaded(["projects": ["projectHub": ["who": ["employee": "project-hub"], "problem": "项目主控的 Agent 停用了"]]])
        #expect(steward.draftNote(draft)?.text == "项目主控的 Agent 停用了" && steward.draftNote(draft)?.waits == true)
    }

    /// In a project a piece of work goes to 项目主控, whoever it was with; moved out of every project it
    /// is with an Agent again, and a follow-up stays with the one person the person picked, never with a
    /// team. With 项目主控 deleted, nobody takes its place.
    @Test func whoDoesItFollowsTheProject() {
        projects()
        steward.read = .loaded(["projects": ["projectHub": ["who": ["employee": "project-hub"], "problem": nil]], "followUps": ["temporaryWho": ["agent": "codex"]]])
        let projectHub = Who.one(.employee("project-hub"))
        #expect(steward.whoIn("notes", was: .preset("dev")) == projectHub && steward.whoIn("notes", was: .one(.agent("claude"))) == projectHub)
        #expect(steward.whoIn(nil, was: projectHub) == .one(.agent("codex")), "项目主控 is for projects")
        #expect(steward.whoIn(nil, was: .one(.agent("claude"))) == .one(.agent("claude")))
        #expect(steward.whoIn(nil, was: .preset("dev")) == .one(.agent("codex")), "a chat in no project is with one person")
        #expect(steward.projectHubProblem == nil)
        steward.read = .loaded(["projects": ["projectHub": ["who": nil, "problem": "deleted"]]])
        #expect(steward.whoIn("notes", was: nil) == nil && steward.projectHubProblem == "deleted")
    }

    /// A follow-up opens in the project it is about, with whom Janus suggests, and can go once it
    /// says what to do and, in no project, who with.
    @Test func aFollowUpOpensReadyToGo() {
        projects()
        steward.read = .loaded(["projects": ["projectHub": ["who": ["employee": "project-hub"]]]])
        steward.prepareFollowUpSend(["id": "f1", "goal": "Send the report", "project": ["id": "ledger"], "suggest": ["employee": "writer"]])
        #expect(steward.stewardSend == FollowUpSend(id: "f1", project: "ledger", who: .one(.employee("writer")), goal: "Send the report"))
        #expect(stores.root.sheet?.id == "follow-up:f1" && steward.stewardSend?.ready == true)
        steward.prepareFollowUpSend(["id": "f2", "goal": "Send the report", "project": ["id": "ledger"]])
        #expect(steward.stewardSend?.who == .one(.employee("project-hub")), "no one suggested: 项目主控")
        #expect(!FollowUpSend(id: "f3", project: "ledger", who: nil, goal: "  ").ready)
        #expect(!FollowUpSend(id: "f3", project: nil, who: nil, goal: "Send").ready)
    }
}
