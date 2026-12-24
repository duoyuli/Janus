import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusRuns
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

// The page of a task or a chat (docs/architecture/20261206-macos_run_page.md#run_group): the
// timeline over the conversation, how the team's updates sit in it, the panel beside it, and what
// a chat becomes when others join.

// MARK: The timeline

private let served: JSON = [
    "from": 1000, "to": 9000, "now": 8000, "line": "2 个人同时在做", "ticks": [["at": 3000, "label": "1 分"]],
    "tracks": [
        ["member": "lead", "name": "负责人", "segments": [
            ["subtask": .null, "attempt": .null, "title": "规划", "startedAt": 1000, "endedAt": 2000, "state": "done", "pill": ["text": "做完", "tone": "gray"]],
        ]],
        ["member": "dev", "name": "小研", "segments": [
            ["subtask": "T1", "attempt": .null, "title": "写接口", "startedAt": 2000, "endedAt": 2500, "state": "waiting", "pill": ["text": "等空位", "tone": "gray"]],
            ["subtask": "T1", "attempt": 1, "title": "写接口", "startedAt": 2500, "endedAt": 4000, "state": "done", "pill": ["text": "做完", "tone": "gray"]],
            ["subtask": "T1", "attempt": 1, "title": "写接口", "startedAt": 4000, "endedAt": 5000, "state": "waiting", "pill": ["text": "等你审批", "tone": "amber"]],
            ["subtask": "T1", "attempt": 1, "title": "写接口", "startedAt": 5000, "endedAt": 6000, "state": "failed", "pill": ["text": "失败", "tone": "red"]],
            ["subtask": "T1", "attempt": 2, "title": "写接口", "startedAt": 6000, "endedAt": .null, "state": "working", "pill": ["text": "在做", "tone": "blue"]],
        ]],
    ],
]

/// The timeline reads back as the server gives it; one with nobody about to move stands still, and
/// a chat has none.
@Test func theTimelineReadsBack() throws {
    let t = try #require(ServedTimeline(served))
    #expect(t.from == 1000 && t.to == 9000 && t.live && t.line == "2 个人同时在做" && t.ticks.map(\.label) == ["1 分"])
    #expect(t.tracks.map(\.name) == ["负责人", "小研"])
    let last = try #require(t.tracks[1].segments.last)
    #expect(last.subtask == "T1" && last.attempt == 2 && last.to == nil && last.state == .working)
    var still = served
    still["now"] = .null
    #expect(ServedTimeline(still)?.live == false)
    #expect(ServedTimeline(.null) == nil)
    // A state this version does not know is still a stretch.
    still["tracks"] = [["member": "dev", "name": "小研", "segments": [["title": "x", "startedAt": 1000, "endedAt": 2000, "state": "next_state"]]]]
    #expect(ServedTimeline(still)?.tracks[0].segments[0].state == nil)
}

/// A line comes down from the lead where each try begins, once: not where it waits for a seat, and
/// not again where the same try goes on after a wait. A wait asks only when it is on the person.
@Test @MainActor func eachTryIsHandedOutOnce() throws {
    let rows = TimelinePane.rows(try #require(ServedTimeline(served))) { Person(id: $0, name: $0) }
    #expect(rows[0].blocks.map(\.handedOut) == [false])
    #expect(rows[1].blocks.map(\.handedOut) == [false, true, false, false, true])
    #expect(rows[1].blocks.map(\.look) == [.waiting, .done, .asking, .cut, .working])
    #expect(rows[1].blocks[0].title == "T1 写接口" && rows[0].blocks[0].title == "规划")
}

/// Folded, the timeline is as tall for one person as for ten, and shorter than for one unfolded.
@Test @MainActor func aFoldedTimelineIsOneLine() {
    #expect(Timeline.height(rows: 1, folded: true) == Timeline.height(rows: 10, folded: true))
    #expect(Timeline.height(rows: 1, folded: true) < Timeline.height(rows: 1, folded: false))
    #expect(Timeline.height(rows: 1, folded: false) < Timeline.height(rows: 2, folded: false))
}

/// Sixty idle hours between two of work take the room they are given; the time on either side
/// keeps one scale, and no word over it lies on another.
@Test @MainActor func aLongIdleTimeIsDrawnShort() {
    let hour = 3_600_000.0
    let gap = Timeline.Gap(from: hour, to: 61 * hour, shown: hour / 5, label: "空闲 60 小时")
    let scale = Timeline.Scale(from: 0, to: 62 * hour, gaps: [gap], width: 1100)
    let near = { (a: CGFloat, b: CGFloat) in abs(a - b) < 0.01 }
    #expect(near(scale.x(hour / 2), 250) && near(scale.x(hour), 500) && near(scale.x(31 * hour), 550))
    #expect(near(scale.x(61 * hour), 600) && near(scale.x(61.5 * hour), 850) && near(scale.x(62 * hour), 1100))
    let ticks = [0, 0.5, 1, 61, 61.5, 62].map { Timeline.Tick(at: $0 * hour, label: "\(Int($0)):00:00") }
    let labels = Timeline.labels(ticks: ticks, gaps: [gap], scale: scale)
    #expect(labels.map(\.text) == ["空闲 60 小时", "0:00:00", "0:00:00", "61:00:00", "62:00:00"])
    // Too narrow for its words, the gap says nothing and the time beside it stays.
    let small = Timeline.Scale(from: 0, to: 62 * hour, gaps: [gap], width: 400)
    #expect(!Timeline.labels(ticks: ticks, gaps: [gap], scale: small).map(\.text).contains(gap.label))
}

@Test func theClockReadsAsAClock() {
    #expect(L.elapsed(0) == "00:00" && L.elapsed(175_000) == "02:55" && L.elapsed(3_775_000) == "1:02:55")
    #expect(L.elapsed(-5) == "00:00")
}

// MARK: The conversation

private func head(_ id: Int, _ member: String = "lead") -> JSON {
    ["kind": "head", "id": JSON(id), "turn": 1, "member": JSON(member), "running": false, "open": .null, "start": 1000, "end": 2000, "stats": "", "summary": "", "gap": "block"]
}

private func post(_ id: Int, _ kind: String, by: String, open: Bool? = nil) -> JSON {
    var j: JSON = ["kind": "post", "id": JSON(id), "turn": 1, "fold": false, "gap": "block", "post": ["seq": JSON(id), "ts": 1000, "kind": JSON(kind), "by": JSON(by), "title": "", "text": "好了"]]
    if let open { j["summary"] = "好了"; j["open"] = .bool(open) }
    return j
}

private func rows(_ list: [JSON]) -> [Served.Session.Row] {
    let said = Event(["seq": 9, "ts": 1000, "type": "member.message", "actor": "lead", "text": "", "data": ["text": "接着派"]])
    return Served.Session.rows(.array(list), events: { $0 == 9 ? said : nil }, open: [:])
}

/// Who speaks is said again only when that changes: the lead going on after someone else's update,
/// not what it hands out right under its own turn.
@Test @MainActor func theSpeakerIsNamedWhenItChanges() throws {
    let text: JSON = ["kind": "text", "id": 9, "events": [9], "reply": false, "turn": 1, "fold": false, "gap": "block"]
    let r = rows([head(-1), post(2, "dispatch", by: "lead"), text, post(3, "result", by: "dev", open: false), text])
    try #require(r.count == 5)
    #expect(SessionScroll.named(r[1], under: r[0]) && !SessionScroll.named(r[1], under: r[2]))
    #expect(!SessionScroll.returns(r[2], after: r[1]), "the lead's own update does not break its turn")
    #expect(SessionScroll.returns(r[4], after: r[3]), "someone else's does")
    #expect(!SessionScroll.returns(r[4], after: nil))
    #expect(SessionScroll.brief(r[3]) && !SessionScroll.brief(r[1]))
    #expect(!SessionScroll.brief(rows([post(3, "result", by: "dev", open: true)])[0]), "opened, it stands apart")
}

/// A chat's changed files, as the server lists them.
@Test func aChatsChangedFilesReadBack() {
    let st = Served.Record(["sessions": ["member:lead": ["edited": [
        ["path": "a.md", "added": 5, "removed": 3, "changes": [["seq": 4, "index": 0], ["seq": 8, "index": 1]]],
        ["path": "b.md", "added": 1, "removed": 0, "changes": [["seq": 5, "index": 0]]]]]]])
    let files = st.session(.member("lead")).edited
    #expect(files.map(\.path) == ["a.md", "b.md"])
    #expect(files[0].added == 5 && files[0].removed == 3 && files[0].changes == [.init(seq: 4, index: 0), .init(seq: 8, index: 1)])
}

// MARK: Out of quota, and who works on it

/// An Agent out of quota is a wait of its own on the board, with who could go on in the server's order.
@Test func anAgentOutOfQuotaReadsBack() throws {
    let st = Served.Record(["board": ["pending": [
        ["key": "q1", "kind": "question", "title": "用哪个？"],
        ["decision": "quota:cx", "kind": "quota", "title": "Codex 的额度用完了", "members": ["lead", "dev"], "quota": [
            "agent": ["id": "cx", "name": "Codex"], "line": "2 个人停在这里", "resets": "Codex 给的重置时间：今天 15:00。", "note": "加了额度再点", "goOn": "还用 Codex 接着做", "suggested": "cx2",
            "choices": [["agent": "cx2", "name": "Codex 工作号", "sameKind": true, "line": "模型和设置不变", "goOn": "换成 Codex 工作号 接着做"],
                        ["agent": "cl", "name": "Claude Code", "line": "换成它的模型", "goOn": "换成 Claude Code 接着做"]]]],
    ]]])
    #expect(st.quota.count == 1, "only the quota's")
    let q = try #require(st.quota.first)
    #expect(q.key == "quota:cx" && q.agentName == "Codex" && q.members == ["lead", "dev"] && q.suggested == "cx2")
    #expect(q.resets == "Codex 给的重置时间：今天 15:00。")
    #expect(q.choices.map(\.agent) == ["cx2", "cl"] && q.choices.map(\.sameKind) == [true, false])
    #expect(q.choices.map { q.goOn(on: $0) } == ["换成 Codex 工作号 接着做", "换成 Claude Code 接着做"] && q.goOn(on: nil) == "还用 Codex 接着做", "the button says who goes on")
}

/// What the page's own actions send.
@Test func thePagesActionsSendWhatTheServerTakes() {
    #expect(RunAction.quota(key: "quota:cx", to: "cx2", always: true).body == ["type": "quota", "key": "quota:cx", "to": "cx2", "always": true])
    #expect(RunAction.quota(key: "quota:cx", to: "cx2", always: false).body == ["type": "quota", "key": "quota:cx", "to": "cx2"])
    #expect(RunAction.quota(key: "quota:cx", to: nil, always: true).body == ["type": "quota", "key": "quota:cx"], "the same Agent goes on: nothing to always do")
    #expect(RunAction.project("p1").body == ["type": "project", "project": "p1"])
    let crew = Crew(lead: .agent("a"), seats: [Seat(who: .agent("a")), Seat(who: .employee("e1"))])
    #expect(RunAction.crew(crew).body == ["type": "crew", "team": crew.json])
}

// MARK: The panel

/// Where the code comes from and goes to, and how to see a result on a branch of its own.
@Test func whereAResultGoesReadsBack() {
    let page = Served.Record(["page": ["git": ["from": "从分支 main 切出", "to": "结果在新分支 janus/r1", "look": ["text": "还没合并进 main", "command": "git switch janus/r1"],
        "targets": [["label": "main", "chosen": false, "body": ["type": "mergeTarget", "branch": .null]], ["label": "新分支", "chosen": true, "body": ["type": "mergeTarget", "branch": "janus/r1"]]]]]]).page
    #expect(page.git?.look?.command == "git switch janus/r1" && page.git?.targets.map(\.chosen) == [false, true])
    #expect(Served.Record(["page": ["git": ["from": "a", "to": "b"]]]).page.git?.look == nil)
}

/// The view is read for the conversation in the middle and the one in the panel, the lead's once.
@Test @MainActor func theViewIsReadForTheSessionsOnScreen() {
    let lead = SessionTarget.member("lead")
    #expect(RecordModel.shown(panel: nil) == [lead] && RecordModel.shown(panel: .changes) == [lead])
    #expect(RecordModel.shown(panel: .subtask("T1")) == [lead, .subtask("T1")])
    #expect(RecordModel.shown(panel: .member("dev")) == [lead, .member("dev")])
    #expect(RecordModel.shown(panel: .member("lead")) == [lead])
}

/// Someone's work stays as a tab while other parts show; the same button opens a part and closes it.
@Test @MainActor func thePanelKeepsWhoseWorkWasOpened() {
    let run = RecordModel(id: "panel", owner: .run, store: testStore)
    run.panel = .subtask("T1")
    run.toggle(.changes)
    #expect(run.panel == .changes && run.focus == .subtask("T1"))
    run.toggle(.changes)
    #expect(run.panel == nil && run.focus == .subtask("T1"))
    run.panel = .member("dev")
    #expect(run.focus == .member("dev"))
}

/// The panel's conversation comes in a view of its own and goes into the page's, with the events
/// its rows are drawn from.
@Test func thePanelsConversationJoinsTheView() {
    func event(_ seq: Int, _ actor: String) -> JSON { ["seq": JSON(seq), "ts": JSON(seq * 1000), "type": "member.message", "actor": JSON(actor), "text": "", "data": ["text": "好"]] }
    var page = Served.Record(["sessions": ["member:lead": ["events": [1]], "subtask:T1": ["events": []]], "events": [event(1, "lead")]])
    let beside = Served.Record(["sessions": ["member:lead": ["events": []], "subtask:T1": ["events": [2, 3]]], "events": [event(2, "dev"), event(3, "dev")]])
    page.add(session: "subtask:T1", of: beside)
    #expect(page.session(.subtask("T1")).evs.map(\.seq) == [2, 3])
    #expect(page.session(.member("lead")).evs.map(\.seq) == [1], "the one in the middle is left as it was")
}

/// 「等你」 in the bar goes through what waits, one at each click, and starts over.
@Test @MainActor func theStatusGoesToWhatWaits() {
    let run = RecordModel(id: "waits", owner: .run, store: testStore)
    run.nextMention()
    #expect(run.jump == nil, "nothing waits")
    run.show(view: Served.Record(["feed": ["mentions": [4, 7]]]))
    var went: [Int?] = []
    for _ in 0..<3 { run.nextMention(); went.append(run.jump?.row) }
    #expect(went == [4, 7, 4])
}

/// A chat others joined is a task under the same id: the page and the way back name it so.
@Test @MainActor func aChatBecomesATaskWhereItIs() {
    let s = AppStores.forTests().root
    s.present(.inbox)
    s.open(.solo("c1"))
    s.open(.solo("c2"))
    s.open(.solo("c1"))
    s.run?.sessionDrafts[.member("lead")] = "还没发的话"
    s.run?.notes["q1"] = "写了一半"
    s.becameRun("c1")
    #expect(s.screen == .run("c1") && s.run?.id == "c1" && s.run?.owner == .run)
    #expect(s.run?.sessionDrafts[.member("lead")] == "还没发的话" && s.run?.notes["q1"] == "写了一半", "what was not sent yet comes along")
    #expect(s.backStack == [.inbox, .run("c1"), .solo("c2")])
}
