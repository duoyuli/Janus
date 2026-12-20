import Foundation
import Testing
@testable import JanusBase
@testable import JanusKit
@testable import JanusWire

/// A chat's events as the orchestrator records them (docs/domains/20261120-chats.md).
private struct ChatLog {
    var events: [Event] = []
    mutating func add(_ type: String, actor: String = "janus", to: String? = nil, subtask: String? = nil, text: String = "", data: JSON = [:]) {
        var j: JSON = ["seq": JSON(events.count + 1), "ts": JSON(1_000_000 + events.count * 1000), "type": JSON(type), "actor": JSON(actor), "text": JSON(text), "data": data]
        if let to { j["to"] = JSON(to) }
        if let subtask { j["subtask"] = JSON(subtask) }
        events.append(Event(j))
    }
}

/// A chat that proposed nothing (the server answers `null`) shows no proposal; `nil` written as
/// a JSON literal would have become `JSON.null` and shown「提议了 0 位数字员工」.
@Test func noProposalShowsNoBanner() {
    #expect(Proposal(.null) == nil)
    let p = try! #require(Proposal(["proposal": 12, "employees": [["n": "1", "name": "测试", "existing": true]],
                                    "groups": [["group": "", "title": "未分组", "employees": ["1"]]]]))
    #expect(p.id == 12 && p.employees.map(\.name) == ["测试"] && p.employees[0].existing && p.employees[0].n == "1")
    // The groups are the server's, titles and order included.
    #expect(p.groups.map(\.title) == ["未分组"] && p.groups[0].employees == ["1"])
}

/// A published version reads as its card: what it is, its line of files, and the newest version
/// the viewer opens up to; a card that says nothing of a newer one is the newest.
@Test func anArtifactLineReadsAsItsCard() {
    let line = ServedLine(["kind": "artifact", "artifact": "a0123456789abcdef", "version": 1, "title": "季度报告", "description": "第一版",
                           "meta": "v1 · 2 个文件 · 2 KB", "newest": 2, "status": "已有新版本 v2"])
    guard case .artifact(let a)? = line else { Issue.record("not an artifact: \(String(describing: line))"); return }
    #expect(a.artifact == "a0123456789abcdef" && a.version == 1 && a.newest == 2 && a.title == "季度报告")
    #expect(a.meta == "v1 · 2 个文件 · 2 KB" && a.status == "已有新版本 v2" && a.description == "第一版")
    guard case .artifact(let newest)? = ServedLine(["kind": "artifact", "artifact": "a1", "version": 3, "title": "t", "meta": "v3"]) else { return }
    #expect(newest.newest == 3 && newest.status.isEmpty)
}
