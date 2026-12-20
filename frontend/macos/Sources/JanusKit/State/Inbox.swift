import Foundation
import JanusBase
import JanusPlatform
import JanusWire
import Observation

/// One thing waiting on the person, from any run in any team, as the server words it
/// (`GET /api/inbox`, `backend/crates/janus-view/src/inbox.rs`).
struct InboxEntry: Identifiable, Equatable {
    /// `<run id>/<what>`: stable while the request is open, so a snooze sticks to it.
    let key: String
    let run: String
    /// Whose it is: where it opens and is answered.
    let owner: Owner
    /// What its run is called in the lists.
    let runTitle: String
    /// The name of its run's team now.
    let teamName: String
    let title: String
    let text: String
    let sub: String
    /// When it arrived (ms).
    let ts: Double
    /// Nothing is held up while it waits (the lead's own decision, a delivered run to accept, a
    /// lead that may be stuck), so it may be put off. An approval, a form or a collaborator's
    /// question keeps an agent waiting, and cannot. Any entry can still be ignored.
    let canWait: Bool
    /// Its colour, as the server picks it (`InboxKind::tone`).
    var tone = Tone.amber
    /// Answers in one click, right in the inbox.
    var actions: [QuickAction] = []
    /// What it is: an open item's kind, or how a run ended for its own row; nil for a kind this app
    /// does not know.
    var kind: InboxKind?
    /// The kind in a word or two.
    var label = ""
    /// Put off until then (ms).
    var snoozedUntil: Double?
    var id: String { key }

    init(_ j: JSON) {
        key = j["key"].str
        run = j["run"].str
        owner = Owner(j["owner"].str)
        runTitle = j["runTitle"].str
        teamName = j["teamName"].str
        title = j["title"].str
        text = j["text"].str
        sub = j["sub"].str
        ts = j["ts"].double ?? 0
        canWait = j["canWait"].bool ?? false
        tone = j.tone(.amber)
        actions = j["actions"].array.map(QuickAction.init)
        kind = InboxKind(rawValue: j["kind"].str)
        label = j["label"].str
        snoozedUntil = j["snoozedUntil"].double
    }

    /// What it is, as a glyph.
    var symbol: String { kind?.symbol ?? "exclamationmark.circle.fill" }
}

/// What an inbox entry is (`InboxKind` in `backend/crates/janus-model/src/inbox.rs`): what an open
/// item waits on (`PendingKind`), or how a run ended for its own row.
enum InboxKind: String, CaseIterable {
    case question, approval, input, session
    case loopTouched = "loop_touched", loopFailed = "loop_failed", leadStall = "lead_stall"
    case runPaused = "run_paused"
    case queueWait = "queue_wait", seatWait = "seat_wait"
    case conflict, overstep
    case splitRequest = "split_request"
    case trace, stall
    case leadQuestion = "lead_question"
    case failed, blocked
    case delivered
    case mergeBlocked = "merge_blocked"
    case held, interrupted, consolidated
    case consolidationFailed = "consolidation_failed"

    /// Its glyph: a run's own row by how it ended, an open item by what it waits on.
    var symbol: String {
        switch self {
        case .approval, .held: "hand.raised.fill"
        case .input: "square.and.pencil"
        case .question: "questionmark.bubble.fill"
        case .session: "text.bubble.fill"
        case .leadStall, .stall, .queueWait, .seatWait: "hourglass"
        case .loopTouched, .trace: "doc.badge.ellipsis"
        case .loopFailed: "exclamationmark.triangle"
        case .conflict, .mergeBlocked: "arrow.triangle.merge"
        case .overstep: "arrow.right.to.line"
        case .splitRequest: "exclamationmark.circle.fill"
        case .leadQuestion: "questionmark.circle.fill"
        case .failed: "xmark.octagon.fill"
        case .blocked, .interrupted, .runPaused: "pause.circle.fill"
        case .delivered: "checkmark.seal.fill"
        case .consolidated: "brain.head.profile"
        case .consolidationFailed: "exclamationmark.triangle.fill"
        }
    }
}

/// The global inbox as the server keeps it: what every run waits on the person for, from the same
/// facts the run page shows, and what the person put off or ignored, the same on every client.
// @project-doc docs/architecture/20261206-macos_screens.md#inbox
@Observable @MainActor
final class InboxModel {
    /// What waits now, newest first.
    private(set) var pending: [InboxEntry] = []
    /// What the person put off, the soonest back first.
    private(set) var later: [InboxEntry] = []
    /// What waits in each team, by its id, as the server folds `pending` (`byTeam`).
    private(set) var byTeam: [String: JSON] = [:]
    /// How many of `open` wait in each team, by its id (`teamCounts`).
    private(set) var teamCounts: [String: Int] = [:]
    /// What waits in each run, by its id (`byRun`): how many, and the pill its row shows meanwhile.
    private(set) var byRun: [String: JSON] = [:]
    @ObservationIgnored private var refreshGeneration = 0

    /// How many of `open` wait in run `id`.
    func waiting(run id: String) -> Int { byRun[id]?["count"].int ?? 0 }
    /// How many of `open` wait in team `id`, its goals' and its Loops'.
    func waiting(team id: String) -> Int { teamCounts[id] ?? 0 }
    @ObservationIgnored private var wakeTask: Task<Void, Never>?
    /// The folded sections of the inbox page; runs at work start folded every time.
    var showLater = false
    var showWorking = false

    /// Read the inbox again: on news of any run, a mark from another client, and when the next
    /// entry put off comes back.
    func refresh(_ store: AppStore) async {
        refreshGeneration += 1
        let generation = refreshGeneration
        let j: JSON
        do { j = try await store.api.get("/api/inbox") } catch {
            if !Task.isCancelled, generation == refreshGeneration { store.fail(error, context: L.text("读取收件箱失败")) { await self.refresh(store) } }
            return
        }
        guard generation == refreshGeneration else { return }
        let pending = j["pending"].array.map(InboxEntry.init), later = j["later"].array.map(InboxEntry.init)
        // Unchanged entries leave the views that show them alone.
        if pending != self.pending { self.pending = pending }
        if later != self.later { self.later = later }
        let byTeam = j["byTeam"].object
        if byTeam != self.byTeam { self.byTeam = byTeam }
        let counts = j["teamCounts"].object.mapValues { $0.int ?? 0 }
        if counts != teamCounts { teamCounts = counts }
        let byRun = j["byRun"].object
        if byRun != self.byRun { self.byRun = byRun }
        wakeTask?.cancel()
        if let next = j["nextWake"].double {
            let wait = max(0, next - L.nowMs()) / 1000
            wakeTask = Task { [weak self, weak store] in
                try? await Task.sleep(nanoseconds: UInt64(wait * 1_000_000_000) + 500_000_000)
                guard !Task.isCancelled, let self, let store else { return }
                await self.refresh(store)
            }
        }
        if !store.touring { store.services.notifier.update(j["alerts"].array.map(InboxAlert.init)) }
    }

    /// Requests answered from the inbox, until the next refresh shows them gone.
    private(set) var answering: Set<String> = []

    /// Answer a request with one of its quick actions, as the run page would.
    func act(_ e: InboxEntry, _ a: QuickAction, store: AppStore) async {
        answering.insert(e.key)
        var body = a.body
        body["commandId"] = JSON(UUID().uuidString)
        do {
            // Answered elsewhere meanwhile (a phone, the steward): the server says so, in words.
            if let note = try await store.api.post("\(e.owner.path(e.run))/actions", body)["note"].string { store.show(note) }
        } catch {
            store.fail(error)
        }
        await refresh(store)
        answering.remove(e.key)
    }

    func snooze(_ key: String, until: Date, store: AppStore) async {
        await mark(key, ["snoozedUntil": .number((until.timeIntervalSince1970 * 1000).rounded())], store: store)
    }
    func wake(_ key: String, store: AppStore) async { await mark(key, [:], store: store) }
    /// Stop showing it: nothing is answered and the run stays as it is.
    func ignore(_ key: String, store: AppStore) async { await mark(key, ["ignored": true], store: store) }

    private func mark(_ key: String, _ body: JSON, store: AppStore) async {
        var b = body
        b["key"] = JSON(key)
        await store.mutate(.post, "/api/inbox/marks", b) { await self.refresh(store) }
    }
}

/// One row of a team's 「等你处理」: a goal, or one of its Loops, with what waits on the person there.
struct WaitingRow: Identifiable, Equatable {
    /// The run that waits: a goal, or the Loop's session.
    let id: String
    /// Whose it is: a goal's, or a Solo's for a Loop.
    let owner: Owner
    /// The goal's run row; null for a Loop.
    let run: JSON
    /// The Loop whose session waits; nil for a goal.
    let loop: JSON?
    /// The goal's title, or the Loop's.
    let title: String
    /// What it waits on, at a glance: the one thing by name, or how many, as the server words it.
    let label: String
    /// Red when an agent is held up until the person answers; amber when it can wait.
    let tone: Tone
    var entries: [InboxEntry]

    /// What it waits on, as a glyph: the one thing's kind, or a stack for several. It leads the
    /// row, so a Loop that waits does not look like the Loop itself or a goal it dispatched.
    var symbol: String {
        guard entries.count == 1, let e = entries.first else { return "tray.full.fill" }
        return e.symbol
    }
}

extension AppStore {
    /// What waits on the person in one team, one row per goal or Loop, newest first, as the
    /// server folds the inbox's entries (`byTeam` of `GET /api/inbox`): the same entries as the
    /// inbox, so the team's count in the sidebar, its page and the inbox agree.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens_team_home
    func waiting(in team: Team) -> [WaitingRow] {
        (inbox.byTeam[team.id]?.array ?? []).map { w in
            let run = w["run"].str
            return WaitingRow(id: run, owner: Owner(w["owner"].str), run: attention.first { $0["id"].str == run } ?? .null,
                              loop: w["loop"].string.flatMap { id in loops.first { $0["id"].str == id } },
                              title: w["title"].str, label: w["label"].str, tone: w.tone(.amber),
                              entries: w["entries"].strings.compactMap { k in inbox.pending.first { $0.key == k } })
        }
    }
}

