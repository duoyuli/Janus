import Foundation
import JanusBase
import JanusDesign
import JanusWire
import Observation

/// Pages inside an open run.
package enum RunPage: Hashable {
    case workbench, audit, subtask(String), member(String)
    /// A subtask or member page, which goes back to the workbench.
    package var isDetail: Bool { switch self { case .subtask, .member: return true; default: return false } }
}

/// One open run: its events, live stream, the state the server works out from them, and the
/// person's drafts.
// @project-doc docs/architecture/20261031-frontend.md#server_sync
@Observable @MainActor
package final class RecordModel {
    package let id: String
    /// Whose it is: where it is read and acted on (`base`).
    package let owner: Owner
    /// `/api/runs/{id}` or `/api/solos/{id}`.
    var base: String { owner.path(id) }
    package unowned let store: AppStore
    var api: API { store.api }

    package var runJSON: JSON = .null
    /// The seq of the run's newest event: where its stream goes on from, the position an action
    /// is guarded with, and how many events a replay goes through (seqs run from 1 without gaps).
    package private(set) var lastSeq = 0
    /// The run's whole log, read only when a page needs every event (the audit, a replay's bar;
    /// `loadLog`): the conversation on screen comes with the events it is drawn from in the view.
    /// A long run's log is megabytes, and the page waited for all of it to open.
    package private(set) var log: [Event]?
    /// Reading the run: still reading, failed the first read (a later failed reload keeps what was
    /// read), or read, and then whether it runs in this orchestrator (live) or is read-only.
    enum Load: Equatable {
        case loading
        case failed(Problem)
        case loaded(live: Bool)
    }
    var load: Load = .loading
    package var loaded: Bool { if case .loaded = load { return true } else { return false } }
    package var live: Bool { load == .loaded(live: true) }
    package var loadError: Problem? { if case .failed(let why) = load { return why } else { return nil } }
    package private(set) var state = Served.Record()
    /// Replay position (number of events shown), nil while live.
    package var replay: Int? {
        didSet {
            if replay == nil { replayState = nil }
            loadServed()
        }
    }
    private(set) var replayState: Served.Record?
    package var shown: Served.Record { replayState ?? state }
    /// The usage ledger at the shown position, the live run's or the replayed prefix's, as the
    /// server computes it (`loadServed`).
    package var usage = UsageLedger.empty
    package var isReplaying: Bool { replay != nil }
    /// Actions are possible: a live run, not replaying.
    package var canAct: Bool { live && replay == nil }
    /// The delivery card offers its buttons ("验收", "让负责人改…") at a stage that waits for the
    /// person's review. Not only while the run is live: a run delivered before the service
    /// restarted is accepted from its record, and a message to its lead reopens the session.
    package func offersReview(_ review: ServedReview?) -> Bool { review?.full == true && !isReplaying }
    /// Nothing can be done in it any more: a stopped run the service no longer holds. Any other run
    /// takes an action without being live (a delivered one is accepted or messaged, an interrupted
    /// one resumed, a queued one started).
    package var readOnly: Bool { state.readOnly }

    /// Whether the run card's wall-clock time must advance every second: the server says this run
    /// is live, it is not a replayed position, and the run is still going. A finished, replayed or
    /// read-only run shows the ledger's recorded value and does not redraw every second.
    package var elapsedTicks: Bool { canAct && shown.atWork && shown.run.start > 0 }

    /// The ledger the run card's summary line shows at `now`
    /// (docs/architecture/20261206-macos_run_page.md#usage_ledger): the card and the snapshot's
    /// `elapsedMs` ask here, so the number they show and the live judgement cannot drift apart.
    /// The expanded usage detail keeps the recorded ledger and does not follow the clock.
    // @project-doc docs/architecture/20261206-macos_run_page.md#usage_ledger
    package func usageCard(at now: Double) -> (line: String, voice: String) {
        usage.cardLine(progress: shown.page.progress, at: now, since: shown.run.start, ticking: canAct && shown.atWork)
    }

    /// The run card's wall-clock time at `now`, as `usageCard` counts it.
    package func elapsedMs(at now: Double) -> Int? {
        usage.elapsedMs(at: now, since: shown.run.start, ticking: canAct && shown.atWork)
    }

    /// The seq of the last event at the replayed position; nil while live.
    private var replayedSeq: Int? { replay }

    /// Read what the server works out at the shown position: the run's view
    /// (`GET /api/runs/{id}/view`, in the app's language, its conversations at the display level
    /// chosen) and its usage ledger. Asked when the run is read, after each burst of new events,
    /// when the replay position moves, when the language or the display level changes; an answer
    /// for a position no longer shown is dropped.
    /// `early`: the live view at `path`, asked for while the run's record was still on its way
    /// (`read`); used while it is still the view the page shows.
    // @project-doc docs/architecture/20261031-frontend.md#event_derivation
    package func loadServed(early: (path: String, view: Task<JSON?, Never>)? = nil) {
        let until = replayedSeq
        let last = until ?? lastSeq
        viewTask?.cancel()
        if until == nil { reading = true; lastRead = Date.timeIntervalSinceReferenceDate }
        viewTask = Task { [weak self] in
            guard let self else { return }
            defer {
                // A read that ended, answered or not, lets the next one go; one replaced by a newer
                // read leaves that to the newer one.
                if until == nil, !Task.isCancelled {
                    self.reading = false
                    if self.again { self.again = false; self.scheduleLoad() }
                }
            }
            let path = self.viewPath(until: until)
            // The rows open in the session it is read for: what the view will have drawn.
            let drawnAs = (session: self.shownSession, open: Self.opened(self.sessionOpen[self.shownSession]))
            let asked = until == nil && early?.path == path ? early?.view : nil
            var answer = await asked?.value
            if answer == nil {
                do { answer = try await self.api.get(path) } catch {
                    // Not read (the service restarting, a refusal for the moment): the page keeps
                    // what it shows, and the view is asked for again a while later.
                    if !Task.isCancelled, self.replayedSeq == until { self.retryLater(.served) }
                    return
                }
            }
            guard let j = answer, !Task.isCancelled, self.replayedSeq == until else { return }
            self.failures = 0
            if until != nil {
                self.replayState = Served.Record(j)
                return
            }
            // Read while the person started scrolling: read again once they stop.
            if self.scrolling { self.held = true; return }
            let before = self.state.run.status
            self.show(view: Served.Record(j))
            self.generation += 1
            self.hydrated = Drawing(session: drawnAs.session, open: drawnAs.open, generation: self.generation)
            // Rows opened while it was on its way are not in it: bring them now.
            self.bringOpened()
            // The sidebar lists run statuses; refresh it when this one's changes.
            if self.state.run.status != before { await self.store.loadRuns() }
            // The server holds the run now but this page read it when it did not (a run that left
            // the queue, a chat or a Loop whose session opened): read it again to follow it live.
            if !self.live, j["live"].bool == true { await self.read(); return }
            // The run left the server's memory (its session ended after its last event): the page
            // no longer acts on it as live.
            if self.live, j["live"].bool == false { self.load = .loaded(live: false) }
            // A view asked for beside the run's record covers another position than the record's
            // newest event (events were written between the two answers): once more, at that one.
            if asked != nil, self.state.seq != last { self.again = true }
        }
        usageTask?.cancel()
        usageTask = Task { [weak self] in
            guard let self, last > 0 else { return }
            do {
                let j = try await self.api.get("\(self.base)/usage?until=\(last)")
                guard !Task.isCancelled, self.replayedSeq == until else { return }
                self.usage = UsageLedger.server(j)
            } catch {
                if !Task.isCancelled, self.replayedSeq == until { self.retryLater(.served) }
            }
        }
    }

    /// The view's address at position `until` (live without), in the app's language, at the display
    /// level chosen, for the one session on screen (the lead's conversation is the run page's
    /// group, the team's posts in their place), with the events its rows are drawn from.
    private func viewPath(until: Int?) -> String {
        let at = until.map { "&until=\($0)" } ?? ""
        let detail = SessionDensity.current == .detail ? "&detail=1" : ""
        let opened = Self.opened(sessionOpen[shownSession]).map(String.init).joined(separator: ",")
        let open = opened.isEmpty ? "" : "&open=\(opened)"
        return "\(base)/view?session=\(API.q(shownSession.label))&events=1\(at)\(detail)\(open)"
    }

    package var page: RunPage = .workbench {
        didSet { if Self.shown(page: oldValue, sessionTab: sessionTab) != shownSession { loadServed() } }
    }

    /// Switches the run's page. The audit page shows the live run, so it ends a replay;
    /// subtask and member pages show the replayed moment.
    package func show(_ p: RunPage) {
        if p == .audit { replay = nil }
        page = p
    }
    // Drafts: answers chosen per request key, notes, form fields, session messages.
    package var picks: [String: String] = [:]
    package var notes: [String: String] = [:]
    package var forms: [String: JSON] = [:]

    /// A card's answer as drafted: the server's reply (`ServedCard.Reply`) with the option picked,
    /// the note and the form's fields put in, and the needs still unfilled.
    package func drafted(_ card: ServedCard) -> (body: JSON, missing: [ServedCard.Reply.Need])? {
        card.reply?.fill(pick: picks[card.key], text: notes[card.key] ?? "", form: forms[card.key]?.object ?? [:])
    }

    /// Answer a card with what is drafted, once nothing it needs is missing. Declining or
    /// cancelling a form (`action`) sends the reply's body with that action and nothing filled in.
    package func answer(_ card: ServedCard, action: InputAction = .accept) async {
        guard let reply = card.reply, let draft = drafted(card) else { return }
        if action != .accept {
            var body = reply.body
            body["action"] = JSON(action.rawValue)
            await act(.served(body))
        } else if draft.missing.isEmpty {
            await act(.served(draft.body))
        }
    }
    /// Each composer's draft; a change asks the server what the composer offers for it.
    package var sessionDrafts: [SessionTarget: String] = [:] {
        didSet {
            for (target, draft) in sessionDrafts where oldValue[target] != draft { suggest(target, draft: draft) }
        }
    }
    /// Images pasted into each session's composer, by the same key as the drafts.
    package var sessionImages: [SessionTarget: [PastedImage]] = [:]
    // Workbench view state
    /// The goal's panel in the middle of the page, where the person reads it whole and changes it.
    package var goalOpen = false
    /// The subtask whose collaborator's session is open in the middle (its session tab), to follow it
    /// or step in; `nil` shows the conversation with the lead.
    package var sessionTab: String? {
        didSet { if Self.shown(page: page, sessionTab: oldValue) != shownSession { loadServed() } }
    }
    /// The one session on screen, which the view is read for (`session=`): the server lays out
    /// only it, so a big run's view is a fraction of the whole.
    package var shownSession: SessionTarget { Self.shown(page: page, sessionTab: sessionTab) }

    nonisolated static func shown(page: RunPage, sessionTab: String?) -> SessionTarget {
        switch page {
        case .subtask(let id): return .subtask(id)
        case .member(let id): return .member(id)
        case .workbench, .audit: return sessionTab.map { .subtask($0) } ?? .member("lead")
        }
    }
    package var reportOpen = false
    /// The usage ledger's detail opens beside the run's header on request (W1 F3); it lasts for
    /// this opening of the run.
    package var usageOpen = false
    /// Each acceptance row's own switch; a subtask without an entry uses its default.
    package var subtaskOpen: [String: Bool] = [:]
    /// The delivery folded to one line (the lead at work, the collaborators at work…) is opened to read.
    package var reviewOpen = false
    /// Bumped to put the cursor in the lead's composer (「让负责人改…」).
    package var leadFocus = 0
    /// Turns and groups of calls the person opened or folded in each conversation (by session,
    /// then row id), for this opening of the run. Opening one reads the view again: what it shows
    /// comes with it (`viewPath`).
    package var sessionOpen: [SessionTarget: [Int: Bool]] = [:] {
        didSet { if Self.opened(sessionOpen[shownSession]) != Self.opened(oldValue[shownSession]) { bringOpened() } }
    }

    /// What the live view shown holds drawn (`Drawing`); none before one is read.
    @ObservationIgnored private var hydrated: Drawing?
    /// Counts the live views put in place: a delta asked for under one does not go into another.
    @ObservationIgnored private var generation = 0

    /// Bring what the rows open now draw beyond what the view shown has (`GET /api/runs/{id}/drawn`):
    /// their events and lines go into it. Reading the whole view again for it sent half a megabyte,
    /// and the usage too, to add a few kilobytes. Folding rows draws less: nothing to read. A
    /// replayed position, or a view not yet read for this session, is read whole.
    private func bringOpened() {
        let want = Self.opened(sessionOpen[shownSession])
        guard replay == nil, let had = hydrated, had.session == shownSession else {
            if replay != nil { loadServed() }
            return
        }
        guard had.lacks(want) else { return }
        let path = viewPath(until: nil).replacingOccurrences(of: "/view?", with: "/drawn?")
            + "&had=" + had.open.map(String.init).joined(separator: ",")
        Task { [weak self] in
            guard let self else { return }
            let answer = try? await self.api.get(path)
            // The page moved to another session meanwhile: its own view is on its way, left alone.
            guard self.replay == nil, self.shownSession == had.session, let now = self.hydrated else { return }
            switch now.answered(had, want: want, seq: answer?["seq"].int, shown: self.state.seq) {
            case .merge(let next):
                if let j = answer { self.state.add(drawn: j) }
                self.hydrated = next
            case .reread: self.loadServed()
            case .stale: break
            }
        }
    }

    /// The rows opened by hand, in a stable order: what the view is asked to bring the events of.
    nonisolated static func opened(_ clicks: [Int: Bool]?) -> [Int] {
        (clicks ?? [:]).filter(\.value).map(\.key).sorted()
    }
    /// Each conversation's first row built, by id, once the person loaded older rows or scrolled
    /// up (`SessionWindow`); none shows the newest batch.
    package var sessionFrom: [SessionTarget: Int] = [:]
    /// What the workbench's inspector shows: the subtasks and files, or one subtask's topic.
    package var inspector = InspectorTab.subtasks
    /// A window too narrow for the inspector shows it over the conversation on request.
    package var inspectorShown = false
    /// Bumped to bring a row of a conversation into view: 「@你」 goes through what waits on the
    /// person in the conversation with the lead (`nextMention`); 「在对话里看」 on a request above a
    /// composer goes to the call it asks about (`showAsked`).
    package var jump: Jump?
    package struct Jump: Equatable {
        package let target: SessionTarget
        package let row: Int
        package let n: Int
        /// When it was asked for: a conversation that opens because of it (from a collaborator's
        /// tab) goes there on appearing, one opened later does not.
        package let at = Date()

        package init(target: SessionTarget, row: Int, n: Int) {
            self.target = target
            self.row = row
            self.n = n
        }
    }

    /// Bring row `row` of conversation `target` into view: a request above its composer shows the
    /// call it asks about (「在对话里看」).
    package func showAsked(_ target: SessionTarget, row: Int) {
        jump = Jump(target: target, row: row, n: (jump?.n ?? -1) + 1)
    }

    /// What ⌘↩ and ⌘⌫ answer in the 「任务」 menu: the approval shown above the composer on
    /// screen, while that composer is empty (`ComposerArea`); none otherwise.
    package var dock: Dock?
    package struct Dock: Equatable {
        package let target: SessionTarget
        package let key: String
        /// The answer the server suggests (⌘↩) and the plain refusal (⌘⌫), when it offers them.
        package let primary: QuickAction?
        package let deny: QuickAction?

        package init(target: SessionTarget, key: String, primary: QuickAction?, deny: QuickAction?) {
            self.target = target
            self.key = key
            self.primary = primary
            self.deny = deny
        }
    }
    // Audit view state
    package var invariantsOpen = false
    package var auditCat = "all"
    package var auditSubtask = ""
    package var auditActor = ""
    package var highlight: Int?
    /// How many of the newest matching events the audit lists; earlier ones come a batch at a time.
    package var auditShown = RecordModel.auditBatch
    /// Events the audit log lists at a time: a run of ten thousand events listed whole took the page
    /// seconds to open and redrew them all on every update.
    package static let auditBatch = 300

    /// What each conversation's session is writing and running right now, before it is on record,
    /// by `SessionTarget.label`, as the run's stream sends it.
    package var preview: [String: LivePreview] = [:]
    /// Previews the stream sent for an event the view shown does not cover yet, the newest of each
    /// conversation with that event's seq: they go in with the view that does (`showPreviews`).
    @ObservationIgnored private var nextPreview: [String: (seq: Int, preview: LivePreview?)] = [:]
    /// The newest event the view shown covers.
    @ObservationIgnored private var viewSeq = 0

    /// What each composer offers for its draft, as the server answered.
    package var suggestions: [SessionTarget: Served.Session.Suggestions] = [:]
    /// The Janus command (`mcp`, `skills`) whose panel is open over a composer, and what reached
    /// that session from the resource library (`GET /api/runs/{id}/resources`).
    package var janusPanel: [SessionTarget: Served.Session.JanusCommand] = [:]
    package var sessionResources: [SessionTarget: JSON] = [:]

    @ObservationIgnored private var streamTask: Task<Void, Never>?
    @ObservationIgnored private var suggestTasks: [SessionTarget: Task<Void, Never>] = [:]
    @ObservationIgnored private var batchTask: Task<Void, Never>?
    /// The person is scrolling a conversation. A live run's updates wait until they stop: taking one
    /// in lays the conversation out again on the main thread, and under a scroll that is a stutter
    /// and blank space where the rows were not drawn yet. What came meanwhile is read once at the end.
    @ObservationIgnored package var scrolling = false {
        didSet { if !scrolling && held { held = false; scheduleLoad() } }
    }
    /// An update came while the person scrolled.
    @ObservationIgnored private var held = false
    /// A read of the live view is on its way; `again`: events came meanwhile, read once more after it.
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false
    /// When the last read of the live view set out (`Date.timeIntervalSinceReferenceDate`).
    @ObservationIgnored private var lastRead = 0.0
    @ObservationIgnored private var viewTask: Task<Void, Never>?
    @ObservationIgnored private var logTask: Task<Void, Never>?
    @ObservationIgnored private var usageTask: Task<Void, Never>?

    init(id: String, owner: Owner, store: AppStore) {
        self.owner = owner
        self.id = id
        self.store = store
    }

    var members: [JSON] { runJSON["snapshot"]["members"].array }
    package var teamId: String { runJSON["snapshot"]["team"]["id"].str }
    /// Its place in the dispatch queue (1 is next), while it waits: an open queued run is read
    /// again whenever any run's status changes (`AppStore.loadRuns`), so it follows runs ahead of it.
    /// A conversation with one digital employee (`solos.kind` `chat`), shown as a chat page instead of the workbench.
    package var isChat: Bool { kind == .chat }
    /// A Loop's session (`solos.kind` `loop`), shown as the Loop's page.
    package var isLoop: Bool { kind == .loop }
    /// A consolidation of a team memory (`solos.kind` `consolidation`), shown as its own page.
    package var isConsolidation: Bool { kind == .consolidation }
    var kind: RecordKind { RecordKind(runJSON["kind"].str) }
    /// A Loop's page: the runs it dispatched that the page has read, newest first, and where the
    /// next page of them starts (nil when all are read).
    package var loopDispatched: [JSON] = []
    package var loopMore: String?

    package func read(keepPage: Bool = true) async {
        streamTask?.cancel()
        // The view goes out with the run's record, not after it.
        let path = viewPath(until: nil)
        let early = replay == nil ? (path: path, view: Task { [api] in try? await api.get(path) }) : nil
        do {
            let data = try await api.get("\(base)?events=0")
            runJSON = data["run"]
            lastSeq = data["seq"].int ?? 0
            // A log read before may have missed events: read it again for the page that shows it.
            if log != nil { log = nil; loadLog() }
            // The stream starts again from here and sends each preview anew.
            preview = [:]
            nextPreview = [:]
            // A batch scheduled before this read would land on the events it replaced.
            batchTask?.cancel()
            batchTask = nil
            load = .loaded(live: data["live"].bool ?? false)
            failures = 0
            retryTask?.cancel()
            retryTask = nil
            retrying = nil
            if let r = replay, r > lastSeq { early?.view.cancel(); replay = nil } else { loadServed(early: early) }
            if !teamId.isEmpty, store.team(teamId) != nil { store.rememberTeam(teamId) }
            subscribe()
        } catch {
            early?.view.cancel()
            if !loaded {
                var p = Problem.of(error)
                p.context = L.text("打不开这个任务")
                load = .failed(p)
            }
            // The service may be restarting: try again a while later, for as long as the run is open.
            retryLater(.whole)
        }
    }

    /// What a retry reads again: the view and the usage at the position shown, or the whole run
    /// (its record, the view and the stream from there).
    enum Retry { case served, whole }
    /// The retry waiting its turn, and what it reads.
    @ObservationIgnored private var retryTask: Task<Void, Never>?
    @ObservationIgnored private(set) var retrying: Retry?
    /// Reads in a row that did not come back: the next retry waits longer (`backoff`).
    @ObservationIgnored private(set) var failures = 0
    @ObservationIgnored var backoff = Backoff()

    /// Read again a while later what did not come back, while the run is open: each failure in a
    /// row waits longer, up to `Backoff.cap`, until the service answers. A whole read waiting
    /// covers a view's.
    private func retryLater(_ kind: Retry) {
        guard store.run === self else { return }
        let kind: Retry = retrying == .whole ? .whole : kind
        retryTask?.cancel()
        failures += 1
        retrying = kind
        let wait = backoff.delay(after: failures)
        retryTask = Task { [weak self] in
            try? await Task.sleep(for: wait)
            guard let self, !Task.isCancelled, self.store.run === self else { return }
            self.retryTask = nil
            self.retrying = nil
            switch kind {
            case .whole: await self.read()
            case .served: self.loadServed()
            }
        }
    }

    /// The service answers again (the global stream opened): a retry waiting its turn goes now.
    func serviceBack() {
        guard let kind = retrying else { return }
        retryTask?.cancel()
        retryTask = nil
        retrying = nil
        failures = 0
        switch kind {
        case .whole: Task { await read() }
        case .served: loadServed()
        }
    }

    /// The language changed: the server writes the view in the new one.
    package func refreshLocalizedState() {
        loadServed()
    }

    func close() {
        streamTask?.cancel()
        logTask?.cancel()
        batchTask?.cancel()
        viewTask?.cancel()
        usageTask?.cancel()
        retryTask?.cancel()
    }

    /// Read the run's whole log for a page that lists or steps through every event, once.
    package func loadLog() {
        guard log == nil, logTask == nil else { return }
        logTask = Task { [weak self] in
            guard let self else { return }
            defer { self.logTask = nil }
            var all: [Event]
            do {
                all = try await self.api.get("\(self.base)")["events"].array.map(Event.init)
                // Events that streamed in while it was read are appended to it from here on; read
                // the ones before that.
                let read = all.last?.seq ?? 0
                if read < self.lastSeq {
                    all += try await self.api.get("\(self.base)?after=\(read)")["events"].array.map(Event.init).filter { $0.seq > read && $0.seq <= self.lastSeq }
                }
            } catch {
                if !Task.isCancelled { self.store.fail(error, context: L.text("读取事件失败")) { self.loadLog() } }
                return
            }
            guard !Task.isCancelled else { return }
            self.log = all
            // Still short of the stream (events came after the second read): read it again.
            if (all.last?.seq ?? 0) < self.lastSeq { self.log = nil; Task { self.loadLog() } }
        }
    }

    private func subscribe() {
        let stream = api.stream(record: base, after: lastSeq)
        streamTask = Task { [weak self] in
            do {
                for try await item in stream {
                    guard let self else { return }
                    switch item {
                    case .lagged:
                        self.reload()
                        return
                    case .named("live", let f):
                        self.received(live: f)
                    case .named: continue
                    case .event(let j):
                        let e = Event(j)
                        if e.seq <= self.lastSeq { continue }
                        // A gap means something was missed: read the run again.
                        if e.seq != self.lastSeq + 1 { self.reload(); return }
                        self.lastSeq = e.seq
                        if self.log?.last.map({ $0.seq == e.seq - 1 }) == true { self.log?.append(e) }
                        // A session offered other commands: a command list open in a composer is asked for again.
                        if e.type == .sessionCommands {
                            for (target, draft) in self.sessionDrafts where draft.hasPrefix("/") { self.suggest(target, draft: draft) }
                        }
                        self.scheduleLoad()
                    }
                }
            } catch {}
            // The stream ended (server restarted, network): read the run again and follow it from
            // there a moment later, and on until the service answers.
            guard let self, !Task.isCancelled else { return }
            self.retryLater(.whole)
        }
    }

    /// Ask what the composer of `target` offers for `draft` (`GET /api/runs/{id}/suggest`), a
    /// moment after the person stops typing; a newer draft cancels the ask before.
    private func suggest(_ target: SessionTarget, draft: String) {
        suggestTasks[target]?.cancel()
        guard !draft.isEmpty else { suggestions[target] = nil; return }
        suggestTasks[target] = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 120_000_000)
            guard let self, !Task.isCancelled,
                  let s = await self.fetchSuggestions(target, draft: draft),
                  !Task.isCancelled else { return }
            self.suggestions[target] = s
        }
    }

    /// Read what reached the session of `target` from the resource library again.
    package func loadResources(_ target: SessionTarget) async {
        do { sessionResources[target] = try await api.get("\(base)/resources?key=\(API.q(target.label))") } catch {
            if !Task.isCancelled { store.fail(error, context: L.text("读取会话的资源失败")) { await self.loadResources(target) } }
        }
    }

    /// What the composer of `target` offers for `draft` right now: the answer already here for
    /// it, or asked at once (sending a draft typed faster than the list followed).
    package func offered(_ target: SessionTarget, draft: String) async -> Served.Session.Suggestions? {
        if let s = suggestions[target], s.draft == draft { return s }
        return await fetchSuggestions(target, draft: draft)
    }

    private func fetchSuggestions(_ target: SessionTarget, draft: String) async -> Served.Session.Suggestions? {
        guard let j = try? await api.get("\(base)/suggest?key=\(API.q(target.label))&draft=\(API.q(draft))") else { return nil }
        return Served.Session.Suggestions(j, draft: draft)
    }

    /// The live view `view` is shown from now on, and in the same redraw each preview waiting for an
    /// event it covers goes in: a preview whose text went on record gives way to the record. What
    /// the view covers is its own `seq`, not the newest event the app had when it asked: the server
    /// works the view out when the request comes, so it may hold a record the app heard of only
    /// after asking. Counted from the asking, the record and its preview were drawn together until
    /// the next read, and the conversation, kept at its bottom, jumped back when the preview went.
    func show(view: Served.Record) {
        state = view
        viewSeq = view.seq
        showPreviews()
    }

    /// A live frame of the run's stream: the previews it brings wait for the view that covers its
    /// event (`seq`).
    func received(live f: JSON) {
        let seq = f["seq"].int ?? 0
        for (key, p) in f["previews"].object { nextPreview[key] = (seq, p.isNull ? nil : LivePreview(p)) }
        showPreviews()
    }

    /// Put in place each preview whose event the view shown covers. A preview cleared because its
    /// text went on record waits for the view that has the record: cleared at once, the conversation
    /// shrank for the moment the view took to come and grew back, and jumped while an agent worked.
    // @project-doc docs/architecture/20261213-macos_session_card.md#live_preview
    private func showPreviews() {
        for (key, next) in nextPreview where next.seq <= viewSeq {
            if preview[key] != next.preview { preview[key] = next.preview }
            nextPreview[key] = nil
        }
    }

    /// The global stream says the lists show this run differently (`run`): it may have changed
    /// with no event of its own (it left the server's memory after its last event), so the page
    /// reads its view again.
    func relisted() {
        scheduleLoad()
    }

    /// Read the whole run again from outside the stream task: `read` cancels `streamTask`, so
    /// awaiting it from inside that task would cancel its own request and never resubscribe.
    private func reload() {
        Task { [weak self] in await self?.read() }
    }

    /// Events arrive in bursts: ask the server once per burst, at most every `spacing`, and only
    /// after the last answer came. Each answer lays the page out again on the main thread, tens of
    /// milliseconds for a big run, so a busy run asked for one per event and the page stuttered; a
    /// request cancelled for the next one only had the server work out views nobody read.
    private func scheduleLoad() {
        if scrolling { held = true; return }
        if reading { again = true; return }
        guard batchTask == nil else { return }
        let wait = max(Self.burst, Self.spacing - (Date.timeIntervalSinceReferenceDate - lastRead))
        batchTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(wait * 1_000_000_000))
            guard let self, !Task.isCancelled else { return }
            self.batchTask = nil
            if self.scrolling { self.held = true; return }
            self.loadServed()
        }
    }

    /// Events closer together than this are one burst (seconds).
    static let burst = 0.06
    /// The least time between two reads of a live run's view (seconds).
    static let spacing = 0.3

    /// A Run action (docs/interfaces/20261206-http_api_runs.md#run_actions): de-duplicated by `commandId`,
    /// guarded by `expectedSequence`; a 409 refreshes once and tries again.
    @discardableResult
    package func act(_ action: RunAction) async -> Bool {
        guard replay == nil else { return false }
        var body = action.body
        body["commandId"] = JSON(UUID().uuidString)
        for attempt in 0..<2 {
            body["expectedSequence"] = JSON(lastSeq)
            do {
                // An answer to a request settled elsewhere meanwhile: the server says so, in words.
                if let note = try await api.post("\(base)/actions", body)["note"].string { store.show(note) }
                // Resuming (or messaging an interrupted run) makes it live again: reconnect.
                if !live, action.reopens {
                    await read()
                    // Opening a chat is the person looking at it: nothing to tell them.
                    if action != .open { store.show(action == .resumeRun ? L.text("已从中断处继续") : L.text("正在接上会话")) }
                }
                return true
            } catch let err as APIError where err.status == 409 && attempt == 0 {
                await read()
                continue
            } catch {
                store.fail(error)
                return false
            }
        }
        return false
    }

    // MARK: Members

    package struct Who {
        package let id, name, initials, color, agentName, model: String; package let lead: Bool; package let m: JSON
        /// The digital employee it was made from, whose picture it shows; none for the person and Janus.
        package var employee = ""
        /// How it runs: the agent, the model, the effort and the permission mode, as the view
        /// words it (`MemberLine.setup`); empty for the person and Janus.
        package var setup = ""
        /// Which version of its employee it was made from (`MemberLine.version`); empty when unknown.
        package var version = ""

        /// What it is responsible for (the members snapshot's `duty`).
        package var duty: String { m["duty"].str }
    }

    package func who(_ id: String) -> Who {
        if id == "user" {
            let name = L.text("你")
            return Who(id: id, name: name, initials: String(name.prefix(1)), color: "#0f766e", agentName: "", model: "", lead: false, m: .null)
        }
        if id == "janus" { return Who(id: id, name: "Janus", initials: "JN", color: "#8a94a6", agentName: "", model: "", lead: false, m: .null) }
        guard let m = members.first(where: { $0["id"].str == id }) else {
            return Who(id: id, name: id, initials: "?", color: "#94a3b8", agentName: "", model: "", lead: false, m: .null)
        }
        let name = m["name"].str
        // A chat's one member holds the main session but leads nobody: it looks like its employee.
        let lead = m["lead"].truthy && !isChat
        let line = state.members.first { $0.id == id }
        // An employee without a color of its own is slate; the lead's is the one colored tile.
        let own = m["color"].str
        let color = Avatar.neutral.contains(own.lowercased()) ? (lead ? Avatar.lead : Avatar.slate) : own
        return Who(id: id, name: name, initials: line?.initials ?? "", color: color, agentName: m["agentName"].str, model: m["model"].str, lead: lead, m: m,
                   employee: m["employee"].str, setup: line?.setup ?? "", version: line?.version ?? "")
    }
}

/// How long a read that did not come back waits before it goes again: `base` after the first
/// failure, twice as long after each next one, never longer than `cap`.
package struct Backoff: Equatable {
    var base: Duration = .seconds(2)
    var cap: Duration = .seconds(30)

    package init(base: Duration = .seconds(2), cap: Duration = .seconds(30)) {
        self.base = base
        self.cap = cap
    }

    package func delay(after failures: Int) -> Duration {
        var wait = base
        for _ in 1..<max(1, failures) where wait < cap { wait *= 2 }
        return min(wait, cap)
    }
}

/// What the live view shown holds drawn: the session it was read for and the rows whose drawing it
/// holds, those open when it was read or the ones last brought since (`RecordModel.bringOpened`).
/// Exactly those, not every row ever opened: a group opened inside a turn folded then came without
/// its calls. Opening rows only draws more, so rows within these need nothing read.
struct Drawing: Equatable {
    let session: SessionTarget
    let open: [Int]
    /// Which view put in place it belongs to (`RecordModel.generation`).
    let generation: Int

    /// Whether the rows `want` open draw something this does not hold.
    func lacks(_ want: [Int]) -> Bool { !Set(want).isSubset(of: open) }

    enum Answer: Equatable {
        /// Goes in; then this is held.
        case merge(Drawing)
        /// Read the view whole: it brings what is open.
        case reread
        /// Asked under a view since replaced, which brings what is open itself.
        case stale
    }

    /// What to do with the delta asked under `asked` for rows `want`, answered at event `seq` (none:
    /// unanswered) while this is held and the view shown is at `shown`. One worked out at another
    /// event may group rows otherwise than the view shown.
    func answered(_ asked: Drawing, want: [Int], seq: Int?, shown: Int) -> Answer {
        guard generation == asked.generation, session == asked.session else { return .stale }
        guard seq == shown else { return .reread }
        return .merge(Drawing(session: session, open: want, generation: generation))
    }
}

extension RecordModel {
    /// Comments on a diff as one message, written by the server in the run's language
    /// (`POST /api/runs/{id}/diff/message`).
    package func diffMessage(_ body: JSON) async throws -> String {
        try await api.post("\(base)/diff/message", body)["text"].str
    }

    /// The diff at `path`, file by file, as the server reads it (`GET /api/runs/{id}/diff`): its
    /// first files, or the first whose path holds `query`.
    package func diff(_ path: String, query: String) async throws -> DiffList {
        DiffList(try await api.get("\(base)/diff?path=\(API.q(path))&q=\(API.q(query))"))
    }

    /// One file of the diff at `path` with its hunks.
    package func diffFile(_ path: String, id file: Int) async throws -> DiffFile {
        DiffFile(try await api.get("\(base)/diff?path=\(API.q(path))&file=\(file)")["file"])
    }
}

/// How much of an agent's work a conversation shows: only what was said, asked and delivered, a
/// running turn as one line (the summary); or all of it, every call, thought and remark (the
/// detail). One choice for all conversations, remembered on this Mac; the server lays the
/// conversations out at it.
package enum SessionDensity: String {
    case detail, summary
    package static let key = "janus.sessionDensity"
    static var current: SessionDensity { UserDefaults.janus.string(forKey: key).flatMap(SessionDensity.init(rawValue:)) ?? .summary }
}
