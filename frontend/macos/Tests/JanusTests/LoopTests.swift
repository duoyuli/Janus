import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusSolos
@testable import JanusState
@testable import JanusWire
import Testing

/// The Loop form: what a new one starts with, how a Loop reads into it, and what saving sends.
struct LoopDraftTests {
    @Test func aNewLoopStartsEmptyAndLooksEveryMorning() {
        let new = LoopDraft(["id": "", "project": "p1"])
        #expect(new.name.isEmpty && new.prompt.isEmpty)
        #expect(new.when.often == .daily && new.when.schedule?.cron == "0 9 * * *")
    }

    @Test func aLoopReadsIntoItsFormAndBack() {
        let loop: JSON = ["id": "l1", "name": "看 CI", "prompt": "看主分支",
                          "schedule": ["cron": "5 20 * * 0"], "scheduleShape": ["kind": "weekly", "day": 0, "hour": 20, "minute": 5]]
        let draft = LoopDraft(loop)
        #expect(draft.when.often == .weekly && draft.when.weekday == 0)
        // 项目主控 does every Loop: who does it is nothing to send, and the server refuses fields it does not know.
        #expect(draft.body == ["name": "看 CI", "prompt": "看主分支", "schedule": ["cron": "5 20 * * 0"]])
        #expect(LoopDraft(["id": "l2", "schedule": .null]).when.schedule == nil, "one that looks only when called")
        // An expression of no common shape is kept as it was written.
        let odd = LoopDraft(["id": "l3", "schedule": ["cron": "0 9,17 * * *"], "scheduleShape": ["kind": "cron", "cron": "0 9,17 * * *"]])
        #expect(odd.when.often == .cron && odd.when.schedule?.cron == "0 9,17 * * *")
    }

    @Test func itSaysWhatIsStillToFillIn() {
        var draft = LoopDraft(["id": ""])
        #expect(draft.missing != nil, "what to look at")
        draft.prompt = "看 CI"
        #expect(draft.missing == nil)
    }
}

/// Which Loop a project's page shows. The store's API points at a closed port; nothing is read.
@MainActor
struct LoopsPageTests {
    @Test func theLoopPickedIsShownWhileItIsTheProjects() {
        let loops = AppStores.forTests().loops
        loops.read = .init(loops: [["id": "a", "project": "p1"], ["id": "b", "project": "p1", "solo": "s1"], ["id": "c", "project": "p2"]])
        #expect(loops.shown(in: "p1")?["id"].str == "a", "the first, with none picked")
        loops.picked = "b"
        #expect(loops.shown(in: "p1")?["id"].str == "b")
        #expect(loops.shown(in: "p2")?["id"].str == "c", "one picked in another project is not shown here")
        #expect(loops.shown(in: "p3") == nil)
        #expect(loops.loop(ofRun: "s1")?["id"].str == "b")
    }

    @Test func thereIsMoreOfALogOnlyWhileAsManyCameAsWereAsked() {
        let wake: JSON = ["at": 1]
        #expect(LoopsStore.Log(loop: "a", limit: 2, wakes: [wake, wake]).more)
        #expect(!LoopsStore.Log(loop: "a", limit: 2, wakes: [wake]).more)
        #expect(!LoopsStore.Log(loop: "a", limit: LoopsStore.Log.most, wakes: Array(repeating: wake, count: LoopsStore.Log.most)).more, "the server gives no more")
    }
}

/// What a wake handed out is seen on the timeline, however soon after it the Loop looked again.
@Test func aWakeThatHandedSomethingOutIsDrawnOverTheNextThatFoundNothing() {
    let now = 1_767_000_000_000.0
    let wake = { (minutesAgo: Double, state: String) -> JSON in ["at": .number(now - minutesAgo * 60_000), "state": .string(state)] }
    let day: JSON = ["past": [wake(800, "dispatched"), wake(10, "dispatched"), wake(9, "quiet"), wake(8, "failed"), wake(7, "awake"), wake(6, "quiet")]]
    #expect(LoopLane.past(of: day, now: now).map(\.state) == [.quiet, .quiet, .awake, .failed, .dispatched])
}

/// 项目主控 out of reach stops every Loop: it is said once, where the Loops are.
@MainActor struct StoppedLoopsTests {
    @Test func theLoopsSayWhyTheyStopped() {
        let stores = AppStores.forTests()
        #expect(stores.loops.stopped == nil)
        stores.loops.read = .init(loops: [["id": "l1"]], stopped: Problem(["title": "项目主控用不了，值班都停了", "owner": "user"]))
        #expect(stores.loops.stopped?.title == "项目主控用不了，值班都停了" && stores.loops.loops.count == 1)
    }
}

/// A service with one session of `kind`, whose composer says `state`; the test sends the global stream's notices.
private final class SessionServer: ServedReplay, @unchecked Sendable {
    private let kind: JSON
    private let lock = NSLock()
    private var state = "摸鱼中"
    private var reads = 0
    private var open: AsyncThrowingStream<API.StreamItem, Error>.Continuation?
    /// Kept, or the record's stream ends with it.
    private var records: [AsyncThrowingStream<API.StreamItem, Error>.Continuation] = []

    init(_ kind: JSON) { self.kind = kind }

    var viewed: Int { lock.withLock { reads } }
    var followed: Bool { lock.withLock { open != nil } }

    /// It says `state` from now on, and the stream tells only `notice`.
    func say(_ state: String, _ notice: API.StreamItem) {
        lock.withLock {
            self.state = state
            open?.yield(notice)
        }
    }

    func answer(_ path: String) -> JSON {
        lock.withLock {
            guard path.hasPrefix("/api/solos/s1") else { return [:] }
            if path.hasPrefix("/api/solos/s1/view") { reads += 1 }
            return ["run": ["id": "s1", "status": "running", "kind": kind], "seq": 1, "live": true, "sessions": ["member:lead": ["mode": ["state": JSON(state)]]]]
        }
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {}

    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> {
        AsyncThrowingStream { c in lock.withLock { if ready { open = c } else { records.append(c) } } }
    }
}

/// Whether Loops work hangs on 项目主控 and its Agent, which is no event of a Loop's session: open on screen,
/// it is read again when either changes. A chat is not.
@MainActor struct StoppedLoopSessionTests {
    /// Kept to the end of the tests: a record holds its store `unowned`.
    private static var kept: [AppStores] = []

    private func until(_ what: () -> Bool) async throws {
        for _ in 0..<300 where !what() { try await Task.sleep(for: .milliseconds(10)) }
    }

    @Test(arguments: ["loop", "chat"]) func itsPageIsReadAgainWhenTheProjectHubMayHaveChanged(kind: String) async throws {
        let server = SessionServer(JSON(kind))
        let stores = AppStores.forTests(API(replay: server))
        Self.kept.append(stores)
        stores.root.followEvents()
        stores.root.present(.solo("s1"))
        let run = try #require(stores.root.run)
        defer { run.close(); stores.root.close() }
        let state = { run.shown.session(.member("lead")).mode.state }
        try await until { state() == "摸鱼中" && server.followed }
        try await Task.sleep(for: .milliseconds(500))
        for (notice, says) in [(API.StreamItem.named("employees", [:]), "值班停了"), (.named("agents", ["agent": "claude"]), "接着来")] {
            let before = server.viewed
            server.say(says, notice)
            if kind == "loop" { try await until { state() == says } } else { try await Task.sleep(for: .milliseconds(700)) }
            #expect((state() == says) == (kind == "loop") && (server.viewed > before) == (kind == "loop"))
        }
    }
}
