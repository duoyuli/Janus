import AppKit
@testable import JanusBase
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// A request answered, timed out or withdrawn anywhere takes its card off the open page, however the
/// page hears of it, and what the person was writing on it stays with them.
@MainActor
struct SettledCardTests {
    private static let lead = SessionTarget.member("lead")
    /// Kept as the app's stores are: a record holds its store `unowned`.
    private static var kept: [AppStore] = []

    /// The page of a record that waits on `cards`, live and followed.
    private func open(_ server: AskingServer) async throws -> RecordModel {
        let s = AppStores.forTests(API(replay: server)).root
        Self.kept.append(s)
        s.present(.run("r1"))
        let run = try #require(s.run)
        run.backoff = Backoff(base: .milliseconds(20), cap: .milliseconds(20))
        try await until("the cards show") { run.live && run.state.cards.map(\.key) == server.keys && server.followers > 0 }
        return run
    }

    private func until(_ what: String, _ done: () -> Bool) async throws {
        for _ in 0..<300 where !done() { try await Task.sleep(for: .milliseconds(10)) }
        #expect(done(), "\(what)")
    }

    /// In the inbox, in another window or on another client: the record's stream tells of it.
    @Test func answeredElsewhereItGoes() async throws {
        let server = AskingServer(["q1", "q2"])
        let run = try await open(server)
        defer { run.close() }
        server.settle("q1")
        try await until("only the other is left") { run.state.cards.map(\.key) == ["q2"] }
    }

    /// With no event of its own the lists' notice is enough.
    @Test func aNoticeAloneIsEnough() async throws {
        let server = AskingServer(["q1"])
        let run = try await open(server)
        defer { run.close() }
        server.settle("q1", told: false)
        run.relisted()
        try await until("it is gone") { run.state.cards.isEmpty }
    }

    /// Answered while the stream was away, a restart of the service included: nothing tells of it, so
    /// the page reads again once it can.
    @Test func answeredWhileAwayItGoesOnReconnecting() async throws {
        let server = AskingServer(["q1"])
        let run = try await open(server)
        defer { run.close() }
        server.settle("q1", told: false)
        server.drop()
        try await until("it is gone") { run.state.cards.isEmpty }
        try await until("and the record is followed again") { server.followers > 0 }
    }

    /// Events lost on the way leave a gap, or the server says it: read again.
    @Test func whatTheStreamLostIsReadAgain() async throws {
        for lost in [AskingServer.Lost.gap, .lagged] {
            let server = AskingServer(["q1"])
            let run = try await open(server)
            defer { run.close() }
            server.settle("q1", told: false)
            server.lose(lost)
            try await until("it is gone after \(lost)") { run.state.cards.isEmpty }
        }
    }

    /// Settled under a scroll, or while an earlier moment is shown: it goes as soon as that is over.
    @Test func settledUnderAScrollOrAReplayItGoesAfter() async throws {
        let server = AskingServer(["q1", "q2"])
        let run = try await open(server)
        defer { run.close() }
        run.scrolling = true
        server.settle("q1")
        try await Task.sleep(for: .milliseconds(500))
        #expect(run.state.cards.count == 2, "nothing moves under the scroll")
        run.scrolling = false
        try await until("gone after the scroll") { run.state.cards.map(\.key) == ["q2"] }
        run.replay = 1
        server.settle("q2")
        try await Task.sleep(for: .milliseconds(200))
        #expect(!run.canAct)
        run.replay = nil
        try await until("gone back at the present") { run.state.cards.isEmpty }
    }

    /// Half an answer typed when the request is settled elsewhere goes into the composer, after what is
    /// typed there, and the page says so. What was written on the other card stays on it.
    @Test func whatWasBeingWrittenGoesIntoTheComposer() async throws {
        let server = AskingServer(["q1", "q2"])
        let run = try await open(server)
        defer { run.close() }
        run.sessionDrafts[Self.lead] = "先这样"
        run.notes = ["q1": "先部署到测试 ", "q2": "另一个"]
        server.settle("q1")
        try await until("it is gone") { run.state.cards.map(\.key) == ["q2"] }
        #expect(run.sessionDrafts[Self.lead] == "先这样\n先部署到测试")
        #expect(run.notes == ["q2": "另一个"])
        #expect(run.store.toast == L.text("这个请求不用回答了，你写的已移到输入框"))
    }

    /// An answer given here takes its words along: nothing comes back into the composer.
    @Test func whatWasAnsweredHereDoesNotComeBack() async throws {
        let server = AskingServer(["q1"])
        let run = try await open(server)
        defer { run.close() }
        run.notes["q1"] = "测试"
        await run.answer(try #require(run.state.cards.first))
        #expect(server.wrote.first?["answer"].str == "测试")
        server.settle("q1")
        try await until("it is gone") { run.state.cards.isEmpty }
        #expect(run.sessionDrafts.isEmpty && run.notes.isEmpty && run.store.toast == nil)
    }

    /// The card goes while an answer given here is on its way, and the answer then does not arrive:
    /// what was written on it is in the composer. One that arrives takes its words along.
    @Test func whatWasWrittenStaysWhenTheAnswerFailsAfterItsCardWent() async throws {
        let card: JSON = ["key": "q1", "kind": "question", "title": "问", "answerable": true,
                          "reply": ["body": ["type": "answer", "key": "q1", "answer": ""], "text": "answer", "needs": []]]
        // Nothing listens there: the answer fails.
        let unreachable = API(base: try #require(URL(string: "http://127.0.0.1:1")))
        for (api, kept) in [(unreachable, "先这样\n先部署到测试"), (API(replay: AskingServer([])), "先这样")] {
            let s = AppStores.forTests(api).root
            Self.kept.append(s)
            let run = RecordModel(id: "r1", owner: .run, store: s)
            run.load = .loaded(live: true)
            run.show(view: Served.Record(["seq": 5, "live": true, "cards": [card]]))
            run.sessionDrafts[Self.lead] = "先这样"
            run.notes["q1"] = "先部署到测试"
            let answer = Task { await run.answer(run.state.cards[0]) }
            await Task.yield()
            run.show(view: Served.Record(["seq": 6, "live": true]))
            await answer.value
            #expect(run.sessionDrafts[Self.lead] == kept)
            #expect(run.notes.isEmpty)
        }
    }

    /// Of a form, what was typed is kept, under the names its fields have; a choice is not.
    @Test func whatWasTypedInAFormIsKeptByItsFields() {
        let card = ServedCard(["key": "f", "kind": "form", "fields": [
            ["key": "env", "title": "环境", "kind": "choice", "custom": ["key": "env_other", "placeholder": "别的"]],
            ["key": "n", "title": "几台", "kind": "number"], ["key": "why", "title": "原因", "kind": "text"], ["key": "who", "title": "谁", "kind": "line"]]])
        #expect(card.written(note: "", form: ["env": "prod", "env_other": "预发", "n": 3, "why": " 赶时间 ", "who": ""]) == [L.text("\("环境")：\("预发")"), L.text("\("原因")：\("赶时间")")].joined(separator: "\n"))
        #expect(card.written(note: " ", form: ["env": "prod"]).isEmpty)
    }
}

extension RealWindow {
    /// The request shown above the composer is settled while the person types on it: the keys typed
    /// next do not land on the request that takes its place.
    @Test @MainActor func keysTypedOnASettledRequestDoNotReachTheNext() async throws {
        func record(_ keys: [String]) -> Served.Record {
            Served.Record(["live": true, "run": ["status": "running"],
                           "cards": .array(keys.map { ["key": JSON($0), "kind": "question", "title": JSON($0), "answerable": true, "options": ["甲", "乙"]] }),
                           "sessions": ["member:lead": ["events": [], "open": true, "requests": .array(keys.map { ["key": JSON($0)] }), "mode": ["enabled": true]]]])
        }
        let run = RecordModel(id: "next", owner: .run, store: testStore)
        run.load = .loaded(live: true)
        run.show(view: record(["q1", "q2"]))
        let size = CGSize(width: 700, height: 600)
        let host = NSHostingView(rootView: Page(run: run).frame(width: size.width, height: size.height))
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.makeKeyAndOrderFront(nil)
        defer { window.close() }
        func settle() async { for _ in 0..<10 { host.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(30)) } }
        func fields(_ v: NSView) -> [NSTextField] { ((v as? NSTextField).map { [$0] } ?? []).filter(\.isEditable) + v.subviews.flatMap(fields) }
        await settle()
        let field = try #require(fields(host).first)
        window.makeFirstResponder(field)
        (window.firstResponder as? NSTextView)?.insertText("写到一", replacementRange: NSRange(location: NSNotFound, length: 0))
        await settle()
        #expect(run.notes["q1"] == "写到一")
        run.show(view: record(["q2"]))
        await settle()
        (window.firstResponder as? NSTextView)?.insertText("半", replacementRange: NSRange(location: NSNotFound, length: 0))
        await settle()
        #expect(run.notes["q2"] ?? "" == "", "\(run.notes)")
        #expect(run.sessionDrafts[.member("lead")]?.hasPrefix("写到一") == true)
    }
}

/// The lead's conversation of `run`, drawn from what the run shows now.
private struct Page: View {
    let run: RecordModel
    var body: some View {
        SessionCard(run: run, st: run.shown, title: "lead", info: run.shown.session(.member("lead")), target: .member("lead"), place: .page)
    }
}

/// A service with one record that waits on the person: which requests are open changes under the app.
private final class AskingServer: ServedReplay, @unchecked Sendable {
    enum Lost { case gap, lagged }

    private let lock = NSLock()
    private var open: [String]
    private var seq = 5
    private var streams: [Int: AsyncThrowingStream<API.StreamItem, Error>.Continuation] = [:]
    private var opened = 0
    /// What was sent, as the app sent it.
    private var sent: [JSON] = []

    init(_ keys: [String]) { open = keys }

    var keys: [String] { lock.withLock { open } }
    var followers: Int { lock.withLock { streams.count } }
    var wrote: [JSON] { lock.withLock { sent } }

    /// Request `key` is over; the record's stream says so unless it is not `told`.
    func settle(_ key: String, told: Bool = true) {
        let (all, event): ([AsyncThrowingStream<API.StreamItem, Error>.Continuation], JSON) = lock.withLock {
            open.removeAll { $0 == key }
            seq += 1
            return (Array(streams.values), ["seq": JSON(seq), "type": "question.answered", "data": ["key": JSON(key)]])
        }
        if told { all.forEach { $0.yield(.event(event)) } }
    }

    /// The streams end, as when the service goes.
    func drop() { lock.withLock { Array(streams.values) }.forEach { $0.finish() } }

    func lose(_ how: Lost) {
        let (all, next) = lock.withLock { seq += 1; return (Array(streams.values), seq) }
        all.forEach { $0.yield(how == .lagged ? .lagged : .event(["seq": JSON(next), "type": "member.message"])) }
    }

    func answer(_ path: String) -> JSON {
        lock.withLock {
            if path.contains("?events=0") { return ["run": ["id": "r1"], "seq": JSON(seq), "live": true] }
            guard path.contains("/view?") else { return [:] }
            let cards: [JSON] = open.map { key in
                ["key": JSON(key), "kind": "question", "seq": 1, "title": JSON("问 \(key)"), "answerable": true,
                 "reply": ["body": ["type": "answer", "key": JSON(key), "answer": "", "note": ""], "pick": "answer", "text": "note", "free": "answer",
                           "needs": [["at": ["answer"], "title": "回答"]]]]
            }
            return ["seq": JSON(seq), "live": true, "run": ["status": "running"], "cards": .array(cards),
                    "sessions": ["member:lead": ["events": [], "open": true, "requests": .array(open.map { ["key": JSON($0)] }),
                                                 "mode": ["enabled": true]]]]
        }
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) { lock.withLock { sent.append(body) } }

    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> {
        AsyncThrowingStream { c in
            let n = lock.withLock { opened += 1; streams[opened] = c; return opened }
            c.onTermination = { _ in _ = self.lock.withLock { self.streams.removeValue(forKey: n) } }
        }
    }
}
