import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// What the global stream follows, read again when it opens, lags or ends: its notices sent
/// meanwhile are gone, so everything they would have read again is read here. The store plays a
/// recording that answers `{}` to every path, so what was read again shows as emptied.
@MainActor
struct StreamTests {
    private func stores(setup: JSON? = nil) throws -> AppStores {
        let paths: JSON = setup == nil ? [:] : ["/api/setup": 0]
        let tape = try #require(TourTape(["version": 1, "frames": [["name": "a", "at": 1.7e12, "paths": paths]], "answers": .array(setup.map { [$0] } ?? []), "followUp": "f", "run": "r"]))
        return AppStores.forTests(API(replay: TourReplay(tape)))
    }

    @Test func readingAllCoversWhatTheNoticesWouldHaveRead() async throws {
        let stores = try stores(setup: ["projects": [["id": "p1", "name": "p1"]]])
        let s = stores.root
        let library = stores.library
        let memory = stores.memory
        library.library = ["resources": [["id": "old"]]]
        let old: JSON = ["memories": [["id": "m1"]]], changed: JSON = ["changes": [["id": "m1"]]]
        memory.memories = ["p1": old, "deleted": old]
        memory.consolidationChanges = ["c1": changed, "deleted": changed]
        s.open(.solo("c1"))
        s.employees = [Employee(["id": "e1"])]
        await s.readAll()
        #expect(library.library == [:], "the library shown")
        #expect(memory.memories["p1"] == [:], "a project memory shown")
        #expect(memory.consolidationChanges["c1"] == [:], "the changes of the consolidation on screen")
        #expect(memory.memories["deleted"] == old && memory.consolidationChanges["deleted"] == changed, "a deleted project has no memory to read")
        #expect(s.employees.isEmpty, "the setup")
    }

    /// Who waits and who is at work in the sidebar follow from a record's events, so any news reads
    /// it again; the pages that list records of their own read again only when it changed, or the
    /// server told that a record's line did.
    @Test func anyNewsReadsTheSidebarAndThePagesFollowWhenItChanged() async throws {
        let s = try stores().root
        s.sidebar = SidebarView(["loose": [["id": "c1", "owner": "solo", "waiting": 1]]])
        await s.loadSidebar(told: false)
        #expect(s.sidebar.loose.isEmpty && s.listsReads == 1, "it changed")
        await s.loadSidebar(told: false)
        #expect(s.listsReads == 1, "it did not")
        await s.loadSidebar(told: true)
        #expect(s.listsReads == 2, "a record's line did")
    }

    /// The server writes in the app's language, so what was read at the start and is kept is read again in the new one:
    /// the time zone and the kinds of Agent stayed in the old language until Janus was opened again.
    @Test func anotherLanguageReadsAgainAllThatWasReadAtTheStart() async throws {
        let server = CountingServer(notices: [.named("ready", [:])])
        let stores = AppStores.forTests(API(replay: server))
        await stores.boot()
        stores.root.open(.solo("c1"))
        // The start is over once the stream, just open, has read all of it again too and the page its view:
        // one of those reads coming later would pass for a read in the new language.
        let wanted = ["/api/meta": 1, "/api/time-zone": 1, "/api/loops": 1, "/api/setup": 2, "/api/sidebar": 2, "/api/inbox": 2, "/api/library": 2]
        func missing(_ asked: [String: Int]) -> [String] {
            wanted.filter { asked[$0.key, default: 0] < $0.value }.keys.sorted() + (asked.keys.contains { $0.contains("/c1/view") } ? [] : ["/c1/view"])
        }
        let unread = missing(try await server.asked { missing($0).isEmpty })
        #expect(unread.isEmpty, "not read at the start: \(unread)")
        let before = try await server.settled()
        // A record's own facts are in no language; its view is.
        func stale(_ asked: [String: Int]) -> [String] {
            before.filter { path, n in !path.hasSuffix("?events=0") && asked[path] == n }.keys.sorted()
        }
        await stores.root.languageChanged()
        let left = stale(try await server.asked { stale($0).isEmpty })
        #expect(left.isEmpty, "still in the language before: \(left)")
        stores.close()
    }

    /// Many changes at once are read again together, and what the features' stores follow does not
    /// wait behind them: a team saved one by one read the whole setup again for each, one after
    /// another, and a Loop's news came up to 40 seconds late; the inbox, the steward and the Loops were read
    /// for each notice of theirs, and a report opened half a minute after it was published.
    @Test func manyChangesAtOnceAreReadAgainTogether() async throws {
        let server = CountingServer(notices: (0..<50).flatMap { n -> [API.StreamItem] in
            [.named("employees", [:]), .named("projects", [:]), .named("inbox", [:]), .named("agents", ["agent": JSON("a\(n)")])]
        } + [.named("loop", ["loop": "l1"]), .named("event", ["type": "artifact.published", "run": "r1", "owner": "run", "artifact": "a1", "version": 1])])
        let stores = AppStores.forTests(API(replay: server))
        let s = stores.root
        await stores.steward.loadSteward()
        let before = server.count("/api/steward")
        // A read gathers for 0.3 seconds, so this many at most: none while the notices are heard and one
        // for all of them, unless a busy machine takes longer than that to hear them.
        let began = ContinuousClock.now
        func atMost() -> Int { Int((ContinuousClock.now - began) / .milliseconds(300)) }
        s.followEvents()
        for _ in 0..<1000 where server.count("/api/runs/r1/artifacts/a1/link") == 0 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(server.count("/api/runs/r1/artifacts/a1/link") == 1, "the last notice was heard: the page opens")
        for _ in 0..<1000 where server.count("/api/loops") == 0 || server.count("/api/steward") == before { try await Task.sleep(for: .milliseconds(10)) }
        #expect(1...(atMost() + 1) ~= server.count("/api/loops"), "the Loops are not read once for each")
        #expect(1...(atMost() + 1) ~= server.count("/api/steward") - before, "nor is the steward")
        #expect(server.count("/api/setup") <= atMost(), "without waiting for the setup")
        for _ in 0..<1000 where s.batch != nil { try await Task.sleep(for: .milliseconds(10)) }
        for path in ["/api/setup", "/api/sidebar", "/api/inbox"] {
            #expect(1...max(1, atMost()) ~= server.count(path), "one read for all of them")
        }
        s.close()
    }

    /// The service unreachable is told by its kind, not by the words of its title.
    @Test func theServiceGoneIsKnownByItsKind() {
        #expect(Problem.of(APIError(status: 0, message: "refused")).kind == .unreachable)
        #expect(Problem.of(APIError(status: 500, message: "boom")).kind == .local)
        #expect(Problem(["title": "连不上 Janus 服务"])?.kind == .served, "the server's own words with the same title are not it")
    }
}

/// A server that answers `{}` to every path, counts what is asked, and sends `notices` on the
/// global stream, which then stays open.
private final class CountingServer: ServedReplay, @unchecked Sendable {
    private let notices: [API.StreamItem]
    private let lock = NSLock()
    private var asked: [String: Int] = [:]
    /// Kept, or the stream ends with it.
    private var open: AsyncThrowingStream<API.StreamItem, Error>.Continuation?

    init(notices: [API.StreamItem]) { self.notices = notices }

    func count(_ path: String) -> Int { lock.withLock { asked[path] ?? 0 } }

    /// How often each path was asked, once that is `enough`, or after half a minute of it not being: other tests
    /// may hold the main thread for a while.
    func asked(until enough: ([String: Int]) -> Bool) async throws -> [String: Int] {
        let end = ContinuousClock.now + .seconds(30)
        while true {
            let now = lock.withLock { asked }
            if enough(now) || ContinuousClock.now > end { return now }
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    /// How often each path was asked, once nothing more is.
    func settled() async throws -> [String: Int] {
        var last: [String: Int] = [:]
        while true {
            try await Task.sleep(for: .milliseconds(300))
            let now = lock.withLock { asked }
            if now == last { return now }
            last = now
        }
    }

    func answer(_ path: String) -> JSON {
        lock.withLock { asked[path, default: 0] += 1 }
        return [:]
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {}

    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> {
        AsyncThrowingStream { c in
            lock.withLock { open = c }
            for n in notices { c.yield(n) }
        }
    }
}
