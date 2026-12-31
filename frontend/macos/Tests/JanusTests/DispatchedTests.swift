import Foundation
@testable import JanusBase
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

// What a conversation handed out to others: how it reads back, what the panel shows of it, and where
// an answer given beside it goes.

private let bojun: JSON = ["id": "qiu-bojun", "name": "求伯君", "hue": 1]

private func item(_ id: String, owner: String = "solo", waiting: Bool = false) -> JSON {
    ["id": JSON(id), "owner": JSON(owner), "title": JSON("做 \(id)"), "people": [bojun], "who": "求伯君",
     "state": ["text": JSON(waiting ? "等你审批" : "在做"), "tone": JSON(waiting ? "amber" : "blue")], "detail": "跑测试", "waiting": .bool(waiting), "canStop": true]
}

/// The view of a chat that handed out `items`, one of which asks when `asks`.
private func hub(_ items: [JSON], asks: Bool = false) -> JSON {
    let card: JSON = ["kind": "approval", "key": "w1/a-1", "seq": 7, "title": "运行命令", "answerable": true, "diffs": [["path": "/w/a.md", "lines": [["mark": "+", "text": "一行"]]]],
                      "actions": [["label": "允许一次", "prominent": true, "body": ["type": "approve", "key": "a-1"]]],
                      "of": ["id": "w1", "owner": "solo", "title": "做 w1", "people": [bojun], "by": ["id": "lei-jun", "name": "雷军"], "folder": "/w"]]
    return ["run": ["status": "running", "kind": "chat"], "live": true, "seq": 3,
            "page": ["note": "只看不改，要改的派出去", "dispatched": ["line": "2 件在做", "waitingLine": "1 件等你", "running": 2, "waiting": 1, "items": .array(items)]],
            "cards": asks ? [card] : [],
            "events": [["seq": 1, "type": "work.dispatched"], ["seq": 2, "type": "work.handed_back"], ["seq": 3, "type": "work.dispatched"]],
            "lines": ["1": ["kind": "dispatched", "id": "w1"],
                      "2": ["kind": "handedBack", "id": "w0", "people": [bojun], "title": "做 w0", "line": "求伯君交回「做 w0」：改好了", "text": "改好了\n\n- 一处"]]]
}

@Test func whatWasHandedOutReadsBack() throws {
    let st = Served.Record(hub([item("w1", waiting: true), item("w2", owner: "run")], asks: true))
    let work = try #require(st.page.dispatched)
    #expect(work.line == "2 件在做" && work.waitingLine == "1 件等你" && work.waiting == 1 && st.page.note == "只看不改，要改的派出去")
    #expect(work.items.map(\.id) == ["w1", "w2"] && work.item("w2")?.ref.owner == .run && work.item("w9") == nil)
    #expect(work.items[0].waiting && work.items[0].state == ("等你审批", .amber) && work.items[0].canStop && work.items[0].who == "求伯君")
    if case .dispatched(let id)? = st.lines[1] { #expect(id == "w1") } else { Issue.record("the card's line") }
    if case .handedBack(let back)? = st.lines[2] { #expect(back.line == "求伯君交回「做 w0」：改好了" && back.text.contains("- 一处") && back.people.map(\.name) == ["求伯君"]) } else { Issue.record("what came back") }
    let of = try #require(st.cards[0].of)
    #expect(of.ref.id == "w1" && of.ref.owner == .solo && of.by?.name == "雷军" && of.folder == "/w" && st.cards[0].diffs.map(\.path) == ["/w/a.md"])
    #expect(st.page.from == nil)
    #expect(Served.Record(["page": [:]]).page.dispatched == nil, "one that never handed anything out")
}

/// What the agent was handed is told from what the person said to it.
@Test func whoHandedItOutIsSaid() {
    let st = Served.Record(["page": ["from": ["id": "hub", "owner": "run", "title": "对账", "who": "项目主控"], "goalBy": ["line": "管家派给团队「产品研发」", "people": [], "words": "修一下白屏", "back": false]],
                            "lines": ["2": ["kind": "bubbles", "items": [["text": "改导出", "by": ["line": "项目主控派给求伯君", "people": [bojun], "back": true]], ["text": "列名用中文", "by": .null]]]]])
    #expect(st.page.from?.id == "hub" && st.page.from?.owner == .run && st.page.from?.title == "对账")
    // The steward has no page to lead back to, and the person's own words stand apart from what it wrote.
    #expect(st.page.goalBy?.line == "管家派给团队「产品研发」" && st.page.goalBy?.words == "修一下白屏" && st.page.goalBy?.back == false)
    let gone = Served.Record(["page": ["from": .null, "goalBy": ["line": "来自已删除的对话", "people": [], "back": false]]]).page
    #expect(gone.goalBy?.line == "来自已删除的对话" && gone.from == nil, "said to be another's, with nowhere to go back to")
    guard case .bubbles(let said)? = st.lines[2] else { Issue.record("the bubbles"); return }
    #expect(said.map { $0.by?.line } == ["项目主控派给求伯君", nil] && said[0].by?.people.map(\.name) == ["求伯君"] && said[0].by?.back == true && said[0].by?.words == "")
}

@Test func whatWasHandedOutIsListedUnderWhoDid() {
    let row = { (id: String) -> JSON in ["id": JSON(id), "owner": "solo", "title": JSON(id)] }
    var hub = row("hub")
    hub["under"] = ["waiting": 1, "label": "等你审批", "records": [row("w1"), row("w2")], "more": 3]
    let side = SidebarView(["projects": [["id": "p", "name": "p", "records": [hub, row("other")]]]])
    let under = side.projects[0].records[0].under
    #expect(under?.records.map(\.id) == ["w1", "w2"] && under?.label == "等你审批" && under?.more == 3)
    #expect(side.projects[0].records[1].under == nil)
    #expect(side.rows.map(\.id) == ["hub", "w1", "w2", "other"], "found by its id wherever it is listed")
}

/// A service with a chat, `hub`, that handed out two pieces of work; it keeps what is asked of it.
private final class HubServer: ServedReplay, @unchecked Sendable {
    private let lock = NSLock()
    private var sent: [(path: String, body: JSON)] = []
    private var items = [item("w1", waiting: true), item("w2", owner: "run")]

    var written: [(path: String, body: JSON)] { lock.withLock { sent } }
    func drop(_ id: String) { lock.withLock { items.removeAll { $0["id"].str == id } } }

    func answer(_ path: String) -> JSON {
        lock.withLock {
            if path.hasPrefix("/api/solos/hub/view") { return hub(items, asks: true) }
            if path.hasPrefix("/api/solos/hub") { return ["run": ["id": "hub", "kind": "chat"], "seq": 3, "live": true] }
            if path.contains("/view") { return ["run": ["status": "running", "kind": path.contains("solos") ? "chat" : "goal"], "seq": 1, "live": true] }
            return ["run": ["kind": path.contains("solos") ? "chat" : "goal"], "seq": 1, "live": true]
        }
    }
    func wrote(_ method: String, _ path: String, _ body: JSON) { lock.withLock { sent.append((path, body)) } }
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { _ in } }
}

@MainActor private func until(_ what: () -> Bool) async throws {
    for _ in 0..<200 where !what() { try await Task.sleep(for: .milliseconds(10)) }
}

@MainActor
struct WorkBesideTests {
    /// Kept to the end of the tests: a record holds its store `unowned`.
    private static var kept: [AppStores] = []

    private func opened() async throws -> (AppStore, RecordModel, HubServer) {
        let server = HubServer()
        let stores = AppStores.forTests(API(replay: server))
        Self.kept.append(stores)
        stores.root.present(.solo("hub"))
        let run = try #require(stores.root.run)
        try await until { run.state.page.dispatched != nil }
        return (stores.root, run, server)
    }

    /// It opens beside the conversation, with what was written to it there on coming back; one
    /// deleted meanwhile leaves the panel.
    @Test func theWorkOpensBesideTheConversation() async throws {
        let (store, run, server) = try await opened()
        defer { run.close() }
        let ref = try #require(run.state.page.dispatched?.item("w1")?.ref)
        run.openWork(ref)
        #expect(run.panel == .work("w1") && store.screen == .solo("hub"), "the conversation stays")
        let first = try #require(run.work)
        try await until { first.loaded }
        #expect(first.owner == .solo && first.loaded && first.isChat)
        first.sessionDrafts[.member("lead")] = "写了一半"
        run.panel = .work("w2")
        #expect(run.work?.id == "w2" && run.work?.owner == .run)
        run.panel = .changes
        #expect(run.work == nil, "this conversation's own tab shows none of it")
        run.panel = .work("w1")
        #expect(run.work === first && first.sessionDrafts[.member("lead")] == "写了一半")

        server.drop("w1")
        run.relisted()
        try await until { run.panel == nil }
        #expect(run.panel == nil && run.work == nil)
        run.panel = .work("nothing")
        #expect(run.panel == nil && run.work == nil, "what was not handed out here does not open")
    }

    /// What is answered or stopped here goes to the record that asked, without this one's position.
    @Test func anAnswerGoesToTheWorkThatAsked() async throws {
        let (_, run, server) = try await opened()
        defer { run.close() }
        let card = try #require(run.state.cards.first)
        #expect(await run.act(.served(card.actions[0].body), to: card.of?.ref))
        let answer = try #require(server.written.last)
        #expect(answer.path == "/api/solos/w1/actions" && answer.body["key"].str == "a-1" && !answer.body["commandId"].str.isEmpty)
        #expect(!answer.body["expectedSequence"].exists)
        #expect(await run.act(.cancel, to: run.state.page.dispatched?.item("w2")?.ref))
        #expect(server.written.last?.path == "/api/runs/w2/actions" && server.written.last?.body["type"].str == "cancel")
        #expect(await run.act(.pause))
        #expect(server.written.last?.path == "/api/solos/hub/actions" && server.written.last?.body["expectedSequence"].int == 3, "its own keeps its position")
    }

    /// Its question is answered at the work that asked, and what was half written when it is settled
    /// elsewhere stays with this conversation.
    @Test func aQuestionOfTheWorkIsAnsweredThere() async throws {
        let (_, run, server) = try await opened()
        defer { run.close() }
        func asking(_ keys: [String]) -> Served.Record {
            var view = hub([item("w1", waiting: true)])
            view["cards"] = .array(keys.map { key in
                ["key": JSON("w1/\(key)"), "kind": "question", "seq": 1, "title": "用哪种", "answerable": true, "of": ["id": "w1", "owner": "solo", "title": "做 w1", "people": [bojun]],
                 "reply": ["body": ["type": "answer", "key": JSON(key), "answer": "", "note": ""], "pick": "answer", "text": "note", "free": "answer",
                           "needs": [["at": ["answer"], "title": "回答"]]]]
            })
            return Served.Record(view)
        }
        run.show(view: asking(["q1", "q2"]))
        run.notes["w1/q1"] = "按行"
        await run.answer(try #require(run.state.cards.first))
        let sent = try #require(server.written.last)
        #expect(sent.path == "/api/solos/w1/actions" && sent.body["key"].str == "q1" && !sent.body["expectedSequence"].exists)
        run.notes["w1/q2"] = "写到一半"
        run.show(view: asking([]))
        #expect(run.sessionDrafts[.member("lead")] == "写到一半", "what was sent does not come back")
    }
}
