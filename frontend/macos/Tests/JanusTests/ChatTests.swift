import Foundation
@testable import JanusBase
@testable import JanusWire
import Testing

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
                           "meta": "v1 · 2 个文件 · 2 KB", "newest": 2, "status": "最新的是 v2，打开看最新版"])
    guard case .artifact(let a)? = line else { Issue.record("not an artifact: \(String(describing: line))"); return }
    #expect(a.artifact == "a0123456789abcdef" && a.version == 1 && a.newest == 2 && a.title == "季度报告")
    #expect(a.meta == "v1 · 2 个文件 · 2 KB" && a.status == "最新的是 v2，打开看最新版" && a.description == "第一版")
    guard case .artifact(let newest)? = ServedLine(["kind": "artifact", "artifact": "a1", "version": 3, "title": "t", "meta": "v3"]) else { return }
    #expect(newest.newest == 3 && newest.status.isEmpty)
}
