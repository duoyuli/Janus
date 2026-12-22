import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusPeople
@testable import JanusPlatform
@testable import JanusSolos
@testable import JanusState
@testable import JanusWire
import Testing

// The run's state is the server's (`GET /api/runs/{id}/view`, `backend/crates/janus-view/src/lib.rs`); what it
// works out is tested there. These tests read the served shape and the app's own display code.

extension Served.Record {
    /// A served view that brings `events` (`events=1`), as the run page asks for it.
    init(_ j: JSON, events: [Event]) {
        var j = j
        j["events"] = .array(events.map(\.raw))
        self.init(j)
    }
}

/// Builds an event log the way the orchestrator records one.
private struct Log {
    var events: [Event] = []
    mutating func add(_ type: String, actor: String = "janus", to: String? = nil, subtask: String? = nil, attempt: Int? = nil, text: String = "", data: JSON = [:]) {
        var j: JSON = ["seq": JSON(events.count + 1), "ts": JSON(1_000_000 + events.count * 1000), "type": JSON(type), "actor": JSON(actor), "text": JSON(text), "data": data]
        if let to { j["to"] = JSON(to) }
        if let subtask { j["subtask"] = JSON(subtask) }
        if let attempt { j["attempt"] = JSON(attempt) }
        events.append(Event(j))
    }
}

/// A subtask as the view serves it.
private func servedSubtask(_ id: String, agent: String = "m1", status: String = "running", _ more: [String: JSON] = [:]) -> JSON {
    var t: JSON = ["id": JSON(id), "title": JSON(id), "member": JSON(agent), "status": JSON(status), "deps": [], "accept": [], "attempts": [], "checks": []]
    for (k, v) in more { t[k] = v }
    return t
}

/// The served view reads back as the run page uses it: subtasks in board order, each session's turn,
/// the requests by what they belong to, the deliveries, and each conversation's events and composer.
@Test func theServedViewReadsBack() {
    var log = Log()
    log.add("run.created", actor: "user", data: ["goal": "g"])
    log.add("member.message", actor: "m1", subtask: "T2", data: ["text": "在做"])
    let view: JSON = [
        "run": ["status": "delivered", "goal": "g", "kind": "goal", "start": 1_000_000, "merged": true],
        "subtasks": [servedSubtask("T2", ["session": ["person": true, "idle": true], "attemptLabel": "第 2 次尝试"]), servedSubtask("T1", status: "succeeded")],
        "inbox": [["kind": "approval", "key": "a-1", "seq": 9, "subtask": "T2", "member": "m1", "d": ["command": "rm"]],
                  ["kind": "session", "key": "", "seq": 10, "member": "lead", "d": [:], "session": "member:lead"]],
        "msgs": [["id": "m9", "text": "顺便", "by": "user", "to": "lead", "seq": 7, "images": [], "delivery": "steer", "deliveredSeq": 8]],
        "deliveries": [["d": ["summary": "完成"], "seq": 11, "n": 1, "since": 0, "accepted": .null]],
        "board": ["pending": [["key": "o9approval", "kind": "approval", "seq": 9, "you": true, "title": "「m1」等你拍板", "text": "rm", "sub": "T2 · T2", "label": "等你审批",
                            "subtasks": ["T2"], "members": ["m1"], "actions": [["label": "允许一次", "help": "", "prominent": true, "body": ["type": "approve", "key": "a-1"]]]]]],
        "review": ["stage": "blocked", "conflict": true, "full": true, "tone": "amber", "mergeWaits": true, "signals": [["source": "lead", "kind": "decision", "text": "要不要发版？", "subtask": .null]], "requests": [["seq": 5, "text": "再改"]]],
        "sessions": ["subtask:T2": ["events": [2], "open": true, "human": true, "idle": true, "converse": false, "chat": false, "composer": "human"]],
        "seq": 11,
    ]
    let st = Served.Record(view, events: log.events)
    #expect(st.order == ["T2", "T1"] && st.subtasks["T2"]?.human == true && st.subtasks["T2"]?.idle == true && st.subtasks["T1"]?.live == false)
    #expect(st.subtasks["T2"]?.attemptLabel == "第 2 次尝试" && st.subtasks["T1"]?.attemptLabel == nil, "which attempt it is on is the server's line, absent on a first")
    #expect(st.run.status == .delivered && st.run.merged && st.latestDelivery?.d["summary"] == "完成")
    #expect(st.inbox.map(\.ref) == [.decision("a-1"), .session(.member("lead"))])
    #expect(st.msgs["m9"]?.delivery == .steer)
    #expect(st.board.pending.first?.actions.first?.body["key"] == "a-1")
    #expect(st.review?.stage == .blocked(conflict: true) && st.review?.requests.map(\.text) == ["再改"])
    let s = st.session(.subtask("T2"))
    #expect(s.evs.map(\.seq) == [2] && s.composer == .human(idle: true))
    #expect(st.session(.member("nobody")).composer == .ended, "a conversation the server did not serve takes nothing")
}

/// A running turn's quiet is the server's (`quiet`): the header says nothing before `from`, then
/// the server's words and how long since `since`; a busy session the server marks no quiet has none.
@Test func aQuietTurnReadsAsServed() {
    let st = Served.Record(["sessions": ["member:lead": ["events": [], "busy": true,
                                                    "quiet": ["since": 1_000_000, "from": 1_020_000, "text": "没有新输出", "help": "在想"]],
                                    "subtask:T1": ["events": [], "busy": true]]], events: [])
    let quiet = st.session(.member("lead")).quiet
    #expect(quiet?.line(at: 1_019_999) == nil, "not before the server says")
    #expect(quiet?.line(at: 1_025_000) == "没有新输出 · \(L.dur(25_000))" && quiet?.help == "在想")
    #expect(st.session(.subtask("T1")).quiet == nil, "a busy turn waiting on the person is not quiet")
}

/// A subtask's evidence reads as the server pairs and counts it, its independent verifier apart with
/// its own conclusion; a completed negative review is not an approval.
@Test func aSubtasksEvidenceAndItsVerifierReadAsServed() throws {
    // Each line once, by place; the rows, the verification and the result's checks name them.
    let st = Served.Record(["subtasks": [servedSubtask("T2", status: "succeeded", ["checks": [["criterion": "测试通过", "passed": true, "method": "test", "evidence": "ok"]], "risks": ["没有覆盖负数"]])],
                       "checkMethods": [["text": "测试", "tone": "green", "icon": "checkmark.seal", "help": "h"],
                                        ["text": "未核对", "tone": "gray", "icon": "minus.circle", "help": "h"],
                                        ["text": "命令", "tone": "blue", "icon": "terminal", "help": "h"]],
                       "checkLines": [["mark": "passed", "method": 0, "criterion": "测试通过", "evidence": "", "noEvidence": "没有给出证据", "folds": false, "voice": "v"],
                                      ["mark": "unchecked", "method": 1, "criterion": "有保护", "evidence": "", "folds": false, "voice": "v"],
                                      ["mark": "failed", "method": 2, "criterion": "边界通过", "evidence": "panic", "folds": false, "voice": "v"]],
                       "checks": ["4": [0]],
                       "evidence": ["T2": ["criteria": 2, "passed": 1, "counts": "测试 1 条", "reminders": [],
                                           "rows": [["n": 1, "line": 0], ["n": 2, "line": 1]],
                                           "verifications": [["subtask": "V1", "status": "succeeded", "verdict": "rejected", "verdictPill": ["text": "判定：需要修改", "tone": "red"], "passed": false, "lines": [2]]]]]],
                      events: [])
    #expect(st.subtasks["T2"]?.checks.first?["method"].str == "test" && st.subtasks["T2"]?.risks == ["没有覆盖负数"])
    let e = try #require(st.evidence["T2"])
    #expect(e.rows.map(\.n) == [1, 2] && e.rows[1].line.mark == .unchecked, "a criterion nothing answered keeps its row")
    #expect(e.rows[0].line.method == CheckView.Method(text: "测试", tone: .green, icon: "checkmark.seal", help: "h") && e.rows[0].line.noEvidence == "没有给出证据")
    let v = try #require(e.verifications.first)
    #expect(v.subtask == "V1" && v.verdictPill?.0 == "判定：需要修改" && v.verdictPill?.1 == .red && !v.passed, "completed negative review is not an approval, its verdict shown as the server words it")
    #expect(v.checks.first?.method.text == "命令" && v.checks.first?.mark == .failed, "a verifier's checks are the lines the server wrote")
    #expect(st.checks[4] == [e.rows[0].line], "the result's checks and the subtask's first row are the same line")
}

/// A run's row shows the label the server wrote (whether it is at work is the server's `active`).
@Test func aRunRowShowsTheServedLabel() {
    #expect(runLabel(["label": ["text": "排队中 · 第 2 位", "tone": "gray"]]) == ("排队中 · 第 2 位", .gray))
    #expect(runLabel([:]).1 == .gray)
}

/// When a Loop looks, what it asked for and who gets what it finds read as the server words them,
/// times included: the app writes none of them in this Mac's time zone.
@Test func aLoopReadsAsTheServerWordsIt() {
    let paused: JSON = ["scheduleText": "每 2 小时", "pill": ["text": "已暂停", "tone": "gray"], "wakes": .null,
                        "by": ["employee": "a"], "to": .null, "toName": "只告诉我"]
    #expect(LoopText.when(paused) == L.text("\("每 2 小时")，\("已暂停")"), "with no next time, what it is doing instead")
    #expect(LoopText.asked(paused) == nil)
    #expect(LoopText.to(paused) == "只告诉我")
    let asked: JSON = ["scheduleText": "每小时", "pill": ["text": "摸鱼中", "tone": "gray"], "wakes": "明天 09:00 开工",
                       "asked": ["at": 1, "why": "等 CI", "text": "它约了 明天 09:00 再看一次：等 CI"],
                       "by": ["employee": "a"], "to": ["preset": "dev"], "toName": "产品研发"]
    #expect(LoopText.when(asked) == L.text("\("每小时")，\("明天 09:00 开工")"))
    #expect(LoopText.asked(asked) == "它约了 明天 09:00 再看一次：等 CI")
    #expect(LoopText.to(asked) == L.text("交给 \("产品研发")"))
    let own: JSON = ["by": ["employee": "a"], "to": ["employee": "a"], "toName": "值班的人自己开一个"]
    #expect(LoopText.to(own) == "值班的人自己开一个", "whoever watches is not named again")
}


@Test func jsonParsesBooleansAndNumbersApart() throws {
    let j = try JSON.parse(Data(#"{"a":true,"b":1,"c":1.5,"d":"x","e":null,"f":[1,"y"]}"#.utf8))
    #expect(j["a"] == .bool(true))
    #expect(j["b"].int == 1)
    #expect(j["b"].str == "1")
    #expect(j["c"].double == 1.5)
    #expect(j["d"].str == "x")
    #expect(j["e"].isNull)
    #expect(j["f"].array.count == 2)
    #expect(!JSON.string("").truthy && JSON.string("x").truthy)
}

@Test func homePathsReadWithATilde() {
    #expect(L.tilde("/Users/someone/repo") == "~/repo")
}

@Test func markdownProse() {
    func item(_ s: String) -> MDDoc.Item { .init(checked: nil, blocks: [.para(s)]) }
    #expect(MD.blocks("结论：\n\n- 甲\n- 乙\n# 标题") == [.para("结论："), .list(ordered: false, start: 0, items: [item("甲"), item("乙")]), .heading(level: 1, text: "标题")])
    // A list sent on one line is split; a message with line breaks is left as written.
    #expect(MD.blocks("改了： - 甲 - 乙") == [.para("改了："), .list(ordered: false, start: 0, items: [item("甲 - 乙")])])
    #expect(MD.prose("改了： - 甲\n下一行") == "改了： - 甲\n下一行")
    // Parsed once, then served from the cache.
    #expect(MD.blocks("改了： - 甲 - 乙") == MDDoc.parse("改了：\n- 甲 - 乙"))
    // An agent's reply: a table right under a heading and a fenced command render as blocks,
    // not as one paragraph of pipes and backticks.
    let reply = """
    已按你的要求处理。
    ## 1. 分支与提交
    | 仓库 | 分支 |
    |---|---|
    | biz-knowledge | `feature/route-p0` |
    这些分支都从各自 master 创建。
    ```bash
    cd biz-knowledge
    git push origin feature/route-p0
    ```
    """
    #expect(MD.blocks(reply) == [
        .para("已按你的要求处理。"),
        .heading(level: 2, text: "1. 分支与提交"),
        .table(header: ["仓库", "分支"], align: [.leading, .leading], rows: [["biz-knowledge", "`feature/route-p0`"]]),
        .para("这些分支都从各自 master 创建。"),
        .code(lang: "bash", text: "cd biz-knowledge\ngit push origin feature/route-p0"),
    ])
}

@Test func everyStatusTheServerSendsIsACase() {
    let scheduler = ["pending", "running", "blocked", "succeeded", "failed", "cancelled", "skipped_by_decision"]
    let derived = ["ready", "assigned", "verifying", "verification_failed", "waiting_for_input", "waiting_for_approval"]
    for s in scheduler + derived { #expect(SubtaskStatus(rawValue: s) != nil, "\(s)") }
    let runs = ["queued", "starting", "running", "delivered", "accepted", "cancelled", "failed", "interrupted"]
    for s in runs { #expect(RunStatus(s) != .unknown, "\(s)") }
    #expect(RunStatus("idle") == .unknown)
}

/// Changing one thing of a project keeps the rest as it was: who its work goes to, its folder, who keeps its memory.
@Test func changingAProjectKeepsTheRest() {
    let project = Project(["id": "w", "name": "商城", "path": "/tmp/shop", "who": ["preset": "dev"], "sharedContext": "旧的", "aboutYou": true, "keeper": ["agent": "a"]])
    let body = project.body { $0["sharedContext"] = "新的" }
    #expect(body["sharedContext"] == "新的")
    for k in ["id", "name", "path", "who", "aboutYou", "keeper"] { #expect(body[k] == project.json[k], "\(k)") }
}

/// An installed app does not use a Janus service of another release (its data upgrade has not run);
/// an app run from source uses whatever runs.
@Test func aServiceOfAnotherReleaseIsStale() {
    #expect(!Backend.isStale(server: "2026.11.19", app: "2026.11.19"))
    #expect(Backend.isStale(server: "2026.11.18.3", app: "2026.11.19"))
    #expect(Backend.isStale(server: "0.1.0", app: "2026.11.19"), "a service from source")
    #expect(Backend.isStale(server: nil, app: "2026.11.19"), "a service too old to say its version")
    #expect(!Backend.isStale(server: "0.1.0", app: "0"), "the app from source")
}

/// People who installed Janus never run `just`: only an app run from source names developer
/// commands and variables on its start pages.
@MainActor @Test func onlyAnAppFromSourceNamesDeveloperCommands() {
    let developer = ["just ", "JANUS_"]
    let installed = [Backend.missingServer(fromSource: false), Backend.badAddress("x:1", config: "/h/config.toml", fromSource: false)].map(\.line)
    for text in installed { #expect(!developer.contains { text.contains($0) }, "\(text)") }
    #expect(installed[1].contains("/h/config.toml"))
    #expect(Backend.missingServer(fromSource: true).fix.contains("just install"))
    #expect(Backend.badAddress("x:1", config: "/h/config.toml", fromSource: true).fix.contains("JANUS_ADDR"))
}

/// A Janus runs only while it holds the lock on janus.pid. The file a stopped one left behind can
/// name a live process (its pid reused after a restart of the Mac); that is no Janus.
@Test func onlyTheLockOnThePidFileSaysAJanusRuns() throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("janus-lock-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: dir) }
    let pidFile = dir.appendingPathComponent("janus.pid")
    #expect(Backend.lockHolder(pidFile) == nil, "no file")

    let live = getpid()
    try "\(live)".write(to: pidFile, atomically: true, encoding: .utf8)
    #expect(kill(live, 0) == 0)
    #expect(Backend.lockHolder(pidFile) == nil, "a live pid left behind, nobody holds the lock")

    let fd = open(pidFile.path, O_RDWR)
    defer { close(fd) }
    #expect(flock(fd, LOCK_EX | LOCK_NB) == 0)
    #expect(Backend.lockHolder(pidFile) == live, "the lock is held")
    flock(fd, LOCK_UN)
    #expect(Backend.lockHolder(pidFile) == nil, "the lock went with its holder")
}

/// The form writes its common schedules as cron expressions (the server reads them back into the
/// same shape, `loops/words.rs`).
@Test func aLoopsFormWritesItsScheduleAsCron() {
    #expect(LoopSchedule.minutes(15).cron == "*/15 * * * *")
    #expect(LoopSchedule.hours(1).cron == "0 * * * *" && LoopSchedule.hours(6).cron == "0 */6 * * *")
    #expect(LoopSchedule.daily(hour: 9, minute: 0).cron == "0 9 * * *")
    #expect(LoopSchedule.weekdays(hour: 9, minute: 0).cron == "0 9 * * 1-5")
    #expect(LoopSchedule.weekly(day: 0, hour: 20, minute: 5).cron == "5 20 * * 0")
    #expect(LoopSchedule.monthly(day: 1, hour: 8, minute: 0).cron == "0 8 1 * *")
    // The time fields offer every five minutes and keep a minute a Loop already has.
    #expect(TimeFields.minutes(keeping: 0) == Array(stride(from: 0, to: 60, by: 5)))
    #expect(TimeFields.minutes(keeping: 7) == [0, 5, 7, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55])
}

/// The run page reads its conversation's events from the view, not the run's whole log: they are
/// found by seq, and a seq the view did not bring is none.
@Test func theViewBringsTheEventsItsConversationIsDrawnFrom() {
    let e = { (seq: Int) -> JSON in ["seq": JSON(seq), "ts": JSON(seq * 1000), "type": "member.message", "actor": "lead", "text": "", "data": ["text": JSON("第 \(seq) 条")]] }
    let st = Served.Record(["seq": 40, "events": [e(3), e(7), e(31)],
                       "sessions": ["member:lead": ["events": [3, 5, 7, 31], "rows": []]]])
    #expect(st.event(7)?.data["text"].str == "第 7 条" && st.event(31)?.seq == 31 && st.event(3)?.seq == 3)
    #expect(st.event(5) == nil && st.event(40) == nil && st.event(0) == nil)
    #expect(st.session(.member("lead")).evs.map(\.seq) == [3, 7, 31])
    #expect(st.seq == 40)
}

/// What rows just opened bring goes into the view shown: their events in seq order with those it
/// had, none twice, and their lines.
@Test func openedRowsAddTheirEventsAndLines() {
    let e = { (seq: Int) -> JSON in ["seq": JSON(seq), "ts": JSON(seq * 1000), "type": "tool.call", "actor": "lead", "text": "", "data": ["callId": JSON("c\(seq)")]] }
    var st = Served.Record(["seq": 9, "events": [e(3), e(7)], "sessions": ["member:lead": ["events": [3, 5, 6, 7], "rows": []]],
                       "lines": ["7": ["kind": "note", "text": "现在的说法"]]])
    st.add(drawn: ["seq": 8, "events": [e(5), e(6), e(7)], "lines": ["5": ["kind": "tool", "verb": "运行", "what": "ls"],
                                                                     "7": ["kind": "note", "text": "更早的说法"]]])
    guard case .note(let kept, _)? = st.lines[7] else { Issue.record("no note"); return }
    #expect(kept == "现在的说法", "a line the view has stays as it is")
    #expect(st.events.map(\.seq) == [3, 5, 6, 7])
    #expect(st.event(6)?.data["callId"].str == "c6")
    #expect(st.session(.member("lead")).evs.map(\.seq) == [3, 5, 6, 7], "the session's events follow")
    guard case .tool(let t)? = st.lines[5] else { Issue.record("no line"); return }
    #expect(t.verb == "运行" && t.what == "ls")
}

/// What the view shown holds drawn (`Drawing`): exactly the rows last brought, so a group opened
/// inside a turn folded then is asked for again; a delta goes only into the view it was asked
/// under, and only when worked out at the same event.
@Test func aViewHoldsTheRowsItWasDrawnWith() {
    let lead = SessionTarget.member("lead")
    // Read with group G (2) open inside turn H (1) folded: G's calls are not in it.
    let read = Drawing(session: lead, open: [2], generation: 1)
    #expect(!read.lacks([]) && !read.lacks([2]) && read.lacks([1]))
    // H opened, G folded: what comes is H's turn, still without G's calls.
    guard case .merge(let held) = read.answered(read, want: [1], seq: 40, shown: 40) else {
        Issue.record("a delta at the view's event goes in"); return
    }
    #expect(held == Drawing(session: lead, open: [1], generation: 1))
    // G opened again: its calls were never brought, so they are asked for.
    #expect(held.lacks([1, 2]))
    // Worked out at a newer event, or unanswered: the view is read whole.
    #expect(read.answered(read, want: [1], seq: 41, shown: 40) == .reread)
    #expect(read.answered(read, want: [1], seq: nil, shown: 40) == .reread)
    // Asked under a view since replaced, or for another session: left alone.
    let next = Drawing(session: lead, open: [2], generation: 2)
    #expect(next.answered(read, want: [1], seq: 40, shown: 40) == .stale)
    let other = Drawing(session: .subtask("T1"), open: [], generation: 1)
    #expect(other.answered(read, want: [1], seq: 40, shown: 40) == .stale)
}
