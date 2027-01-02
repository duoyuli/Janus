import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

// A conversation's rows, what sits beside it, the composer's suggestions and the live previews
// are the server's (`backend/crates/janus-view/src/turns.rs`, `aside.rs`, `suggest.rs`, `preview.rs`); they
// are tested there. These tests read what it serves and apply the person's own clicks.

private func event(_ seq: Int, _ type: String, data: JSON = [:]) -> Event {
    Event(["seq": JSON(seq), "ts": JSON(seq * 1000), "type": JSON(type), "actor": "m1", "subtask": "T1", "text": "", "data": data])
}

private let events = [
    event(1, "attempt.started"), event(2, "session.prompt", data: ["channel": "collaboration"]), event(3, "member.thought"),
    event(4, "tool.call"), event(5, "member.message", data: ["text": "好了"]), event(6, "tool.started"),
]

/// A running turn the server laid out folded at the summary level, its line naming the step the
/// agent is on.
private let served: JSON = [
    ["kind": "section", "id": 1, "seq": 1, "injected": [2], "gap": "none"],
    ["kind": "head", "id": -25, "turn": 3, "member": "m1", "running": true, "open": false, "start": 3000, "end": 6000,
     "stats": "运行 1 条命令", "summary": "", "step": 6, "gap": "block"],
    ["kind": "activity", "id": -26, "events": [3, 4], "open": false, "summary": "思考", "turn": 3, "fold": true, "gap": "line"],
    ["kind": "activity", "id": -50, "events": [6], "open": true, "summary": "", "turn": 3, "fold": true, "gap": "line"],
    ["kind": "text", "id": 5, "events": [5], "reply": true, "turn": 3, "fold": false, "gap": "block"],
    ["kind": "edits", "id": -27, "turn": 3, "files": [["path": "/w/a.js", "added": 2, "removed": 1, "changes": [["seq": 4, "index": 0]]]], "gap": "block"],
]

private func kinds(_ rows: [Served.Session.Row]) -> [String] {
    rows.map {
        switch $0 {
        case .section(let e, let injected, _): return "section:\(e.seq)+\(injected.count)"
        case .item(let e, _): return "item:\(e.seq)"
        case .head(_, _, let open, _): return "head:\(open.map { $0 ? "open" : "folded" } ?? "-")"
        case .activity(_, let es, let open, _, _): return "activity:\(es.count):\(open.map { $0 ? "open" : "folded" } ?? "-")"
        case .older(_, let count, let from, _): return "older:\(count)<\(from)"
        case .text(_, let es, let reply, _, _): return "text:\(es.count)\(reply ? ":reply" : "")"
        case .edits(_, let files, _): return "edits:\(files.count)"
        case .post(_, let p, _, _): return "post:\(p.kind.rawValue)"
        }
    }
}

/// A chat's running turn has its changes where it made them: their card shows only while the person has the turn folded.
@Test func theCardOfARunningTurnIsForWhenItIsFolded() {
    var rows = served.array
    rows[1] = ["kind": "head", "id": -25, "turn": 3, "member": "m1", "running": true, "open": true, "start": 3000, "end": 6000,
               "stats": "", "summary": "", "heading": "Checking the order", "gap": "block"]
    rows[5] = ["kind": "edits", "id": -27, "turn": 3, "files": [["path": "/w/a.js", "added": 2, "removed": 1, "changes": []]], "whileFolded": true, "gap": "block"]
    let shown = { (open: [Int: Bool]) in Served.Session.rows(.array(rows), events: { s in events.first { $0.seq == s } }, open: open) }
    #expect(kinds(shown([:])) == ["section:1+1", "head:open", "activity:2:folded", "activity:1:open", "text:1:reply"])
    #expect(kinds(shown([-25: false])) == ["section:1+1", "head:folded", "text:1:reply", "edits:1"])
    guard case .head(_, let head, _, _) = shown([:])[1] else { Issue.record("no head"); return }
    #expect(head.heading == "Checking the order")
}

/// The older rows of a long turn are one line that says how many they are, and where to ask from; it goes when the turn folds.
@Test func theOlderWorkOfALongTurnIsOneLine() {
    var rows = served.array
    rows[1] = ["kind": "head", "id": -25, "turn": 3, "member": "m1", "running": true, "open": true, "start": 3000, "end": 6000,
               "stats": "", "summary": "", "kept": 6, "gap": "block"]
    rows[2] = ["kind": "older", "id": -29, "turn": 3, "count": 70, "from": 4, "fold": true, "gap": "line"]
    let shown = { (open: [Int: Bool]) in kinds(Served.Session.rows(.array(rows), events: { s in events.first { $0.seq == s } }, open: open)) }
    #expect(shown([:]) == ["section:1+1", "head:open", "older:70<4", "activity:1:open", "text:1:reply", "edits:1"])
    #expect(shown([-25: false]) == ["section:1+1", "head:folded", "text:1:reply", "edits:1"])
}

/// Reading further up, the view is asked for from where it starts now, and from what the person asked to see above that; back at the
/// newest, for the newest alone.
@Test @MainActor func aViewKeepsTheRowsBeingRead() {
    let run = RecordModel(id: "long", owner: .run, store: testStore), lead = SessionTarget.member("lead")
    let head: JSON = ["kind": "head", "id": -25, "turn": 3, "running": true, "open": true, "start": 0, "end": 0, "stats": "", "summary": "", "kept": 90, "gap": "none"]
    run.show(view: Served.Record(["run": ["status": "running", "goal": "x"], "sessions": ["member:lead": ["events": [], "rows": [head]]]], events: []))
    #expect(!run.viewPath(lead, until: nil).contains("from="))
    run.away(lead)
    #expect(run.viewPath(lead, until: nil).hasSuffix("&from=90"))
    run.showOlder(from: 30, in: lead)
    #expect(run.viewPath(lead, until: nil).hasSuffix("&from=30,90"))
    run.release(lead)
    #expect(!run.viewPath(lead, until: nil).contains("from="))
}

/// Rows that rush by are built as far as they are seen; rows that come as they are read are all there.
@Test func rowsThatRushByAreBuiltAsFarAsTheyAreSeen() {
    let rows = { (apart: Int) in
        (1...40).map { Served.Session.Row.item(Event(["seq": JSON($0), "ts": JSON($0 * apart), "type": "tool.call", "actor": "lead", "text": "", "data": [:]]), gap: .line) }
    }
    #expect(SessionWindow.rushes(rows(3)))
    #expect(!SessionWindow.rushes(rows(500)))
    #expect(!SessionWindow.rushes(Array(rows(3).prefix(30))), "a few at once are no rush")
    #expect(SessionWindow.fit(60, content: 6000, view: 700) == 20)
    #expect(SessionWindow.fit(20, content: 480, view: 700) == 60, "all of the batch where the rows are low")
    #expect(SessionWindow.fit(0, content: 0, view: 700) == SessionWindow.batch)
}

/// The group's posts come in the lead's rows as the server put them, and never fold with a turn;
/// the topics, who is at work and what waits on the person decode beside them.
@Test func groupPostsDecodeInPlaceAndBesideTheRows() {
    let events = (1...6).map { Event(["seq": .number(Double($0)), "ts": .number(Double($0) * 1000), "type": "member.message", "actor": "lead", "text": "", "data": ["text": "x"]]) }
    let post: JSON = ["seq": 2, "ts": 2000, "kind": "dispatch", "by": "lead", "group": true, "title": "派了 2 件事",
                      "subtasks": [["id": "T1", "scope": ""], ["id": "T2", "scope": "依赖 T1"]], "you": false]
    let ask: JSON = ["seq": 5, "ts": 5000, "kind": "ask", "by": "lead", "subtask": "T2", "group": true, "asked": ["key": "q1", "code": "#4", "by": "lead", "line": "负责人问你", "text": "上限多少？", "you": true], "you": true]
    let rows: JSON = [
        ["kind": "head", "id": -9, "turn": 1, "member": "lead", "running": false, "open": false, "start": 0, "end": 0, "stats": "", "summary": "工作了 1 分", "gap": "none"],
        ["kind": "post", "id": -20, "post": post, "gap": "round"],
        ["kind": "activity", "id": -26, "events": [3, 4], "open": .null, "summary": "", "turn": 1, "fold": true, "gap": "block"],
        ["kind": "post", "id": -44, "post": ask, "gap": "round"],
    ]
    let shown = Served.Session.rows(rows, events: { s in events.first { $0.seq == s } }, open: [:])
    #expect(kinds(shown) == ["head:folded", "post:dispatch", "post:ask"], "the folded turn's work is left out, the posts stay")
    guard case .post(let id, let p, _, _) = shown[1] else { Issue.record("no post"); return }
    #expect(id == -20 && p.subtasks.map(\.id) == ["T1", "T2"] && p.subtasks[1].scope == "依赖 T1" && p.group)
    let feed = Feed(["topics": ["T2": [ask]], "mentions": [-44]])
    guard case .asked(let asked)? = feed.topics["T2"]?.first?.drawn else { Issue.record("the question"); return }
    #expect(asked.key == "q1" && asked.code == "#4" && asked.you && feed.topics["T2"]?.first?.you == true)
    #expect(feed.mentions == [-44])
}

/// A folded turn leaves out what folds with it; opening it shows its work, a group as it starts or
/// as the person left it.
@Test func thePersonsClicksApplyToTheServedRows() {
    let find = { (seq: Int) in events.first { $0.seq == seq } }
    #expect(kinds(Served.Session.rows(served, events: find, open: [:])) == ["section:1+1", "head:folded", "text:1:reply", "edits:1"])
    #expect(kinds(Served.Session.rows(served, events: find, open: [-25: true])) == ["section:1+1", "head:open", "activity:2:folded", "activity:1:open", "text:1:reply", "edits:1"])
    #expect(kinds(Served.Session.rows(served, events: find, open: [-25: true, -26: true, -50: false])) == ["section:1+1", "head:open", "activity:2:open", "activity:1:folded", "text:1:reply", "edits:1"])
    let rows = Served.Session.rows(served, events: find, open: [:])
    #expect(rows.map(\.gap) == [.none, .block, .block, .block])
    guard case .head(_, let head, _, _) = rows[1], case .edits(_, let files, _) = rows[3] else { Issue.record("rows"); return }
    #expect(head.running && head.stats == "运行 1 条命令" && head.step == 6)
    #expect(files[0].changes == [.init(seq: 4, index: 0)])
}

/// What sits beside a conversation reads back as served.
@Test func whatSitsBesideAConversationReadsBack() throws {
    let j: JSON = ["events": [1, 5], "composer": "managed", "open": true, "busy": true, "working": true,
                   "plan": [["content": "读", "status": "completed", "over": true], ["content": "补", "status": "skipped", "over": true], ["content": "改", "status": "in_progress", "over": false]], "planLeft": true,
                   "controls": [["id": "mode", "name": "模式", "via": "mode", "current": "full", "label": "模式：full", "options": [["value": "ask", "name": "ask"], ["value": "full", "name": "full"]]]],
                   "usage": ["percent": 25, "meter": "25%", "labels": "本会话 上下文 25%", "help": "h"],
                   "git": "Git 仓库 /a", "notes": ["1": ["note": " · 接上原会话", "git": "Git 仓库 /a"]],
                   "pending": [["id": "m1", "text": "先别改", "delivery": "queued", "label": "排队"]], "requests": [["key": "a-1", "row": 5], ["key": "i-1"]], "rows": served]
    // Picked out of the run's events in one pass, as the state does for every session.
    let s = try #require(Served.Record.infos(["member:lead": j], events: events)["member:lead"])
    #expect(s.evs.map(\.seq) == [1, 5] && s.busy && s.working && s.composer == .managed)
    #expect(s.plan.map(\.content) == ["读", "补", "改"] && s.plan.map(\.over) == [true, true, false] && s.planLeft && s.controls[0].label == "模式：full" && s.controls[0].options.count == 2)
    #expect(s.usage?.meter == "25%" && s.git == "Git 仓库 /a" && s.notes[1]?.note == " · 接上原会话")
    #expect(s.pending.map(\.delivery) == [.queued] && s.requests.map(\.key) == ["a-1", "i-1"])
    #expect(s.requests.map(\.row) == [5, nil], "the row a request is about, when the server names one")
}

/// What runs in the background reads back as served, each command's last lines from the live previews; a
/// session with nothing there has no strip.
@Test func whatRunsInTheBackgroundReadsBack() throws {
    let j: JSON = ["events": [], "background": ["title": "2 个命令在后台运行", "commands": [["id": "b1", "command": "npm run dev", "since": 1000, "canStop": true], ["id": "b2", "command": "tail -f a", "since": 2000, "canStop": false]]]]
    let infos = Served.Record.infos(["member:lead": j, "member:m1": ["background": .null]], events: [])
    let b = try #require(infos["member:lead"]?.background)
    #expect(b.title == "2 个命令在后台运行" && b.commands.map(\.id) == ["b1", "b2"] && b.commands.map(\.command) == ["npm run dev", "tail -f a"])
    #expect(b.commands.map(\.since) == [1000, 2000] && b.commands.map(\.canStop) == [true, false])
    #expect(infos["member:m1"]?.background == nil)
    #expect(LivePreview(["background": ["b1": "ready\nGET /"]]).background == ["b1": "ready\nGET /"])
}

/// The composer's suggestions: the arrows wrap, ↩ takes the row's completion and puts the caret where it goes
/// on, Esc closes the list until the draft changes.
@Test func theSuggestionKeysMoveTakeAndClose() {
    let picker = SuggestionPicker()
    var draft = "/re", caret: DraftCaret?
    let text = Binding(get: { draft }, set: { draft = $0 }), at = Binding(get: { caret }, set: { caret = $0 })
    #expect(!picker.handle(.down, draft: text, caret: at), "nothing open")
    let offered = Served.Session.Suggestions(["rows": [["label": "/review", "detail": "", "completion": "/review ", "caret": 8],
                                                    ["label": "/rename", "detail": "", "group": "Agent 命令", "completion": "/rename ", "caret": 8]],
                                           "ghost": .null], before: "/re")
    picker.show(offered.rows, waiting: false, draft: text, caret: at)
    #expect(offered.rows[1].group == "Agent 命令" && offered.ghost == nil)
    #expect(picker.handle(.up, draft: text, caret: at) && picker.index == 1)
    #expect(picker.handle(.accept, draft: text, caret: at) && draft == "/rename " && caret == DraftCaret("/rename ", at: 8))
    #expect(picker.handle(.dismiss, draft: text, caret: at) && !picker.open(for: draft))
    #expect(picker.open(for: "/ren"))
}

/// A list offered a letter ago stays in view for the word as it goes on, and ↩ then takes the first of what
/// there is for it, not of what there was.
@Test func aListOfALetterAgoIsNotTakenFrom() {
    let was = Served.Session.Suggestions(["rows": [["label": "@app/", "completion": "看 @app/ 好", "caret": 7]]], before: "看 @", after: " 好")
    let here = { (before: String) in DraftCaret(before + " 好", at: (before as NSString).length) }
    #expect(was.fits("看 @ 好", at: here("看 @")) && !was.fits("看 @ 好", at: nil), "only where the caret was")
    #expect(was.leads(to: "看 @ma 好", at: here("看 @ma")) && !was.fits("看 @ma 好", at: here("看 @ma")))
    for other in ["看 @a b", "看 一", "写 @"] { #expect(!was.leads(to: other + " 好", at: here(other)), "\(other)") }

    let picker = SuggestionPicker()
    var draft = "看 @ma 好", caret: DraftCaret? = here("看 @ma")
    let text = Binding(get: { draft }, set: { draft = $0 }), at = Binding(get: { caret }, set: { caret = $0 })
    picker.show(was.rows, waiting: true, draft: text, caret: at)
    #expect(picker.handle(.accept, draft: text, caret: at) && draft == "看 @ma 好", "it waits")
    let now = Served.Session.Suggestions(["rows": [["label": "@main.rs", "completion": "看 @main.rs 好", "caret": 11]]], before: "看 @ma", after: " 好")
    picker.show(now.rows, waiting: false, draft: text, caret: at)
    #expect(draft == "看 @main.rs 好" && caret?.at == 11)
    picker.show([], waiting: false, draft: text, caret: at)
    #expect(!picker.handle(.accept, draft: text, caret: at))
}

/// ↩ on a list that turns out to have nothing for the word does what it does without one; Tab has nothing to do, and a
/// draft written on meanwhile is not sent for it, nor anything put in it.
@Test func returnOnAListWithNothingIsTheFields() {
    let picker = SuggestionPicker(), was = Served.Session.Suggestions(["rows": [["label": "@app/", "completion": "@app/", "caret": 5]]], before: "@")
    var draft = "", sent: [String] = [], caret: DraftCaret?
    let text = Binding(get: { draft }, set: { draft = $0 }), at = Binding(get: { caret }, set: { caret = $0 })
    func answered(_ key: ComposerNav, writes: String = "", _ rows: [Served.Session.Suggestions.Row]) -> String {
        draft = "@nobody"
        picker.show(was.rows, waiting: true, draft: text, caret: at)
        #expect(picker.handle(key, draft: text, caret: at, enter: { sent.append(draft) }))
        draft += writes
        picker.show(rows, waiting: false, draft: text, caret: at)
        return draft
    }
    #expect(answered(.enter, []) == "@nobody" && sent == ["@nobody"])
    #expect(answered(.accept, []) == "@nobody" && sent.count == 1)
    #expect(answered(.enter, writes: " 好", []) == "@nobody 好" && sent.count == 1)
    #expect(answered(.enter, writes: " 好", was.rows) == "@nobody 好" && sent.count == 1)
    #expect(answered(.enter, was.rows) == "@app/" && sent.count == 1)
}

/// The run's diff, what a delivery hands over and live previews read back as served; a diff
/// output says whose changes it holds.
@Test func diffsDocumentsAndPreviewsReadBack() {
    let file = DiffFile(["id": 0, "path": "pay.js", "added": 1, "removed": 1, "untracked": false, "hunks": [
        ["id": 0, "header": "@@ -1 +1 @@", "lines": [["id": 1, "kind": "removed", "text": "a", "old": 1, "new": .null],
                                                    ["id": 2, "kind": "added", "text": "b", "old": .null, "new": 1]]]]])
    let lines = file.hunks?.first?.lines ?? []
    #expect(lines.map(\.kind) == [.removed, .added] && lines[1].new == 1 && lines[0].new == nil)
    // A big diff's list leaves a file's hunks out (null) and says how much it holds.
    let later = DiffFile(["id": 9, "path": "gen.js", "added": 3000, "removed": 0, "lines": 3000, "cut": 0, "untracked": true, "hunks": .null])
    #expect(later.hunks == nil && later.lines == 3000)
    let list = DiffList(["files": [["id": 0, "path": "a"]], "total": 200_000, "matched": 200_000])
    #expect(list.heading(searching: false) == L.text("\(L.text("\(200_000) 个文件"))，列出前 \(1) 个"))
    let st = Served.Record(["diffs": ["4": [["path": "/w/a.js", "added": 1, "removed": 0, "lines": [["mark": "+", "text": "x"]]]]],
                       "page": ["inspector": ["delivered": [["path": "/w/PRD.md", "name": "PRD.md", "dir": "~/w"]],
                                              "written": [["path": "/w/r/FINAL_REPORT.md", "name": "FINAL_REPORT.md", "dir": "~/w/r"]]]]], events: [])
    #expect(st.diffs[4]?[0].lines.map(\.mark) == ["+"])
    #expect(st.page.delivered == [RunDoc(["path": "/w/PRD.md", "name": "PRD.md", "dir": "~/w"])] && st.page.delivered[0].dir == "~/w")
    // What the agents wrote shows before any delivery, as the server lists it.
    #expect(st.page.written.map(\.name) == ["FINAL_REPORT.md"])
    let p = LivePreview(["text": "正在写", "thought": "", "tools": ["c1": ["title": "pytest", "tool": "execute", "input": "", "output": "1 passed", "status": "in_progress"]]])
    #expect(p.text == "正在写" && p.tools["c1"]?.output == "1 passed")
    let run = Output(["name": "run-1.diff", "kind": "run_changes", "seq": 1, "by": "janus"])
    #expect(run.isDiff && run.ofRun)
}

/// A member's card says what it is responsible for and how it runs, as the view words it; the
/// person and Janus have none.
@Test func aMembersCardSaysItsDutyAndSetup() {
    let line = MemberLine(["id": "m1", "setup": "Claude · 默认模型 · high · Bypass permissions", "pill": ["text": "", "tone": "gray"]])
    #expect(line.setup == "Claude · 默认模型 · high · Bypass permissions")
    let m: JSON = ["id": "m1", "name": "何嘉言", "duty": "负责三表分析"]
    let w = RecordModel.Who(id: "m1", name: "何嘉言", agentName: "Claude", model: "", lead: false, m: m, person: Person(id: "m1", name: "何嘉言"), setup: line.setup)
    #expect(w.duty == "负责三表分析")
    let none = RecordModel.Who(id: "janus", name: "Janus", agentName: "", model: "", lead: false, m: .null, person: Person(id: "janus", name: "Janus"))
    #expect(none.duty.isEmpty && none.setup.isEmpty)
}

/// A reply being written splits where its last block starts, outside a code block: the blocks it
/// finished, parsed once, and the one it is writing.
@Test func aStreamingReplySplitsWhereItsFinishedParagraphsEnd() {
    func read(_ text: String) -> [[MDDoc.Node]] { let (done, writing) = MDDoc.Growing().read(text); return [done, writing] }
    #expect(read("第一段。\n\n第二段写到一半") == [[.para("第一段。")], [.para("第二段写到一半")]])
    #expect(read("只有一段") == [[], [.para("只有一段")]])
    // A blank line inside a code block still being written is not a paragraph's end.
    let text = "看这段：\n\n```python\nx = 1\n\ny = 2", code = MDDoc.Node.code(lang: "python", text: "x = 1\n\ny = 2")
    #expect(read(text) == [[.para("看这段：")], [code]])
    #expect(read(text + "\n```\n\n后面") == [[.para("看这段："), code], [.para("后面")]])
}

/// An opening conversation builds its newest rows first, a step a frame up to the batch; rows
/// the person loaded (or a row the status goes to) are built whatever the step.
@Test func anOpeningConversationBuildsItsNewestRowsFirst() {
    let ids = Array(1...200)
    #expect(SessionWindow.start(ids, from: nil, step: 0) == 200 - SessionWindow.steps[0])
    #expect(SessionWindow.start(ids, from: nil, step: 1) == 200 - SessionWindow.steps[1])
    #expect(SessionWindow.start(ids, from: nil) == 200 - SessionWindow.batch)
    #expect(SessionWindow.start(ids, from: 51, step: 0) == 50)
    // Scrolled away while it opened: the rows built stay as they are, none put above.
    #expect(SessionWindow.start(ids, from: 197, step: 0) == 196 && SessionWindow.start(ids, from: 197) == 196)
    #expect(SessionWindow.start(Array(1...3), from: nil, step: 0) == 0)
}

/// A reply and a result the summary shows in brief read back with their opening, closed until the
/// person opens them; a click opens one whole and leaves the other as it was.
@Test func repliesAndResultsInBriefOpenOnAClick() {
    let reply = Event(["seq": 9, "ts": 1, "type": "member.message", "actor": "lead", "text": "", "data": ["text": "很长的回复"]])
    let served: JSON = [
        ["kind": "text", "id": 9, "events": [9], "reply": true, "summary": "开头一段", "open": false, "gap": "none"],
        ["kind": "post", "id": -100, "post": ["seq": 12, "kind": "result", "by": "m1", "text": "列好了"], "open": false, "gap": "round"],
        ["kind": "text", "id": 13, "events": [9], "reply": true, "gap": "none"],
    ]
    let rows = { (open: [Int: Bool]) in Served.Session.rows(served, events: { $0 == 9 ? reply : nil }, open: open) }
    guard case .text(_, _, _, let text?, _) = rows([:])[0], case .post(_, _, let post?, _) = rows([:])[1],
          case .text(_, _, _, nil, _) = rows([:])[2] else { Issue.record("rows"); return }
    #expect(text == .init(text: "开头一段", open: false))
    #expect(post == .init(text: nil, open: false), "a short result hides only its checks and lines")
    guard case .text(_, _, _, let opened?, _) = rows([9: true])[0], case .post(_, _, let still?, _) = rows([9: true])[1] else {
        Issue.record("clicked"); return
    }
    #expect(opened.open && !still.open)
}

/// A folded group's calls are not in the view until it is opened: its own line still shows, and
/// the rows the person opened are what the view is asked to bring the calls of.
@Test func aFoldedGroupShowsItsLineBeforeItsCallsCome() {
    let served: JSON = [["kind": "activity", "id": -42, "events": [5, 6], "open": false, "summary": "运行 2 条命令", "turn": 3, "fold": true, "gap": "none"]]
    let rows = Served.Session.rows(served, events: { _ in nil }, open: [:])
    guard case .activity(let id, let events, let open, let summary, _)? = rows.first else { Issue.record("no group"); return }
    #expect(id == -42 && events.isEmpty && open == false && summary == "运行 2 条命令")
    #expect(RecordModel.opened([-42: true, -9: false, 7: true]) == [-42, 7])
    #expect(RecordModel.opened(nil).isEmpty)
}

/// An opening conversation stops building once its rows fill the view twice over; a group of calls
/// shows its newest few, all of them when only a couple more.
@Test func anOpeningConversationStopsOnceItFillsTheView() {
    #expect(SessionWindow.fills(content: 1800, view: 900) && !SessionWindow.fills(content: 1799, view: 900))
    #expect(!SessionWindow.fills(content: 500, view: 0), "no view yet")
    #expect(ActivityRow.hidden(312, all: false) == 306 && ActivityRow.hidden(312, all: true) == 0)
    #expect(ActivityRow.hidden(8, all: false) == 0 && ActivityRow.hidden(9, all: false) == 3)
}

/// A live preview goes in with the view that covers its event, and gives way to its record with
/// the view that holds the record, by the view's own `seq`: a view the app asked for before the
/// record's event reached it, worked out after the record was written, already holds the record.
/// Counted from the asking, the record and the preview were drawn together until the next read,
/// and the conversation jumped back when the preview went (chats, while an agent worked).
@MainActor @Test func aPreviewGivesWayInTheViewThatHoldsItsRecord() {
    let run = RecordModel(id: "previews", owner: .run, store: testStore)
    run.received(live: ["seq": 10, "previews": ["member:lead": ["text": "写到一半"]]])
    #expect(run.preview["member:lead"] == nil, "the view shown covers no event 10 yet")
    run.show(view: Served.Record(["seq": 10]))
    #expect(run.preview["member:lead"]?.text == "写到一半")
    // The text went on record as event 12: the preview stays until a view holds it.
    run.received(live: ["seq": 12, "previews": ["member:lead": .null]])
    run.show(view: Served.Record(["seq": 11]))
    #expect(run.preview["member:lead"]?.text == "写到一半")
    run.show(view: Served.Record(["seq": 12]))
    #expect(run.preview["member:lead"] == nil)
}
