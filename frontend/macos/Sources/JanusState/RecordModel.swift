import Foundation
import JanusBase
import JanusDesign
import JanusWire
import Observation

/// What the panel beside a record's conversation shows.
package enum RunPanel: Hashable {
    /// One piece of work, or one person: each with the session it is done in.
    case subtask(String), member(String)
    case changes, plan, files, audit
    /// A piece of work handed out, by its record's id: that record itself (`RecordModel.work`), with tabs of its own.
    case work(String)
    /// What an agent that the agent handed work to by itself did, by its id (`RecordModel.subagent`), read only.
    case subagent(String)

    /// The session it shows. The lead's is the conversation in the middle, which is not shown twice.
    package var session: SessionTarget? {
        switch self {
        case .subtask(let id): return .subtask(id)
        case .member(let id): return id == "lead" ? nil : .member(id)
        case .changes, .plan, .files, .audit, .work, .subagent: return nil
        }
    }

    /// Someone's work, whose tab stays in the row once opened.
    package var isFocus: Bool { switch self { case .subtask, .member: return true; default: return false } }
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
    /// The subagent whose page this is, and the record it works in; nil for a record itself. Files, pictures and
    /// diffs are its record's (`base`); what it did is read at `reads`.
    package let within: Within?
    /// Where the record's own answer and its view are read.
    var reads: String { within.map { "\(base)/subagents/\(API.q($0.id))" } ?? base }
    package unowned let store: AppStore
    var api: API { store.api }

    package var runJSON: JSON = .null
    /// The seq of the run's newest event: where its stream goes on from, and how many events a
    /// replay goes through (seqs run from 1 without gaps).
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
    /// The Agents out of quota that `st` of it waits on. A chat out of quota has its session closed, so this does not go by
    /// `live`; an earlier moment asks nothing.
    package func outOfQuota(_ st: Served.Record) -> [QuotaWait] { isReplaying ? [] : st.quota }
    /// Nothing can be done in it any more: a stopped run the service no longer holds. Any other run
    /// takes an action without being live (a delivered one is messaged, an interrupted
    /// one resumed, a queued one started).
    package var readOnly: Bool { state.readOnly }

    /// Whether the clock in the page's bar must advance every second: the server says this run
    /// is live, it is not a replayed position, and the run is still going. A finished, replayed or
    /// read-only run shows the ledger's recorded value and does not redraw every second.
    package var elapsedTicks: Bool { canAct && shown.atWork && shown.run.start > 0 }

    /// The ledger's summary line at `now`: the plan's 用量 and the snapshot's `elapsedMs` ask here, so
    /// the number they show and the live judgement cannot drift apart. The ledger's rows under it are
    /// as recorded and do not follow the clock.
    package func usageCard(at now: Double) -> (line: String, voice: String) {
        usage.cardLine(progress: shown.page.progress, at: now, since: shown.run.start, ticking: canAct && shown.atWork)
    }

    /// The run's wall-clock time at `now`, as `usageCard` counts it.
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
    package func loadServed(early: (path: String, view: Task<JSON?, Never>)? = nil) {
        if early == nil { ahead?.cancel() }
        ahead = nil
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
            let targets = self.shownSessions
            let path = self.viewPath(targets[0], until: until)
            // The rows open in each session it is read for: what the view will have drawn.
            let from = targets.map { self.readFrom($0) }
            let drawnAs = targets.map { (session: $0, open: Self.opened(self.rowsOpen(in: $0))) }
            let asked = until == nil && early?.path == path ? early?.view : nil
            // A view lays out one session: the panel's comes in one of its own, on its way at once.
            async let beside = self.beside(targets.dropFirst().first, until: until)
            var answer = await asked?.value
            var side: Served.Record?
            do { side = try await beside } catch {
                if !Task.isCancelled, self.replayedSeq == until { self.retryLater(.served) }
                return
            }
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
            var view = Served.Record(j)
            if let side, let target = targets.last { view.add(session: target.label, of: side) }
            if until != nil {
                self.replayState = view
                return
            }
            // Read while the person started scrolling: read again once they stop.
            if self.scrolling { self.held = true; return }
            // The person went further up meanwhile: it may be without the rows they read.
            if zip(targets, from).contains(where: { t, asked in !self.readFrom(t).isEmpty && self.readFrom(t) != asked }) { self.again = true; return }
            let before = self.state.run.status
            self.show(view: view)
            self.generation += 1
            self.hydrated = Dictionary(uniqueKeysWithValues: drawnAs.map { ($0.session, Drawing(session: $0.session, open: $0.open, generation: self.generation)) })
            // Rows opened while it was on its way are not in it: bring them now.
            for target in targets { self.bringOpened(target) }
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
    /// level chosen, for session `target` (the lead's conversation has the team's posts in their
    /// place), with the events its rows are drawn from.
    func viewPath(_ target: SessionTarget, until: Int?) -> String {
        let at = until.map { "&until=\($0)" } ?? ""
        let detail = SessionDensity.current == .detail ? "&detail=1" : ""
        let opened = Self.opened(rowsOpen(in: target)).map(String.init).joined(separator: ",")
        let open = opened.isEmpty ? "" : "&open=\(opened)"
        let rows = readFrom(target).map(String.init).joined(separator: ",")
        let from = rows.isEmpty ? "" : "&from=\(rows)"
        return "\(reads)/view?session=\(API.q(target.label))&events=1\(at)\(detail)\(open)\(from)"
    }

    /// The view read for the panel's session, when it shows one.
    private func beside(_ target: SessionTarget?, until: Int?) async throws -> Served.Record? {
        guard let target else { return nil }
        return Served.Record(try await api.get(viewPath(target, until: until)))
    }

    /// What the panel beside the conversation shows; nil while it is closed.
    package var panel: RunPanel? {
        didSet {
            if let panel, panel.isFocus { focus = panel }
            if panel?.session != oldValue?.session { loadServed() }
            if panel == nil { panelFull = false }
            if panel != oldValue { followWork(); followSubagent() }
        }
    }
    /// The work handed out that the panel shows, read and followed as its own page would be. Its own
    /// `panel` is the tab shown there; none is its conversation.
    package private(set) var work: RecordModel?
    /// What was looked at there while this page is open, so a draft written to one is there on coming back.
    @ObservationIgnored private var works: [String: RecordModel] = [:]

    /// Whether this record is on the page: the one the window shows, or the one in its panel.
    private var isOpen: Bool { within.map { $0.host?.subagent === self && $0.host?.isOpen == true } ?? (store.run === self || store.run?.work === self) }
    /// The subagent the panel shows, read and followed as its own page (`followSubagent`), with the ones opened on the
    /// way to it, and how far it had got when it was last read.
    package internal(set) var subagent: RecordModel?
    package internal(set) var subagents: [SubagentTab] = []
    @ObservationIgnored var subagentMoved: Int?

    /// Read what the panel shows of the work handed out, and let go of what it showed before.
    private func followWork() {
        guard case .work(let id)? = panel, let ref = state.page.dispatched?.item(id)?.ref else {
            work?.close()
            work = nil
            // Deleted meanwhile, or never handed out here.
            if case .work? = panel { panel = nil }
            return
        }
        guard work?.id != id || work?.owner != ref.owner else { return }
        work?.close()
        let had = works[id], next: RecordModel
        if let had, had.owner == ref.owner { next = had } else {
            next = RecordModel(id: id, owner: ref.owner, store: store)
            if let had { next.takeDrafts(of: had) }
        }
        works[id] = next
        work = next
        Task { await next.read() }
    }

    /// Shows a piece of work handed out: beside this conversation, or on a page of its own where
    /// there is no panel.
    package func openWork(_ ref: RecordRef) {
        if isChat, store.run === self { panel = .work(ref.id) } else { store.open(.record(ref.id, ref.owner)) }
    }
    /// The panel takes the page, the conversation put away.
    package var panelFull = false
    /// Opens the panel at `part`, or closes it when that is what it shows.
    package func toggle(_ part: RunPanel) { panel = panel == part ? nil : part }
    /// The piece of work or the person opened last: its tab stays beside the others.
    package private(set) var focus: RunPanel?
    /// Which changes the panel shows, by their diff's path: the whole task's until one piece's are asked for.
    package var changesOf: String?
    /// Opens the panel at the changes: the whole task's, or `output`'s when one piece's are asked for.
    package func showChanges(of output: Output? = nil) {
        changesOf = output?.path
        panel = .changes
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
        var body = draft.body
        if action != .accept {
            body = reply.body
            body["action"] = JSON(action.rawValue)
        } else if !draft.missing.isEmpty { return }
        // Where they wrote it, while its card still says so.
        let target = composer(under: card)
        answered[card.key] = .onItsWay
        let arrived = await send(.served(body), to: card.of?.ref) == .done
        answered[card.key] = arrived ? .arrived : nil
        // Its card may have gone while the answer was on its way.
        if !state.cards.contains(where: { $0.key == card.key }) { settle(card, in: target) }
    }

    private enum Answer { case onItsWay, arrived }
    /// The cards answered from here: what is written on one goes with an answer that arrives.
    @ObservationIgnored private var answered: [String: Answer] = [:]

    /// The composer of the conversation `card` waits in: the panel's when it is that one's.
    private func composer(under card: ServedCard) -> SessionTarget {
        shownSessions.last { state.session($0).requests.contains { $0.key == card.key } } ?? .member("lead")
    }

    /// `card` waits no more. Unless an answer from here arrived, what the person was writing on it goes
    /// into the composer `target`, after what is typed there; while one is on its way, what comes of it decides.
    private func settle(_ card: ServedCard, in target: SessionTarget) {
        guard answered[card.key] != .onItsWay else { return }
        let words = card.written(note: notes[card.key] ?? "", form: forms[card.key]?.object ?? [:])
        picks[card.key] = nil
        notes[card.key] = nil
        forms[card.key] = nil
        guard answered[card.key] == nil, !words.isEmpty else { return }
        let typed = sessionDrafts[target] ?? ""
        sessionDrafts[target] = typed.isEmpty ? words : typed + "\n" + words
        store.show(L.text("这个请求不用回答了，你写的已移到输入框"))
    }
    /// Each composer's draft; a change asks the server what the composer offers for it.
    package var sessionDrafts: [SessionTarget: String] = [:] {
        didSet {
            for (target, draft) in sessionDrafts where oldValue[target] != draft { suggest(target, draft: draft) }
        }
    }
    /// Where the caret is in each composer's draft.
    package var sessionCarets: [SessionTarget: DraftCaret] = [:]
    /// Images pasted into each session's composer, by the same key as the drafts.
    package var sessionImages: [SessionTarget: [PastedImage]] = [:]
    /// What was drafted on `other` goes on here: the chat this task was until others joined it.
    func takeDrafts(of other: RecordModel) {
        sessionDrafts = other.sessionDrafts
        sessionImages = other.sessionImages
        picks = other.picks
        notes = other.notes
        forms = other.forms
    }
    // The page's own state
    /// The popover that brings people into the work, or changes who is on it.
    package var crewOpen = false
    /// The popover that puts a temporary chat into a project.
    package var movingOpen = false
    /// The sessions on screen, which the view is read for (`session=`): the conversation in the
    /// middle, then the panel's. The server lays out only these, so a big run's view is a fraction
    /// of the whole.
    package var shownSessions: [SessionTarget] { Self.shown(panel: panel) }

    nonisolated static func shown(panel: RunPanel?) -> [SessionTarget] {
        [.member("lead")] + [panel?.session].compactMap { $0 }
    }
    package var reportOpen = false
    /// The delivery folded to one line (the lead at work, the collaborators at work…) is opened to read.
    package var reviewOpen = false
    /// Bumped to put the cursor in the lead's composer (「让负责人改…」).
    package var leadFocus = 0
    /// Turns and groups of calls the person opened or folded in each conversation (by session,
    /// then row id), for this opening of the run. Opening one reads the view again: what it shows
    /// comes with it (`viewPath`).
    package var sessionOpen: [SessionTarget: [Int: Bool]] = [:] {
        didSet {
            for target in shownSessions where Self.opened(sessionOpen[target]) != Self.opened(oldValue[target]) { bringOpened(target) }
        }
    }
    /// The turns that were in view as they ran while the person read further up: each stays open once it is
    /// over, so that what they read does not move, and folds when they are back at the newest (`SessionScroll`).
    package private(set) var sessionHeld: [SessionTarget: Set<Int>] = [:]

    /// Keep the turn of row `id` open when it is over.
    package func hold(_ id: Int, in target: SessionTarget) {
        guard sessionHeld[target, default: []].insert(id).inserted else { return }
        if sessionOpen[target]?[id] == nil { bringOpened(target) }
    }

    /// The conversations the person reads further up in, and how far up they asked for more of a long turn's work.
    @ObservationIgnored private var sessionAway: [SessionTarget: [Int]] = [:]

    /// The person reads further up: no view takes the rows that are there now from under them.
    package func away(_ target: SessionTarget) { sessionAway[target, default: []] += [] }

    /// The next of the older rows a long turn leaves out (`Served.Session.Row.older`).
    package func showOlder(from row: Int, in target: SessionTarget) {
        sessionAway[target, default: []].append(row)
        loadServed()
    }

    /// The rows the long turns of `target` are read from, besides their newest.
    private func readFrom(_ target: SessionTarget) -> [Int] { sessionAway[target].map { $0 + state.session(target).kept } ?? [] }

    /// Back at the newest: what is over folds, and the older rows go.
    package func release(_ target: SessionTarget) {
        sessionAway[target] = nil
        if sessionHeld[target] != nil { sessionHeld[target] = nil }
    }

    /// The rows open or folded otherwise than they start: as the person left them, and the turns held open.
    package func rowsOpen(in target: SessionTarget) -> [Int: Bool] {
        let clicks = sessionOpen[target] ?? [:]
        guard let held = sessionHeld[target] else { return clicks }
        return clicks.merging(held.map { ($0, true) }) { click, _ in click }
    }

    /// What the live view shown holds drawn of each session (`Drawing`); none before one is read.
    @ObservationIgnored private var hydrated: [SessionTarget: Drawing] = [:]
    /// The diffs opened for review, by path (`review(_:)`).
    @ObservationIgnored fileprivate var reviews: [String: DiffReview] = [:]
    /// Counts the live views put in place: a delta asked for under one does not go into another.
    @ObservationIgnored private var generation = 0

    /// Bring what the rows open in `target` now draw beyond what the view shown has (`GET /api/runs/{id}/drawn`):
    /// their events and lines go into it. Reading the whole view again for it sent half a megabyte,
    /// and the usage too, to add a few kilobytes. Folding rows draws less: nothing to read. A
    /// replayed position, or a view not yet read for this session, is read whole.
    private func bringOpened(_ target: SessionTarget) {
        let want = Self.opened(rowsOpen(in: target))
        guard replay == nil, let had = hydrated[target] else {
            if replay != nil { loadServed() }
            return
        }
        guard had.lacks(want) else { return }
        let path = viewPath(target, until: nil).replacingOccurrences(of: "/view?", with: "/drawn?")
            + "&had=" + had.open.map(String.init).joined(separator: ",")
        Task { [weak self] in
            guard let self else { return }
            let answer = try? await self.api.get(path)
            // The page moved to another session meanwhile: its own view is on its way, left alone.
            guard self.replay == nil, self.shownSessions.contains(target), let now = self.hydrated[target] else { return }
            switch now.answered(had, want: want, seq: answer?["seq"].int, shown: self.state.seq) {
            case .merge(let next):
                if let j = answer { self.state.add(drawn: j) }
                self.hydrated[target] = next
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
    /// Bumped to bring a row of a conversation into view: the bar's status goes through what waits
    /// on the person in the conversation with the lead (`nextMention`); 「在对话里看」 on a request above a
    /// composer goes to the call it asks about (`showAsked`).
    package var jump: Jump?
    package struct Jump: Equatable {
        package let target: SessionTarget
        package let row: Int
        package let n: Int
        /// When it was asked for: a conversation that opens because of it goes there on appearing,
        /// one opened later does not.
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

    /// Bring the next thing that waits on the person in the conversation into view, one at each call.
    package func nextMention() {
        let ids = shown.feed.mentions
        guard !ids.isEmpty else { return }
        let at = jump.flatMap { ids.firstIndex(of: $0.row) }
        showAsked(.member("lead"), row: ids[at.map { ($0 + 1) % ids.count } ?? 0])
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
        /// The work handed out that asks (`ServedCard.of`): the answer goes there.
        package let of: RecordRef?

        package init(target: SessionTarget, key: String, primary: QuickAction?, deny: QuickAction?, of: RecordRef? = nil) {
            self.target = target
            self.key = key
            self.primary = primary
            self.deny = deny
            self.of = of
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
    /// The events the audit log's filters leave. Which filter each kind shows under is the server's
    /// (`auditCategories` of `GET /api/meta`).
    package var audited: [Event] {
        let categories = store.meta["auditCategories"]
        return (log ?? []).filter { e in
            (auditCat == "all" || (categories[e.type.rawValue].string ?? "subtasks") == auditCat)
                && (auditSubtask.isEmpty || e.subtask == auditSubtask || e.data["target"].str == auditSubtask)
                && (auditActor.isEmpty || e.actor == auditActor || e.to == auditActor)
        }
    }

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
    /// The view on its way ahead of the record (`read`), until a view is asked for again: that one is the newer,
    /// and in the app's language now, which the address does not say.
    @ObservationIgnored private var ahead: Task<JSON?, Never>?
    @ObservationIgnored private var logTask: Task<Void, Never>?
    @ObservationIgnored private var usageTask: Task<Void, Never>?

    package init(id: String, owner: Owner, store: AppStore, within: Within? = nil) {
        self.within = within
        self.owner = owner
        self.id = id
        self.store = store
    }

    package var members: [JSON] { runJSON["snapshot"]["members"].array }
    package var projectId: String { runJSON["snapshot"]["project"]["id"].str }
    /// A conversation with one digital employee (`solos.kind` `chat`), shown as a chat page instead of a task's.
    package var isChat: Bool { kind == .chat }
    /// A Loop's session (`solos.kind` `loop`), shown as the Loop's page.
    package var isLoop: Bool { kind == .loop }
    /// A consolidation of a project memory (`solos.kind` `consolidation`), shown as its own page.
    package var isConsolidation: Bool { kind == .consolidation }
    var kind: RecordKind { RecordKind(runJSON["kind"].str) }

    package func read(keepPage: Bool = true) async {
        streamTask?.cancel()
        // The view goes out with the run's record, not after it.
        let path = viewPath(shownSessions[0], until: nil)
        let early = replay == nil && within == nil ? (path: path, view: Task { [api] in try? await api.get(path) }) : nil
        ahead = early?.view
        do {
            let data = try await api.get("\(reads)?events=0")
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
            if let r = replay, r > lastSeq { early?.view.cancel(); replay = nil } else { loadServed(early: ahead == early?.view ? early : nil) }
            // A subagent's has no stream: its record's says when it did more.
            if within == nil { subscribe() }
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
        guard isOpen else { return }
        let kind: Retry = retrying == .whole ? .whole : kind
        retryTask?.cancel()
        failures += 1
        retrying = kind
        let wait = backoff.delay(after: failures)
        retryTask = Task { [weak self] in
            try? await Task.sleep(for: wait)
            guard let self, !Task.isCancelled, self.isOpen else { return }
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
        work?.serviceBack()
        subagent?.serviceBack()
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
    func refreshLocalizedState() {
        work?.refreshLocalizedState()
        subagent?.refreshLocalizedState()
        loadServed()
    }

    package func close() {
        work?.close()
        subagent?.close()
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
                if !Task.isCancelled { self.store.fail(error, context: L.text("读取事件失败"), reading: "\(self.base)/events") { self.loadLog() } }
                return
            }
            guard !Task.isCancelled else { return }
            self.store.readWorked("\(self.base)/events")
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
        let caret = sessionCarets[target]
        suggestTasks[target] = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 120_000_000)
            guard let self, !Task.isCancelled else { return }
            let s = await self.fetchSuggestions(target, draft: draft, caret: caret)
            guard !Task.isCancelled else { return }
            // Not answered: what was offered before is for another draft, and ↩ would wait for this one's.
            self.suggestions[target] = s
        }
    }

    /// Read what reached the session of `target` from the resource library again.
    package func loadResources(_ target: SessionTarget) async {
        let path = "\(base)/resources?key=\(API.q(target.label))"
        do {
            sessionResources[target] = try await api.get(path)
            store.readWorked(path)
        } catch {
            if !Task.isCancelled { store.fail(error, context: L.text("读取会话的资源失败"), reading: path) { await self.loadResources(target) } }
        }
    }

    /// What the composer of `target` offers for `draft` right now: the answer already here for
    /// it, or asked at once (sending a draft typed faster than the list followed).
    package func offered(_ target: SessionTarget, draft: String) async -> Served.Session.Suggestions? {
        if let s = suggestions[target], s.draft == draft { return s }
        return await fetchSuggestions(target, draft: draft)
    }

    private func fetchSuggestions(_ target: SessionTarget, draft: String, caret: DraftCaret? = nil) async -> Served.Session.Suggestions? {
        let (before, after) = DraftCaret.cut(draft, at: caret)
        guard let j = try? await api.get("\(base)/suggest?key=\(API.q(target.label))&draft=\(API.q(before))&after=\(API.q(after))") else { return nil }
        return Served.Session.Suggestions(j, before: before, after: after)
    }

    /// The live view `view` is shown from now on, and in the same redraw each preview waiting for an
    /// event it covers goes in: a preview whose text went on record gives way to the record. What
    /// the view covers is its own `seq`, not the newest event the app had when it asked: the server
    /// works the view out when the request comes, so it may hold a record the app heard of only
    /// after asking. Counted from the asking, the record and its preview were drawn together until
    /// the next read, and the conversation, kept at its bottom, jumped back when the preview went.
    func show(view: Served.Record) {
        let open = Set(view.cards.map(\.key))
        for card in state.cards where !open.contains(card.key) { settle(card, in: composer(under: card)) }
        state = view
        viewSeq = view.seq
        showPreviews()
        if case .work? = panel { followWork() }
    }

    /// A live frame of the run's stream: the previews it brings wait for the view that covers its
    /// event (`seq`). One that says the view reads otherwise now (`view`), with no event of its own, has it
    /// read again.
    func received(live f: JSON) {
        let seq = f["seq"].int ?? 0
        for (key, p) in f["previews"].object { nextPreview[key] = (seq, p.isNull ? nil : LivePreview(p)) }
        showPreviews()
        if f["view"].bool == true { scheduleLoad() }
    }

    /// Put in place each preview whose event the view shown covers. A preview cleared because its
    /// text went on record waits for the view that has the record: cleared at once, the conversation
    /// shrank for the moment the view took to come and grew back, and jumped while an agent worked.
    private func showPreviews() {
        for (key, next) in nextPreview where next.seq <= viewSeq {
            if preview[key] != next.preview { preview[key] = next.preview }
            nextPreview[key] = nil
        }
        readSubagentOn()
    }

    /// The global stream says the lists show this run differently (`run`): it may have changed
    /// with no event of its own (it left the server's memory after its last event, or work it handed out
    /// moved on), so the page reads its view again.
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

    /// A Run action: done once however often it is sent (`commandId`), and judged by the server on what the record is when
    /// it arrives. Which event the page had got to goes unsaid: an agent at work writes them all the time. A 409 may have
    /// met the record between two states (a run just off the queue), so it is read again and the action sent once more.
    /// `to`: it goes to a piece of work handed out instead, shown here.
    @discardableResult
    package func act(_ action: RunAction, to: RecordRef? = nil) async -> Bool { await send(action, to: to) != .failed }

    /// What came of an action: done; an answer to a request already settled elsewhere, which changed
    /// nothing; or not done.
    private enum Outcome { case done, settled, failed }

    private func send(_ action: RunAction, to: RecordRef? = nil) async -> Outcome {
        guard replay == nil else { return .failed }
        var body = action.body
        body["commandId"] = JSON(UUID().uuidString)
        for attempt in 0..<2 {
            do {
                let answer = try await api.post("\(to.map { $0.owner.path($0.id) } ?? base)/actions", body)
                // An answer to a request settled elsewhere meanwhile: the server says so, in words.
                if let note = answer["note"].string {
                    store.show(note)
                    // The card answered here is still shown: read what is so.
                    scheduleLoad()
                    return .settled
                }
                if to != nil { scheduleLoad(); return .done }
                switch action {
                case .crew where owner == .solo && answer["owner"].string == Owner.run.rawValue:
                    // The chat became a task under the same id: its page is a task's from here on.
                    store.becameRun(id)
                    return .done
                case .crew, .project: await read()
                default: break
                }
                // Resuming (or messaging an interrupted run) makes it live again: reconnect.
                if !live, action.reopens {
                    await read()
                    // Opening a chat is the person looking at it: nothing to tell them.
                    if action != .open { store.show(action == .resumeRun ? L.text("已从中断处继续") : L.text("正在接上会话")) }
                }
                return .done
            } catch let err as APIError where err.status == 409 && attempt == 0 && to == nil {
                await read()
                continue
            } catch {
                store.fail(error)
                return .failed
            }
        }
        return .failed
    }

    // MARK: Members

    package struct Who {
        package let id, name, agentName, model: String; package let lead: Bool; package let m: JSON
        /// Their face.
        package let person: Person
        /// The digital employee it was made from, whose picture it shows; none for the person and Janus.
        package var employee = ""
        /// How it runs: the agent, the model, the effort and the permission mode, as the view
        /// words it (`MemberLine.setup`); empty for the person and Janus.
        package var setup = ""
        /// Which version of its employee it was made from (`MemberLine.version`); empty when unknown.
        package var version = ""

        /// What it is responsible for (the members snapshot's `duty`).
        package var duty: String { m["duty"].str }

        /// Someone on another record, known here by their face and name alone.
        package init(person: Person) {
            self.init(id: person.id, name: person.name, agentName: "", model: "", lead: false, m: .null, person: person)
        }

        init(id: String, name: String, agentName: String, model: String, lead: Bool, m: JSON, person: Person, employee: String = "", setup: String = "", version: String = "") {
            self.id = id
            self.name = name
            self.agentName = agentName
            self.model = model
            self.lead = lead
            self.m = m
            self.person = person
            self.employee = employee
            self.setup = setup
            self.version = version
        }
    }

    package func who(_ id: String) -> Who {
        func other(_ name: String) -> Who { Who(id: id, name: name, agentName: "", model: "", lead: false, m: .null, person: Person(id: id, name: name)) }
        if id == "user" { return other(L.text("你")) }
        if id == "janus" { return other("Janus") }
        guard let m = members.first(where: { $0["id"].str == id }) else { return other(id) }
        let name = m["name"].str, employee = m["employee"].str
        // The one member of a chat or a Loop holds the main session but leads nobody.
        let lead = m["lead"].truthy && !isChat && !isLoop
        let line = state.members.first { $0.id == id }
        let person = employee.isEmpty ? Person(id: m["agent"].str, name: name, agentKind: m["kind"].str)
            : Person(id: employee, name: name, hue: line?.hue ?? .grey, picture: true)
        return Who(id: id, name: name, agentName: m["agentName"].str, model: m["model"].str, lead: lead, m: m, person: person,
                   employee: employee, setup: line?.setup ?? "", version: line?.version ?? "")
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
    /// The review of `output`: the one begun before, with what the person wrote in it.
    package func review(_ output: Output) -> DiffReview {
        if let begun = reviews[output.path], begun.output == output { return begun }
        let new = DiffReview(run: self, output: output)
        if let begun = reviews[output.path] { new.takeComments(of: begun) }
        reviews[output.path] = new
        return new
    }

    /// Which of `diffs` the panel reviews: the one asked for (`changesOf`), else the whole task's.
    /// Each change of the whole task's diff is another file: while something written on an earlier
    /// one is not sent, that one stays, whose lines it is about.
    package func reviewed(_ diffs: [Output]) -> Output? {
        guard let asked = diffs.first(where: { $0.path == changesOf }) ?? diffs.first else { return nil }
        guard asked.ofRun else { return asked }
        let earlier = reviews.values.filter { $0.output.ofRun && $0.output.path != asked.path && $0.unsent }
        return earlier.min { $0.output.seq < $1.output.seq }?.output ?? asked
    }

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
