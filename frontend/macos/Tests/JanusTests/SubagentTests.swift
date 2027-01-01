import Foundation
@testable import JanusBase
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

// The agents an agent handed work to by itself: what their lines say, and what opens from them.

private func line(_ id: String, _ more: JSON = [:]) -> JSON {
    var j: JSON = ["kind": "subagent", "id": JSON(id), "label": "子 Agent", "name": JSON("查 \(id)"), "state": "running", "doing": "刚开始", "preview": "member:lead", "start": 1000, "opens": true]
    for (k, v) in more.object { j[k] = v }
    return j
}

private func served(_ lines: [String: JSON], seq: Int = 3) -> JSON {
    ["run": ["status": "running", "kind": "chat"], "live": true, "seq": JSON(seq), "lines": .object(lines)]
}

private func subagent(_ line: ServedLine?) -> ServedSubagent? { if case .subagent(let s)? = line { s } else { nil } }

@Test func aSubagentsLineReads() throws {
    let st = Served.Record(served(["1": line("k1"), "2": line("k2", ["state": "failed", "doing": .null, "took": "3 秒", "badge": ["text": "失败", "tone": "red"], "said": "没找到", "opens": .null])]))
    let first = try #require(subagent(st.lines[1])), second = try #require(subagent(st.lines[2]))
    #expect(first.running && first.opens && first.badge == nil && first.doing == "刚开始" && first.start == 1000)
    #expect(second.state == .failed && second.badge?.text == "失败" && second.badge?.tone == .red && second.took == "3 秒" && second.said == "没找到" && !second.opens)
}

/// A chat with two subagents, one of which handed work on; it counts how often each page is read.
private final class KidsServer: ServedReplay, @unchecked Sendable {
    private let lock = NSLock()
    private var asked: [String] = []

    func reads(_ path: String) -> Int { lock.withLock { asked.filter { $0.hasPrefix(path) }.count } }
    var all: [String] { lock.withLock { asked } }

    func answer(_ path: String) -> JSON {
        lock.withLock { asked.append(path) }
        if path.contains("/subagents/k1/view") { return ["run": ["kind": "chat"], "seq": 9, "readOnly": true, "lines": ["4": line("k3")]] }
        if path.contains("/subagents/"), path.contains("/view") { return ["run": ["kind": "chat"], "seq": 9, "readOnly": true] }
        if path.contains("/subagents/") {
            return ["run": ["id": "k", "kind": "chat", "snapshot": ["members": [["id": "lead", "name": "查 k"]]]], "seq": 0, "live": false]
        }
        if path.contains("/view") { return served(["1": line("k1"), "2": line("k2")]) }
        return ["run": ["id": "c", "kind": "chat"], "seq": 3, "live": true]
    }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { _ in } }
}

@MainActor private func until(_ what: () -> Bool) async throws {
    for _ in 0..<300 where !what() { try await Task.sleep(for: .milliseconds(10)) }
}

@MainActor
struct SubagentPanelTests {
    /// Kept to the end of the tests: a record holds its store `unowned`.
    private static var kept: [AppStores] = []

    private func opened() async throws -> (RecordModel, KidsServer) {
        let server = KidsServer()
        let stores = AppStores.forTests(API(replay: server))
        Self.kept.append(stores)
        stores.root.present(.solo("c"))
        let run = try #require(stores.root.run)
        try await until { !run.state.lines.isEmpty }
        return (run, server)
    }

    /// The newest frame says what one does; one it says nothing of, the view does.
    @Test func whatOneDoesFollowsTheFrames() async throws {
        let (run, _) = try await opened()
        defer { run.close() }
        let first = try #require(subagent(run.state.lines[1])), second = try #require(subagent(run.state.lines[2]))
        run.received(live: ["seq": 3, "previews": ["member:lead": ["subagents": ["k1": ["doing": "正在读 a.py", "moved": 4]]]]])
        #expect(SubagentRow.doing(run, first) == "正在读 a.py" && SubagentRow.words(run, first) == "子 Agent 查 k1 · 正在读 a.py")
        #expect(SubagentRow.doing(run, second) == "刚开始")
    }

    /// All it did opens beside the conversation, from where its record says; it is read again when it did more and when
    /// it is over, and not for what another did.
    @Test func allItDidOpensAndFollows() async throws {
        let (run, server) = try await opened()
        defer { run.close() }
        run.openSubagent(try #require(subagent(run.state.lines[1])))
        let page = try #require(run.subagent)
        try await until { page.state.seq == 9 }
        #expect(run.panel == .subagent("k1") && page.loaded && !page.canAct && page.readOnly && run.subagents.map(\.name) == ["查 k1"])
        let path = "/api/solos/c/subagents/k1/view"
        let first = server.reads(path)
        #expect(!server.all.contains { $0.contains("/subagents/") && $0.contains("/usage") })

        run.received(live: ["seq": 3, "previews": ["member:lead": ["subagents": ["k1": ["doing": "a", "moved": 1]]]]])
        try await until { server.reads(path) > first }
        #expect(server.reads(path) == first + 1)
        run.received(live: ["seq": 3, "previews": ["member:lead": ["subagents": ["k1": ["doing": "a", "moved": 1], "k2": ["doing": "b", "moved": 7]]]]])
        try await Task.sleep(for: .milliseconds(450))
        #expect(server.reads(path) == first + 1, "another's work is not this page's")
        run.received(live: ["seq": 3, "previews": ["member:lead": .null]])
        try await until { server.reads(path) > first + 1 }
        #expect(server.reads(path) == first + 2, "how it ended")

        run.panel = nil
        #expect(run.subagent == nil && run.subagents.isEmpty)
    }

    /// One it handed work on to opens over it, and leads back.
    @Test func oneOfItsOwnOpensOverIt() async throws {
        let (run, _) = try await opened()
        defer { run.close() }
        run.openSubagent(try #require(subagent(run.state.lines[1])))
        let page = try #require(run.subagent)
        try await until { !page.state.lines.isEmpty }
        page.openSubagent(try #require(subagent(page.state.lines[4])))
        #expect(run.panel == .subagent("k3") && run.subagents.map(\.id) == ["k1", "k3"] && page.panel == nil)
        run.leaveSubagent()
        #expect(run.panel == .subagent("k1") && run.subagents.map(\.id) == ["k1"] && run.subagent?.within?.id == "k1")
        // Another of the conversation's own stands alone.
        run.openSubagent(try #require(subagent(run.state.lines[2])))
        #expect(run.subagents.map(\.id) == ["k2"])
        run.panel = .changes
        #expect(run.subagent == nil)
    }
}
