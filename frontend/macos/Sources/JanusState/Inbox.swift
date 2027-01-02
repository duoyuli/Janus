import Foundation
import JanusBase
import JanusPlatform
import JanusWire
import Observation

/// One thing waiting on the person, from anything in any project, as the server words it
/// (`GET /api/inbox`, `backend/crates/janus-view/src/inbox.rs`).
package struct InboxEntry: Identifiable, Equatable {
    /// `<run id>/<what>`: stable while the request is open, so a snooze sticks to it.
    package let key: String
    package let run: String
    /// Whose it is: where it opens and is answered.
    package let owner: Owner
    /// The conversation it shows in, when that is not `run`: the one that handed the work out.
    package let at: Screen?
    /// What its run is called in the lists.
    package let runTitle: String
    /// The name of its project now; empty for a temporary chat.
    package let projectName: String
    package let title: String
    package let text: String
    package let sub: String
    /// When it arrived (ms).
    package let ts: Double
    /// Nothing is held up while it waits (the lead's own decision, a delivery to look at, a
    /// lead that may be stuck), so it may be put off. An approval, a form or a collaborator's
    /// question keeps an agent waiting, and cannot. Any entry can still be ignored.
    package let canWait: Bool
    /// Its colour, as the server picks it (`InboxKind::tone`).
    package var tone = Tone.amber
    /// Answers in one click, right in the inbox.
    package var actions: [QuickAction] = []
    /// What it is: an open item's kind, or how a run ended for its own row; nil for a kind this app
    /// does not know.
    package var kind: InboxKind?
    /// The kind in a word or two.
    var label = ""
    /// Put off until then (ms).
    package var snoozedUntil: Double?
    package var id: String { key }

    init(_ j: JSON) {
        key = j["key"].str
        run = j["run"].str
        owner = Owner(j["owner"].str)
        at = j["at"]["id"].string.map { .record($0, Owner(j["at"]["owner"].str)) }
        runTitle = j["runTitle"].str
        projectName = j["projectName"].str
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
    package var symbol: String { kind?.symbol ?? "exclamationmark.circle.fill" }
}

/// What an inbox entry is (`InboxKind` in `backend/crates/janus-model/src/inbox.rs`): what an open
/// item waits on (`PendingKind`), or how a run ended for its own row.
package enum InboxKind: String, CaseIterable {
    case question, approval, input, session
    case loopTouched = "loop_touched", loopFailed = "loop_failed", leadStall = "lead_stall"
    case runPaused = "run_paused", quota
    case queueWait = "queue_wait", seatWait = "seat_wait"
    case conflict, overstep
    case splitRequest = "split_request"
    case trace, stall
    case leadQuestion = "lead_question"
    case failed, blocked
    case delivered
    case mergeBlocked = "merge_blocked", leftInCopy = "left_in_copy"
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
        case .leftInCopy: "square.on.square"
        case .overstep: "arrow.right.to.line"
        case .splitRequest: "exclamationmark.circle.fill"
        case .leadQuestion: "questionmark.circle.fill"
        case .failed: "xmark.octagon.fill"
        case .blocked, .interrupted, .runPaused: "pause.circle.fill"
        case .quota: "battery.25percent"
        case .delivered: "checkmark.seal.fill"
        case .consolidated: "brain.head.profile"
        case .consolidationFailed: "exclamationmark.triangle.fill"
        }
    }
}

/// The global inbox as the server keeps it: what every run waits on the person for, from the same
/// facts the run page shows, and what the person put off or ignored, the same on every client.
@Observable @MainActor
package final class InboxModel {
    /// What waits now, newest first.
    package private(set) var pending: [InboxEntry] = []
    /// What the person put off, the soonest back first.
    package private(set) var later: [InboxEntry] = []
    /// What waits in each run, by its id (`byRun`): how many, and the pill its row shows meanwhile.
    package private(set) var byRun: [String: JSON] = [:]
    @ObservationIgnored private var refreshGeneration = 0

    /// How many of `open` wait in run `id`.
    package func waiting(run id: String) -> Int { byRun[id]?["count"].int ?? 0 }
    /// Who is in run `id`, the lead first, while something waits there.
    package func people(run id: String) -> [Person] { byRun[id]?["people"].array.map(Person.init) ?? [] }
    @ObservationIgnored private var wakeTask: Task<Void, Never>?

    /// Read the inbox again: on news of any run, a mark from another client, and when the next
    /// entry put off comes back.
    package func refresh(_ store: AppStore) async {
        refreshGeneration += 1
        let generation = refreshGeneration
        let j: JSON
        do { j = try await store.api.get("/api/inbox") } catch {
            if !Task.isCancelled, generation == refreshGeneration { store.fail(error, context: L.text("读取收件箱失败"), reading: "inbox") { await self.refresh(store) } }
            return
        }
        guard generation == refreshGeneration else { return }
        store.readWorked("inbox")
        let pending = j["pending"].array.map(InboxEntry.init), later = j["later"].array.map(InboxEntry.init)
        // Unchanged entries leave the views that show them alone.
        if pending != self.pending { self.pending = pending }
        if later != self.later { self.later = later }
        let byRun = j["byRun"].object
        if byRun != self.byRun { self.byRun = byRun }
        wakeTask?.cancel()
        if let next = j["nextWake"].double {
            let wait = max(0, next - L.nowMs()) / 1000
            wakeTask = Task { [weak self, weak store] in
                try? await Task.sleep(nanoseconds: UInt64(wait * 1_000_000_000) + 500_000_000)
                guard !Task.isCancelled, let self, let store else { return }
                await store.loadSidebar(told: false)
                await self.refresh(store)
            }
        }
        if !store.touring { store.services.notifier.update(j["alerts"].array.map(InboxAlert.init)) }
    }

    /// Requests answered from the inbox, until the next refresh shows them gone.
    package private(set) var answering: Set<String> = []

    /// Answer a request with one of its quick actions, as the run page would.
    package func act(_ e: InboxEntry, _ a: QuickAction, store: AppStore) async {
        answering.insert(e.key)
        var body = a.body
        body["commandId"] = JSON(UUID().uuidString)
        do {
            // Answered elsewhere meanwhile (by the steward): the server says so, in words.
            if let note = try await store.api.post("\(e.owner.path(e.run))/actions", body)["note"].string { store.show(note) }
        } catch {
            store.fail(error)
        }
        await refresh(store)
        answering.remove(e.key)
    }

    package func snooze(_ key: String, until: Date, store: AppStore) async {
        await mark(key, ["snoozedUntil": .number((until.timeIntervalSince1970 * 1000).rounded())], store: store)
    }
    package func wake(_ key: String, store: AppStore) async { await mark(key, [:], store: store) }
    /// Stop showing it: nothing is answered and the run stays as it is.
    package func ignore(_ key: String, store: AppStore) async { await mark(key, ["ignored": true], store: store) }

    /// The entry of run `id`'s delivery, until it is seen.
    package func delivery(of id: String) -> InboxEntry? { pending.first { $0.run == id && $0.kind == .delivered } }

    /// The run shown in front delivered: its page shows the delivery, so its entry has been seen and
    /// goes. What still waits on the person there (a question, a result off their branch over a
    /// conflict) stays.
    package func see(_ store: AppStore) async {
        guard !store.touring, let run = store.services.notifier.inFront, store.run?.id == run, store.run?.loaded == true,
              let e = delivery(of: run) else { return }
        // Gone meanwhile (the lead at work again): nothing to mark, and nothing to say.
        _ = try? await store.api.post("/api/inbox/marks", ["key": JSON(e.key), "ignored": true])
        await refresh(store)
    }

    private func mark(_ key: String, _ body: JSON, store: AppStore) async {
        var b = body
        b["key"] = JSON(key)
        await store.mutate(.post, "/api/inbox/marks", b) { await self.refresh(store) }
    }
}
