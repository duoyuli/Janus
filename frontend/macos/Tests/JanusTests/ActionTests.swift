import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Network
import Testing

// What the person does to a record while its agent writes: the log moves on with every request, as it
// does under an agent that runs one command after another, and the service judges as the real one does.
// And what the page shows of it when the person changes the language meanwhile.

/// A service on a port of this Mac, with one chat. A `ServedReplay` cannot refuse what is sent, and these tests are about that.
private final class BusyService: @unchecked Sendable {
    typealias Answer = (status: Int, body: JSON)
    private let listener: NWListener
    private let queue = DispatchQueue(label: "janus.tests.busy-service")
    private let lock = NSLock()
    /// The newest event. Every request finds it one further.
    private var seq = 3
    private var sent: [JSON] = []
    private var performed: Set<String> = []
    private let rule: @Sendable (_ nth: Int, _ body: JSON) -> Answer?
    /// The answers of the record kept back, in the order they were asked for, while it is held.
    private var back: [@Sendable () -> Void]?
    /// How often its view was asked for: what each calls it.
    private var views = 0

    /// `rule` answers the `nth` action (from 1) instead of the service doing it.
    init(rule: @escaping @Sendable (Int, JSON) -> Answer? = { _, _ in nil }) async throws {
        self.rule = rule
        let on = NWParameters.tcp
        on.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: on)
        listener.newConnectionHandler = { [weak self] link in
            guard let self else { return link.cancel() }
            link.start(queue: queue)
            read(link, Data())
        }
        await withCheckedContinuation { (up: CheckedContinuation<Void, Never>) in
            listener.stateUpdateHandler = { [listener] state in
                if case .ready = state { listener.stateUpdateHandler = nil; up.resume() }
            }
            listener.start(queue: queue)
        }
    }

    deinit { listener.cancel() }

    var api: API { API(base: URL(string: "http://127.0.0.1:\(listener.port!.rawValue)")!) }
    /// The actions that arrived, without what looking at a chat sends.
    var actions: [JSON] { lock.withLock { sent } }
    /// How many of them were done.
    var done: Int { lock.withLock { performed.count } }

    private func read(_ link: NWConnection, _ had: Data) {
        link.receive(minimumIncompleteLength: 1, maximumLength: 1 << 16) { [weak self] data, _, over, _ in
            guard let self else { return link.cancel() }
            let all = had + (data ?? Data())
            guard let head = all.range(of: Data("\r\n\r\n".utf8)) else { return over ? link.cancel() : read(link, all) }
            let lines = String(decoding: all[..<head.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
            let length = lines.first { $0.lowercased().hasPrefix("content-length:") }.flatMap { Int($0.split(separator: ":")[1].trimmingCharacters(in: .whitespaces)) } ?? 0
            let body = all[head.upperBound...]
            guard body.count >= length else { return over ? link.cancel() : read(link, all) }
            let path = String(lines[0].split(separator: " ")[1])
            // A stream stays open and says nothing.
            if path.contains("/stream") { return link.send(content: Data("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n".utf8), completion: .idempotent) }
            let (status, json) = answer(path, (try? JSON.parse(Data(body))) ?? .null)
            let data = json.data()
            let say = { @Sendable in
                link.send(content: Data("HTTP/1.1 \(status) x\r\nContent-Type: application/json\r\nContent-Length: \(data.count)\r\nConnection: close\r\n\r\n".utf8) + data, completion: .contentProcessed { _ in link.cancel() })
            }
            let kept = lock.withLock {
                guard path.contains("events=0"), self.back != nil else { return false }
                self.back?.append(say)
                return true
            }
            if !kept { say() }
        }
    }

    /// The record is not answered until `letGo`.
    func hold() { lock.withLock { back = [] } }
    func letGo() { lock.withLock { let all = back ?? []; back = nil; return all }.forEach { $0() } }
    var held: Int { lock.withLock { back?.count ?? 0 } }
    var viewed: Int { lock.withLock { views } }

    private func answer(_ path: String, _ body: JSON) -> Answer {
        lock.withLock {
            seq += 1
            guard path.hasPrefix("/api/solos/s1") else { return (200, [:]) }
            if path.contains("/view?") {
                views += 1
                return (200, ["seq": JSON(seq), "live": false, "title": JSON("view \(views)")])
            }
            guard path.contains("/actions") else {
                return (200, ["run": ["id": "s1", "kind": "chat", "status": "running"], "seq": JSON(seq), "live": true])
            }
            guard body["type"].str != "open" else { return (200, [:]) }
            sent.append(body)
            if let said = rule(sent.count, body) { return said }
            if let expected = body["expectedSequence"].int, expected != seq { return (409, ["message": JSON("状态已变化：expectedSequence=\(expected)，当前为 \(seq)")]) }
            performed.insert(body["commandId"].str)
            return (200, [:])
        }
    }
}

@MainActor
struct ActionTests {
    /// Kept to the end of the tests: a record holds its store `unowned`.
    private static var kept: [AppStores] = []

    private func opened(_ service: BusyService) async throws -> (AppStore, RecordModel) {
        let stores = AppStores.forTests(service.api)
        Self.kept.append(stores)
        stores.root.present(.solo("s1"))
        let run = try #require(stores.root.run)
        for _ in 0..<500 where !run.loaded { try await Task.sleep(for: .milliseconds(10)) }
        try #require(run.loaded)
        return (stores.root, run)
    }

    /// Each is done the first time it is sent, whatever the log has come to since it was read.
    @Test func anActionGoesThroughWhileTheAgentWrites() async throws {
        let service = try await BusyService()
        let (store, run) = try await opened(service)
        defer { run.close() }
        let lead = SessionTarget.member("lead")
        let actions: [RunAction] = [.message(lead, text: "先做这个", images: []), .retract(lead, id: "m1"), .unsend(lead, id: "m2"), .sendNow(lead, id: "m3"), .control(lead, id: "mode", value: "plan", via: "mode"),
                                    .interrupt(lead), .takeOver(lead), .handBack(lead), .rename("新名字"), .quota(key: "q", to: nil, always: false),
                                    .served(["type": "approve", "key": "a-1"]), .pause, .cancel]
        for action in actions { #expect(await run.act(action), "\(action)") }
        #expect(service.actions.map(\.["type"].str) == ["message", "retract", "unsend", "sendNow", "control", "interrupt", "takeOver", "handBack", "rename", "quota", "approve", "pause", "cancel"], "each was sent once")
        #expect(service.done == actions.count && store.problems.isEmpty)
    }

    /// One that met the record between two states is sent once more, as the same command: a service that had begun it does not do it twice.
    @Test func aRefusalByTheRecordsStateIsTriedOnceMore() async throws {
        let service = try await BusyService { nth, _ in nth == 1 ? (409, ["message": "任务正在开始"]) : nil }
        let (store, run) = try await opened(service)
        defer { run.close() }
        #expect(await run.act(.message(.member("lead"), text: "再说一句", images: [])))
        let sent = service.actions
        #expect(sent.count == 2 && sent[0] == sent[1] && !sent[0]["commandId"].str.isEmpty && sent[1]["text"].str == "再说一句")
        #expect(service.done == 1 && store.problems.isEmpty)
    }

    /// What the record's state rules out is told in the service's words.
    @Test func whatTheRecordRulesOutIsTold() async throws {
        let service = try await BusyService { _, _ in (409, ["message": "任务已经不在排队了"]) }
        let (store, run) = try await opened(service)
        defer { run.close() }
        #expect(await run.act(.start) == false)
        #expect(service.actions.count == 2 && service.done == 0)
        #expect(store.problems.map(\.title) == ["任务已经不在排队了"])
    }

    /// A request answered elsewhere meanwhile says so, and is no failure.
    @Test func anAnswerGivenElsewhereIsTold() async throws {
        let service = try await BusyService { _, _ in (200, ["note": "这个请求已经在别处回答了"]) }
        let (store, run) = try await opened(service)
        defer { run.close() }
        #expect(await run.act(.served(["type": "approve", "key": "a-1"])))
        #expect(service.actions.count == 1 && store.toast == "这个请求已经在别处回答了" && store.problems.isEmpty)
    }

    /// Another language chosen while the record is on its way: the view asked for ahead of it, in the language before,
    /// does not take the place of the one in the new.
    @Test func aViewAskedForInTheLanguageBeforeIsLetGo() async throws {
        let service = try await BusyService()
        service.hold()
        let stores = AppStores.forTests(service.api)
        Self.kept.append(stores)
        stores.root.present(.solo("s1"))
        let run = try #require(stores.root.run)
        defer { run.close() }
        for _ in 0..<500 where service.held < 1 || service.viewed < 1 { try await Task.sleep(for: .milliseconds(10)) }
        try #require(service.held == 1 && service.viewed == 1 && !run.loaded)
        run.refreshLocalizedState()
        for _ in 0..<500 where run.state.title.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        #expect(run.state.title == "view 2")
        service.letGo()
        for _ in 0..<500 where !run.loaded { try await Task.sleep(for: .milliseconds(10)) }
        try #require(run.loaded)
        try await Task.sleep(for: .milliseconds(200))
        #expect(run.state.title != "view 1", "the view in the language before")
    }
}
