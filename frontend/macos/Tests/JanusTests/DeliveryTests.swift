import AppKit
import Foundation
@testable import JanusBase
@testable import JanusRuns
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

// The delivery in the conversation, as pictures (docs/architecture/20261206-macos_run_page.md#review).

// MARK: The usage line

/// The usage line puts the subtasks' progress before the server's items, and while the run
/// ticks counts its wall-clock item on from the start; the reading for VoiceOver does the same.
@Test func usageLinePutsProgressFirstAndCountsTheTime() {
    var l = UsageLedger()
    l.run.durationMs = 59_000
    l.words = UsageWords(card: ["用量 15.4K tokens（部分上报）", "耗时 59 秒（总时长）"],
                         voice: ["用量 15,400 tokens（部分上报）", "耗时 59 秒（总时长）"], elapsed: 1)
    let still = l.cardLine(progress: "子任务 2 / 3", at: 2_000_000, since: 1_000_000, ticking: false)
    #expect(still.line == "子任务 2 / 3 · 用量 15.4K tokens（部分上报） · 耗时 59 秒（总时长）")
    #expect(still.voice == "子任务 2 / 3" + L.text("，") + "用量 15,400 tokens（部分上报）" + L.text("，") + "耗时 59 秒（总时长）")
    let ticking = l.cardLine(progress: nil, at: 1_061_000, since: 1_000_000, ticking: true)
    #expect(ticking.line.hasSuffix(L.text("耗时 \(L.text("\(L.dur(61_000))（总时长）"))")))
    #expect(ticking.voice.contains(L.dur(61_000)))
}

// MARK: Pictures

/// The delivery's card drawn off screen in both appearances. The pictures are read beside the real window's; the assertions keep them from
/// silently turning into blank images.
@Test @MainActor func deliveriesRender() throws {
    let dir = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("janus-delivery", isDirectory: true)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    func render(_ name: String, dark: Bool, width: CGFloat, _ view: some View) throws {
        // The background sits inside the scheme so the page (not just the card) is dark.
        let lit = view.padding(16).frame(width: width, alignment: .leading)
            .background(Color.pane)
            .environment(\.colorScheme, dark ? .dark : .light)
        let renderer = ImageRenderer(content: lit)
        renderer.scale = 2
        let image = try #require(renderer.nsImage, "SwiftUI drew \(name)")
        let tiff = try #require(image.tiffRepresentation)
        let rep = try #require(NSBitmapImageRep(data: tiff))
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: dir.appendingPathComponent("\(name).png"))
        #expect(data.count > 10_000, "\(name) is not blank")
    }

    // A delivery with a page, a diff, an issue left and a question for the person.
    var events: [Event] = []
    func add(_ type: String, actor: String = "janus", subtask: String? = nil, attempt: Int? = nil, ts: Int, data: JSON = [:]) {
        var j: JSON = ["seq": JSON(events.count + 1), "ts": JSON(ts), "type": JSON(type), "actor": JSON(actor), "text": "", "data": data]
        if let subtask { j["subtask"] = JSON(subtask) }
        if let attempt { j["attempt"] = JSON(attempt) }
        events.append(Event(j))
    }
    add("run.created", actor: "user", ts: 1_000_000, data: ["goal": "把工作台的信息密度调好"])
    add("orchestration.accepted", actor: "lead", ts: 1_001_000, data: ["subtasks": [
        ["id": "T1", "title": "调研调用方", "member": "researcher", "deps": [], "accept": ["列出调用方"]],
        ["id": "T2", "title": "实现一个很长的子任务标题，用来检查单行截断和数字不被截断", "member": "impl", "deps": ["T1"], "accept": ["测试通过"]],
    ]])
    add("attempt.started", actor: "researcher", subtask: "T1", attempt: 1, ts: 1_010_000, data: ["session": "s1"])
    add("session.usage", actor: "researcher", subtask: "T1", attempt: 1, ts: 1_020_000,
        data: ["inputTokens": 12000, "outputTokens": 3400, "totalTokens": 15400, "used": 52000, "size": 200000, "cost": ["amount": 0.25, "currency": "USD"]])
    add("subtask.succeeded", actor: "researcher", subtask: "T1", attempt: 1, ts: 1_100_000, data: ["summary": "三处调用方"])
    let deliveredData: JSON = [
        "headline": "工作台按新密度拆好了，长标题还会截断。",
        "summary": "运行卡片一行摘要，账本和问题页内展开。",
        "changed": ["frontend/macos/Sources/JanusRuns/RunView.swift", "docs/architecture/20261031-frontend.md"],
        "merge": ["state": "held", "note": "还有没解决的问题，结果先留在任务的副本里。"],
    ]
    add("run.delivered", actor: "lead", ts: 1_200_000, data: deliveredData)
    let run = RecordModel(id: "delivery", owner: .run, store: testStore)
    run.replay = events.count
    // The view the server serves for these events: the delivery is held off the branch with one issue left.
    let st = Served.Record([
        "run": ["status": "delivered", "goal": "把工作台的信息密度调好", "start": 1_000_000, "now": 1_200_000],
        "subtasks": [["id": "T1", "title": "调研调用方", "member": "researcher", "status": "succeeded", "accept": ["列出调用方"]],
                  ["id": "T2", "title": "实现一个很长的子任务标题，用来检查单行截断和数字不被截断", "member": "impl", "status": "pending", "deps": ["T1"], "accept": ["测试通过"]]],
        "deliveries": [["d": deliveredData, "seq": JSON(events.count), "n": 1, "since": 0]],
        "review": ["stage": "delivered", "conflict": false, "full": true, "tone": "amber", "mergeWaits": true, "mergeNote": ["结果还没合并进分支 main：1 个问题没解决。", "看过后在对话里说一声就合并，要改也直接说。"], "critiqueNote": "挑错的和做的是同一种 Agent",
                   "unresolved": "1 个问题没解决"],
        "page": ["headings": ["result": "成果", "decisions": "要你决定的事"],
                 "issuesPage": ["artifact": "a2", "version": 1, "title": "没解决的问题", "description": "第 1 次交付：1 个问题没解决", "meta": "v1 · 1 个文件 · 5 KB", "newest": 1],
                 "changes": ["diff": .null, "files": "改了 2 个文件", "reports": [["artifact": "a1", "version": 2, "title": "工作台报告", "description": "改了什么，怎么试", "meta": "v2 · 1 个文件 · 12 KB", "newest": 2]]]],
        "cards": [["kind": "decision", "key": "q1", "title": "负责人等你拍板：旧截图要不要按新折叠位置重拍？", "options": ["重拍", "不拍"], "recommend": "重拍", "pill": ["text": "等你拍板", "tone": "amber"]]],
    ], events: events)
    #expect(st.page.reports.count == 1 && st.page.issuesPage?.artifact == "a2")
    try render("delivery-light", dark: false, width: 760, DeliveryCard(run: run, st: st))
    try render("delivery-dark", dark: true, width: 760, DeliveryCard(run: run, st: st))
    print("delivery pictures: \(dir.path)")
}
