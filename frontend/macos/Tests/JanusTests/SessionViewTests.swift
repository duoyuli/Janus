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
        ["id": "researcher", "name": "调研者", "hue": "violet"],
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
            .background(Color.pane)
        let renderer = ImageRenderer(content: lit)
        renderer.scale = 2
        let image = try #require(renderer.nsImage, "SwiftUI drew the view")
        let tiff = try #require(image.tiffRepresentation)
        let rep = try #require(NSBitmapImageRep(data: tiff))
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: dir.appendingPathComponent(name))
        return data.count
    }
    let detail = try render("run-usage-light.png", dark: false, UsageSection(run: run, st: st))
    let detailDark = try render("run-usage-dark.png", dark: true, UsageSection(run: run, st: st))
    // A session's composer is the other place the numbers appear: it labels them 本会话/上一轮.
    let chat = SessionCard(run: run, st: st, title: "调研者", info: st.session(.subtask("T1")), target: .subtask("T1"))
        .frame(width: 560, height: 260)
    let session = try render("session-light.png", dark: false, chat)
    #expect(detail > 10_000 && detailDark > 10_000 && session > 10_000, "they drew: \(detail)/\(detailDark)/\(session) bytes")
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
    print("usage card screenshots: \(dir.path)")
}
