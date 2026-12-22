import AppKit
import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusRuns
@testable import JanusSession
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// The usage card and the period's usage really draw: the same rows the data tests assert are rendered
/// into PNGs (light and dark), so a person can look at the result instead of trusting the strings
/// alone.
@Test @MainActor func usageCardsRenderInBothAppearances() throws {
    var events: [Event] = []
    func add(_ type: String, actor: String = "janus", subtask: String? = nil, attempt: Int? = nil, data: JSON = [:]) {
        var j: JSON = ["seq": JSON(events.count + 1), "ts": JSON(1_000_000 + events.count * 1000), "type": JSON(type),
                       "actor": JSON(actor), "text": "", "data": data]
        if let subtask { j["subtask"] = JSON(subtask) }
        if let attempt { j["attempt"] = JSON(attempt) }
        events.append(Event(j))
    }
    add("run.created", actor: "user", data: ["goal": "统计这次 Run 的用量", "workdir": "/tmp/x"])
    add("orchestration.accepted", actor: "lead", data: ["subtasks": [
        ["id": "T1", "title": "调研调用方", "member": "researcher", "deps": [], "accept": ["列出调用方"]],
        ["id": "T2", "title": "补充测试", "member": "implementer", "deps": ["T1"], "accept": ["测试通过"]],
    ]])
    add("attempt.started", actor: "researcher", subtask: "T1", attempt: 1, data: ["session": "s1"])
    add("session.controls", actor: "researcher", subtask: "T1", attempt: 1, data: ["model": ["id": "model", "current": "claude/claude-opus-5-5"]])
    add("session.usage", actor: "researcher", subtask: "T1", attempt: 1, data: ["used": 61000, "size": 200000])
    add("session.usage", actor: "researcher", subtask: "T1", attempt: 1, data: ["used": 52000, "size": 200000])
    add("session.usage", actor: "researcher", subtask: "T1", attempt: 1, data: ["inputTokens": 12000, "outputTokens": 3400, "totalTokens": 15400])
    add("question.asked", actor: "researcher", subtask: "T1", attempt: 1, data: ["key": "q1", "question": "用哪个？", "options": ["A"]])
    add("question.answered", actor: "lead", subtask: "T1", data: ["key": "q1", "answer": "A"])
    add("subtask.succeeded", actor: "researcher", subtask: "T1", attempt: 1, data: ["summary": "三处调用方"])
    add("session.usage", actor: "lead", data: ["totalTokens": 1500, "cost": ["amount": 0.25, "currency": "USD"]])
    // T2 opened a session and reported nothing: the run is partial and says so.
    add("attempt.started", actor: "implementer", subtask: "T2", attempt: 1, data: ["session": "s2"])

    let store = testStore
    let run = RecordModel(id: "render", owner: .run, store: store)
    run.runJSON = ["snapshot": ["members": [
        ["id": "lead", "name": "负责人", "lead": true],
        ["id": "researcher", "name": "调研者", "color": "#6a42d6"],
        ["id": "implementer", "name": "实现者"],
    ]]]
    run.replay = events.count
    // The ledger the server would compute for these events (`serverLedger`, a partial run).
    run.usage = UsageLedger.server(serverLedger)

    // The view the server would serve for them (`GET /api/runs/{id}/view`).
    let t1 = events.filter { $0.subtask == "T1" }.map { JSON($0.seq) }
    let st = Served.Record([
        "run": ["status": "running", "goal": "统计这次 Run 的用量", "workdir": "/tmp/x", "start": 1_000_000, "now": .number(events.last!.ts)],
        "subtasks": [["id": "T1", "title": "调研调用方", "member": "researcher", "status": "succeeded", "accept": ["列出调用方"], "summary": "三处调用方"],
                  ["id": "T2", "title": "补充测试", "member": "implementer", "status": "running", "deps": ["T1"], "accept": ["测试通过"], "session": ["person": false, "idle": false]]],
        "sessions": ["subtask:T1": ["events": .array(t1), "composer": "replay"]],
    ], events: events)
    #expect(run.usage.words.rows.first?.value.contains("部分上报") == true, "the rendered card says partial")

    let dir = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("janus-usage", isDirectory: true)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    func render(_ name: String, dark: Bool, _ view: some View) throws -> Int {
        let lit = view.environment(\.colorScheme, dark ? .dark : .light)
            .padding(16)
            .frame(width: 620, alignment: .leading)
            .background(Color.page)
        let renderer = ImageRenderer(content: lit)
        renderer.scale = 2
        let image = try #require(renderer.nsImage, "SwiftUI drew the view")
        let tiff = try #require(image.tiffRepresentation)
        let rep = try #require(NSBitmapImageRep(data: tiff))
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: dir.appendingPathComponent(name))
        return data.count
    }
    let runCard = try render("workbench-header-light.png", dark: false, WorkbenchHeader(run: run, st: st))
    let runCardDark = try render("workbench-header-dark.png", dark: true, WorkbenchHeader(run: run, st: st))
    let runCardNarrow = try render("workbench-header-narrow-light.png", dark: false, WorkbenchHeader(run: run, st: st, wide: false).frame(width: 560))
    let detail = try render("run-usage-detail-light.png", dark: false, Card { UsageSection(run: run, st: st) })
    // The session card's header is the other place the numbers appear: it labels them 本会话/上一轮.
    let chat = SessionCard(run: run, st: st, title: "调研者", info: st.session(.subtask("T1")), target: .subtask("T1"))
        .frame(width: 560, height: 260)
    let session = try render("session-header-light.png", dark: false, chat)
    #expect(detail > 10_000 && session > 10_000)
    // The period's usage in the settings, from an answer shaped like `GET /api/usage`.
    let worded: JSON = [
        "title": "用量", "meta": [["label": "区间", "value": "2025年10月9日 – 2025年11月7日"]], "headline": "$6,389.62",
        "headlineCaption": "按 models.dev API 价格折算 · 仅供参考", "headlineDetail": "6,450,000,000 tokens · Agent 上报费用 12.5 USD（4 个会话）",
        "stats": [["label": "任务", "value": "12 个"]], "groupsTitle": "Agent / 模型", "amountTitle": "估算 · Token",
        "groups": [["name": "Codex", "amount": ["tokens": "5.9B", "estimate": "$5,213.22", "help": "5,900,000,000 tokens · 2900 轮"],
                    "models": [["model": "gpt-6-astra", "amount": ["tokens": "5.1B", "estimate": "$4,418.29", "help": ""]]]]],
        "totals": [["label": "Token 总量", "value": "6,450,000,000"], ["label": "缓存命中率", "value": "97%"]],
        "notes": ["估算按 models.dev 的 API 价格（不含长上下文加价），仅供参考。"], "text": "用量",
    ]
    let counted: JSON = ["agents": [["id": "cx", "tokens": ["total": 5_900_000_000], "models": [["model": "gpt-6-astra", "tokens": ["total": 5_100_000_000]]]]]]
    let summary = UsageSummary(["summary": worded, "usage": counted])
    #expect(summary.groups[0].agent == "cx" && summary.groups[0].total == 5_900_000_000 && summary.groups[0].models[0].total == 5_100_000_000,
            "whose mark a bar carries and how long it is come from what was counted")
    #expect(summary.headline == "$6,389.62" && summary.totalRows.last?.value == "97%" && summary.groups[0].models[0].name == "gpt-6-astra")
    let periodCard = try render("period-usage-light.png", dark: false, UsageSummaryView(store: AppStores.forTests().root, summary: summary).padding(22).frame(width: 720))
    #expect(periodCard > 10_000)
    #expect(runCard > 10_000 && runCardDark > 10_000 && runCardNarrow > 10_000, "the cards drew: \(runCard)/\(runCardDark)/\(runCardNarrow) bytes")
    print("usage card screenshots: \(dir.path)")
}

/// A conversation follows new items only while its end is in view: only the person's own scrolling
/// lets go of the end. Scrolled up, they keep their place and what arrived is noted for the way back.
/// Scrolling in the middle of a conversation changes how far the content runs on below the view
/// on every frame, and nothing else: the follow state stays equal, so the conversation is not
/// built again for each frame.
@Test func scrollingMidwayLeavesTheFollowStateAlone() {
    var f = SessionFollow()
    _ = f.measured(below: 800, last: 10, person: true)
    let before = f
    for below in stride(from: 790, to: 200, by: -37) { _ = f.measured(below: CGFloat(below), last: 10, person: true) }
    #expect(f == before && !f.following && !f.landed)
    _ = f.measured(below: 0, last: 10, person: true)
    #expect(f != before && f.following && f.landed, "reaching the end is a change")
}

@Test func aConversationFollowsOnlyFromTheBottom() {
    var f = SessionFollow()
    // Opening with the end out of view: the view goes there.
    var again = f.measured(below: 2000, last: 10, person: false)
    #expect(again && f.following)
    again = f.measured(below: 0, last: 10, person: false)
    #expect(!again && f.following && f.landing == 0)
    // At the end, a new reply below the view is followed.
    again = f.measured(below: 300, last: 11, person: false)
    #expect(again && f.following && !f.unseen)
    _ = f.measured(below: 0, last: 11, person: false)
    // SwiftUI moving the content (rows measured, the offset clamped) does not let go either.
    again = f.measured(below: 400, last: 11, person: false)
    #expect(again && f.following)
    _ = f.measured(below: 0, last: 11, person: false)
    // The person scrolls up: the view stays, and replies are only noted.
    again = f.measured(below: 800, last: 11, person: true)
    #expect(!again && !f.following && !f.unseen)
    again = f.measured(below: 1100, last: 12, person: false)
    #expect(!again && !f.following && f.unseen)
    again = f.measured(below: 1300, last: 12, person: false)
    #expect(!again && !f.following, "rows measured further up do not move the view")
    // Back at the end by scrolling: following again, nothing left unseen.
    again = f.measured(below: 10, last: 12, person: true)
    #expect(!again && f.following && !f.unseen)
}

/// A swipe the scroll view applies after SwiftUI reported it over (a busy main thread, a
/// conversation still opening): measured late, the move is still the person's, and the view stays
/// where they took it instead of going back to the end. Until the view is sent to the end again,
/// where it is measured decides whether it follows, and it never goes to the end by itself.
@Test func aSwipeMeasuredLateIsNotUndone() {
    var f = SessionFollow()
    // Still landing as the conversation opens.
    var again = f.measured(below: 113, last: 3, person: false)
    #expect(again && f.following)
    // The swipe's phase comes and goes before its move is measured; the landing under way ends.
    f.grabbed()
    again = f.measured(below: 0, last: 3, person: false)
    #expect(!again && f.following)
    again = f.measured(below: 400, last: 3, person: false)
    #expect(!again && !f.following, "the swipe up is not undone")
    again = f.retry()
    #expect(!again)
    // Something arrives: noted for the way back, the view stays.
    again = f.measured(below: 700, last: 4, person: false)
    #expect(!again && !f.following && f.unseen)
    // Back down to the end, measured late: following again.
    again = f.measured(below: 0, last: 4, person: false)
    #expect(!again && f.following && !f.unseen)
    // A new reply below it, the person left at the very end: the view follows it again, and
    // goes on after the end while SwiftUI measures the new rows (macOS 15 moves the offset then).
    f.arrived()
    #expect(f.following && !f.held)
    again = f.measured(below: 300, last: 5, person: false)
    #expect(again && f.following)
}

/// Back at the very end after scrolling, new content is measured below the end before the new
/// event reaches the view (`arrived`): it is content growing, not the person leaving, so the view
/// chases the end again (macOS 15 moves the offset while it measures the new rows).
@Test func newContentUnderTheEndIsFollowedAfterTheyScrolledBack() {
    var f = SessionFollow()
    _ = f.measured(below: 0, last: 3, person: false)
    f.grabbed()
    var again = f.measured(below: 0, last: 3, person: false)
    #expect(!again && f.following && f.held)
    again = f.measured(below: 344, last: 4, person: false)
    #expect(again && f.following && !f.held)
    // The same growth without a new event is a swipe measured late: it stays the person's.
    f.grabbed()
    _ = f.measured(below: 0, last: 4, person: false)
    again = f.measured(below: 344, last: 4, person: false)
    #expect(!again && !f.following && f.held)
}

/// A reply arriving while a swipe the person made is still being measured (the view not at the
/// very end) does not take the view back down: it stays held where the swipe took it.
@Test func aReplyDuringALateSwipeLeavesTheViewHeld() {
    var f = SessionFollow()
    _ = f.measured(below: 0, last: 3, person: false)
    f.grabbed()
    // Within the slack, so still following, but not at the very end: the swipe is under way.
    var again = f.measured(below: 20, last: 3, person: false)
    #expect(!again && f.following && f.held)
    f.arrived()
    #expect(f.held, "a swipe still being applied is not undone")
    again = f.measured(below: 300, last: 4, person: false)
    #expect(!again && !f.following)
}

/// Sent to the newest item, the view keeps going while the lazy list measures the rows on the
/// way; an end it never reaches is let go after a few scrolls and seconds, and the button takes the
/// person back. Many quick passes (a busy Mac measuring a tall reply) do not use the time up.
@Test func aJumpToTheNewestLandsBeforeLettingGo() {
    var f = SessionFollow()
    _ = f.measured(below: 0, last: 5, person: false, now: 0)
    _ = f.measured(below: 3000, last: 5, person: true, now: 0)
    #expect(!f.following)
    f.jumped()
    var again = f.measured(below: 70, last: 5, person: false, now: 1)
    #expect(again && f.following, "the end moved while the rows were measured: go again")
    again = f.measured(below: 0, last: 5, person: false, now: 1)
    #expect(!again && f.following && f.landing == 0)
    // Forty passes within a second: still going.
    var going = true
    for i in 0..<40 { going = f.measured(below: 5000, last: 5, person: false, now: 2 + Double(i) / 40) && going }
    #expect(going && f.following)
    // Then the end is reached: done, following.
    again = f.measured(below: 0, last: 5, person: false, now: 3)
    #expect(!again && f.following)
    // An end it never reaches is let go once both the scrolls and the seconds are spent.
    var t = 10.0, tries = 0
    while f.measured(below: 5000, last: 5, person: false, now: t) { tries += 1; t += 0.5 }
    #expect(!f.following && tries == SessionFollow.landingTries && t - 10 > SessionFollow.landingTime)
    // A scroll that stopped short reports nothing more: a look a moment later scrolls again.
    var g = SessionFollow()
    _ = g.measured(below: 600, last: 7, person: false, now: 0)
    var more = g.retry(now: 0.2)
    #expect(more && g.following)
    // Within the slack but not at the very end: the view still goes all the way.
    more = g.measured(below: 13, last: 7, person: false, now: 0.3)
    #expect(more && g.atEnd)
    _ = g.measured(below: 0, last: 7, person: false, now: 0.4)
    more = g.retry(now: 0.6)
    #expect(!more, "at the end: nothing to do")
}
