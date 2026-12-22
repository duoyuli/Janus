import Foundation
import JanusBase

// A run as the server works it out from its event log (`GET /api/runs/{id}/view`,
// `backend/crates/janus-view/src/lib.rs`): its subtasks, agents, requests, messages, deliveries, the shared board
// and where its delivery's review stands, with the board's words already written in the app's
// language. The app decodes it and computes none of it
// (docs/decisions/20261126-backend_owns_derived_state.md).

package struct Event: Identifiable, Hashable {
    package let seq: Int
    package let ts: Double
    package let type: EventKind
    package let actor: String
    package let to: String?
    package let subtask: String?
    package let attempt: Int?
    package let text: String
    package let data: JSON
    package let raw: JSON
    package var id: Int { seq }

    package init(_ j: JSON) {
        raw = j
        seq = j["seq"].int ?? 0
        ts = j["ts"].double ?? 0
        type = EventKind(wire: j["type"].str)
        actor = j["actor"].str
        to = j["to"].string
        subtask = j["subtask"].string
        attempt = j["attempt"].int
        text = j["text"].str
        data = j["data"]
    }
}

package struct Attempt {
    package let n: Int
    package let session: String
    package let start: Double
    let status: AttemptStatus
    /// Its status in the server's words and colour.
    package let pill: (String, Tone)
    let seq: Int
    let error: String?
    /// What `error` means and what to do, as the server read it.
    package let problem: Problem?
    /// When the attempt stopped running (succeeded, failed, cancelled, interrupted); nil while it runs.
    let end: Double?

    init(_ j: JSON) {
        n = j["n"].int ?? 0
        session = j["session"].str
        start = j["start"].double ?? 0
        status = AttemptStatus(rawValue: j["status"].str) ?? .running
        pill = servedPill(j["pill"])
        seq = j["seq"].int ?? 0
        error = j["error"].string
        problem = Problem(j["problem"])
        end = j["end"].double
    }
}

/// What an output is (`OutputKind` in `backend/crates/janus-model/src/run/event_data.rs`).
package enum OutputKind: String, CaseIterable {
    case report
    case subtaskChanges = "subtask_changes", runChanges = "run_changes"
}

package struct Output: Hashable {
    package let name, path, desc, hash: String
    /// Nil for a kind this app does not know.
    package let kind: OutputKind?
    let bytes: Int?
    /// The subtask it belongs to; empty for the whole run's changes (`run_changes`).
    package let subtask: String
    package let attempt: Int
    package let seq: Int
    let by: String

    init(_ j: JSON) {
        name = j["name"].str; kind = OutputKind(rawValue: j["kind"].str); path = j["path"].str; desc = j["desc"].str; hash = j["hash"].str
        bytes = j["bytes"].int
        subtask = j["subtask"].str
        attempt = j["attempt"].int ?? 0
        seq = j["seq"].int ?? 0
        by = j["by"].str
    }

    /// Changes to review: a subtask's (`subtask_changes`) or the whole run's against where it started
    /// (`run_changes`).
    package var isDiff: Bool { kind == .subtaskChanges || ofRun }
    /// The whole run's changes: everything accepting brings back, the lead's own edits included.
    package var ofRun: Bool { kind == .runChanges }
}

package struct Question {
    let key: String
    package let question: String
    let options: [String]
    let seq: Int
    let from: String
    let answer: String?

    init(_ j: JSON) {
        key = j["key"].str; question = j["question"].str; options = j["options"].strings
        seq = j["seq"].int ?? 0
        from = j["from"].str
        answer = j["answer"].string
    }
}

extension Served {
    /// Whose turn an open session is in, and whether that turn has ended (the session waits for a
    /// message). A closed session is no `Served.Turn` at all (`SubtaskState.session` is nil).
    enum Turn: Equatable {
        case agent(idle: Bool)
        case person(idle: Bool)

        /// A session that just opened: the agent at work.
        static let opened = Served.Turn.agent(idle: false)

        init(_ j: JSON) {
            let idle = j["idle"].bool ?? false
            self = j["person"].bool == true ? .person(idle: idle) : .agent(idle: idle)
        }

        var human: Bool { if case .person = self { return true } else { return false } }
        var idle: Bool { switch self { case .agent(let i), .person(let i): return i } }

    }
}

package struct SubtaskState {
    package let id: String
    package let title, description, member: String
    package let deps: [String]
    package let accept: [String]
    /// The scheduler's status: the page draws `pill`; the end-to-end state reports this one.
    package let status: SubtaskStatus
    /// Its status in the server's words and colour.
    package let pill: (String, Tone)
    /// Which attempt it is on, once tried more than once, in the server's words; nil before.
    package let attemptLabel: String?
    package let attempts: [Attempt]
    let progress: Double
    package let outputs: [Output]
    /// Its open session's turn; nil while it has none.
    let session: Served.Turn?
    var live: Bool { session != nil }
    /// The person holds the session (takeover or interrupt).
    var human: Bool { session?.human ?? false }
    /// The session's turn has ended and it waits for a message.
    var idle: Bool { session?.idle ?? false }
    /// The checks of its result, as the agent handed them in.
    package let checks: [JSON]
    package let verificationFailures: [String]
    let error: String
    package let question: Question?
    package let summary: String
    package let evidence: [String]
    /// The risks the executor reported with its result.
    package let risks: [String]
    package let verifies: String
    let handoff: String
    package let verdict: Verdict?
    /// Where the finished result disagrees with what the subtask left in the working directory.
    package let traceGaps: [String]
    /// What else its traces showed, no mismatch (files changed outside the working directory),
    /// in the server's words: shown plainly.
    package let traceNotes: [String]

    init(_ j: JSON) {
        id = j["id"].str; title = j["title"].str; description = j["description"].str; member = j["member"].str
        deps = j["deps"].strings
        accept = j["accept"].strings
        status = SubtaskStatus(j["status"].str)
        pill = servedPill(j["pill"])
        attemptLabel = j["attemptLabel"].string
        attempts = j["attempts"].array.map(Attempt.init)
        progress = j["progress"].double ?? 0
        outputs = j["outputs"].array.map(Output.init)
        session = j["session"].isNull ? nil : Served.Turn(j["session"])
        checks = j["checks"].array
        verificationFailures = j["verificationFailures"].strings
        error = j["error"].str
        question = j["question"].isNull ? nil : Question(j["question"])
        summary = j["summary"].str
        evidence = j["evidence"].strings
        risks = j["risks"].strings
        verifies = j["verifies"].str
        handoff = j["handoff"].str
        verdict = j["verdict"].string.flatMap(Verdict.init(rawValue:))
        traceGaps = j["traceGaps"].strings
        traceNotes = j["traceNotes"].strings
    }
}

/// A message sent to a session, followed from being sent to its delivery.
struct Msg {
    let id: String
    let text: String
    let by: String
    let to: String
    let subtask: String?
    let seq: Int
    /// Stored paths of the images sent with it; the server takes the lines naming them out of `text`.
    let images: [String]
    let delivery: MessageDelivery

    init(_ j: JSON) {
        id = j["id"].str; text = j["text"].str; by = j["by"].str; to = j["to"].str
        subtask = j["subtask"].string
        seq = j["seq"].int ?? 0
        images = j["images"].strings
        delivery = MessageDelivery(j["delivery"].str) ?? .pending
    }
}

/// Something in front of the person.
package struct InboxItem: Identifiable {
    /// What it belongs to: a decision the backend waits on (by its key), or a session whose turn
    /// ended and waits for the person to reply. Never read from the shape of a string.
    package enum Ref: Hashable {
        case decision(String)
        case session(SessionTarget)
    }
    package let kind: String
    let ref: Ref
    let seq: Int
    package var subtask: String?
    var member: String?
    /// The rest of the request: reason, recommend, question, options, schema, url, command …
    var d: JSON = [:]
    package var id: Ref { ref }
    /// The backend's key of the decision it answers; empty for a session's turn.
    package var key: String { if case .decision(let k) = ref { return k } else { return "" } }

    init(_ j: JSON) {
        kind = j["kind"].str
        seq = j["seq"].int ?? 0
        subtask = j["subtask"].string
        member = j["member"].string
        d = j["d"]
        // A session's turn names its conversation; anything else is a decision, by its key.
        if let target = j["session"].string.flatMap(SessionTarget.init(label:)) {
            ref = .session(target)
        } else {
            ref = .decision(j["key"].str)
        }
    }
}

package struct RunInfo {
    package var status = RunStatus.unknown
    package var goal = ""
    /// The goal the lead works toward now, when the person gave it a new one since `goal`.
    package var goalNow: String?
    /// Stored paths of the images pasted with the goal.
    package var images: [String] = []
    package var start: Double = 0
    var now: Double = 0
    package var paused = false
    package var workdir = ""
    /// The repository this run's own worktree was made from; empty for a run working in place.
    package var repo = ""
    /// The branch a run in a worktree started on, where accepting merges its result back; empty
    /// when it started on a detached HEAD.
    package var branch = ""
    /// Set once an acceptance merged a result back.
    package var merged = false
    var git = false
    var error = ""
    /// What `error` means and what to do, as the server read it.
    package var problem: Problem?
    /// A conversation with one digital employee rather than a goal: no board, no delivery, and
    /// its one member is not a lead.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    var chat: Bool { kind == .chat }
    /// A team Loop's session (`kind` `loop`): one member like a chat, woken on a rhythm.
    var loop: Bool { kind == .loop }
    package var kind = RecordKind.goal

    init() {}

    init(_ j: JSON) {
        status = RunStatus(j["status"].str)
        goal = j["goal"].str
        goalNow = j["goalNow"].string
        images = j["images"].strings
        start = j["start"].double ?? 0
        now = j["now"].double ?? 0
        paused = j["paused"].bool ?? false
        workdir = j["workdir"].str
        repo = j["repo"].str
        branch = j["branch"].str
        merged = j["merged"].bool ?? false
        git = j["git"].bool ?? false
        error = j["error"].str
        problem = Problem(j["problem"])
        kind = RecordKind(j["kind"].str)
    }
}

/// One delivery (`run.delivered`): what the lead handed over at the end of a round.
package struct ServedDelivery {
    let d: JSON
    package let seq: Int
    package let accepted: Double?
    /// Which delivery of the run it is, from 1.
    let n: Int
    /// The seq of the delivery before it (0 for the first): its round is what happened after that.
    let since: Int

    init(_ j: JSON) {
        d = j["d"]
        seq = j["seq"].int ?? 0
        accepted = j["accepted"].double
        n = j["n"].int ?? 1
        since = j["since"].int ?? 0
    }
}

extension Served {
    /// A record's view as the server serves it (`GET /api/runs/{id}/view`, `RecordView` in
    /// `backend/crates/janus-view/src/lib.rs`), with the events the app read for it.
    package struct Record {
        package var run = RunInfo()
        package var subtasks: [String: SubtaskState] = [:]
        package var order: [String] = []
        package var inbox: [InboxItem] = []
        package var outputs: [Output] = []
        var answers: [String: JSON] = [:]
        var msgs: [String: Msg] = [:]
        /// Every delivery, oldest first; the last is `latestDelivery`.
        package var deliveries: [ServedDelivery] = []
        /// The latest delivery, the one under review.
        package var latestDelivery: ServedDelivery? { deliveries.last }
        var board = BoardFacts()
        /// Where the latest delivery's review stands; nil before the first one, and for a chat or a Loop.
        package var review: ServedReview?
        /// Each conversation as the server serves it, by `SessionTarget.label` (`Served.Record.session`).
        var sessions: [String: JSON] = [:]
        /// The file changes the conversations' events carry, by event seq, in their order there.
        package var diffs: [Int: [ServedDiff]] = [:]
        /// Each event of the conversations in one line, by seq, as the server words it.
        package var lines: [Int: ServedLine] = [:]
        /// The card of each request waiting on the person, in the order they wait.
        package var cards: [ServedCard] = []
        /// The run card's status, as the server words it.
        package var capsule = (text: "", tone: Tone.gray)
        /// The members panel's rows, in the snapshot's order.
        package var members: [MemberLine] = []
        /// The audit page's system rules over the log: what each says, whether it is kept, and what it
        /// was checked over.
        package var audit: [(String, Bool, String)] = []
        /// Each subtask's acceptance evidence, by its id, as the server groups it.
        package var evidence: [String: SubtaskEvidence] = [:]
        /// The latest delivery's evidence: the round's numbers and each subtask's row.
        package var delivery: DeliveryEvidence?
        /// What can be done to the whole run now, as the server answers it.
        package var allowed = RunActions()
        /// What the run is called, as the lists call it.
        package var title = ""
        /// The audit page's line over its rules: whether they all hold, how many do not, what they were
        /// checked over (`auditLine`).
        package var auditLine = (ok: true, text: "", note: "")
        /// Nothing can be done in it any more: a stopped run the service no longer holds.
        package var readOnly = false
        /// At work at this position (its lead starting, or running), as the server says (`atWork`).
        package var atWork = false
        /// A finished consolidation of the team memory, as the server says it (`saved`, `forgotten`, `text`); `null` before.
        package var consolidated: JSON = .null
        /// Above the run card while it stopped short and can go on.
        package var resumeNote: String?
        /// Above the run card while Janus has paused the run itself: who broke off, why, and 「继续」.
        package var pauseNote: Problem?
        package var tokenNote: String?
        /// The Agents out of quota someone waits on, each with who could go on instead.
        package var quota: [QuotaWait] = []
        /// Who worked on what, when; nil for a chat and a Loop, and before a task starts.
        package var timeline: ServedTimeline?
        /// The run page's own lines and lists around the board, as the server writes them.
        package var page = ServedPage()
        /// The checks events carry (a result, a verification), by seq, as the server writes them
        /// (the view's `checks`, lines of its `checkLines`).
        package var checks: [Int: [CheckView]] = [:]
        /// Each subtask's topic, who is at work and what waits on the person, beside the lead's conversation.
        package var feed = Feed()
        /// The newest event the server folded in.
        package var seq = 0
        /// The events the conversation on screen is drawn from, in seq order, as the view brings them
        /// (`events=1`): not the run's whole log (`RecordModel.log`).
        package var events: [Event] = [] {
            didSet { infos = Self.infos(sessions, events: events) }
        }
        /// Each session's view (`session(_:)`), from `sessions` and `events`.
        private(set) var infos: [String: Served.Session] = [:]

        package init() {}

        package init(_ j: JSON) {
            run = RunInfo(j["run"])
            let ts = j["subtasks"].array.map(SubtaskState.init)
            order = ts.map(\.id)
            subtasks = Dictionary(ts.map { ($0.id, $0) }, uniquingKeysWith: { _, b in b })
            inbox = j["inbox"].array.map(InboxItem.init)
            outputs = j["outputs"].array.map(Output.init)
            answers = j["answers"].object
            msgs = Dictionary(j["msgs"].array.map(Msg.init).map { ($0.id, $0) }, uniquingKeysWith: { _, b in b })
            deliveries = j["deliveries"].array.map(ServedDelivery.init)
            board = BoardFacts(j["board"])
            review = j["review"].isNull ? nil : ServedReview(j["review"])
            sessions = j["sessions"].object
            diffs = Dictionary(j["diffs"].object.compactMap { k, v in Int(k).map { ($0, v.array.map(ServedDiff.init)) } }, uniquingKeysWith: { a, _ in a })
            lines = Dictionary(j["lines"].object.compactMap { k, v in Int(k).flatMap { s in ServedLine(v).map { (s, $0) } } }, uniquingKeysWith: { a, _ in a })
            cards = j["cards"].array.map(ServedCard.init)
            capsule = servedPill(j["capsule"])
            members = j["members"].array.map(MemberLine.init)
            audit = j["audit"].array.map { ($0["text"].str, $0["ok"].bool ?? false, $0["note"].str) }
            auditLine = (j["auditLine"]["ok"].bool ?? true, j["auditLine"]["text"].str, j["auditLine"]["note"].str)
            let lines = CheckView.table(j)
            evidence = j["evidence"].object.mapValues { SubtaskEvidence($0, lines: lines) }
            delivery = j["delivery"].isNull ? nil : DeliveryEvidence(j["delivery"], lines: lines)
            allowed = RunActions(answers: j["actions"].object)
            readOnly = j["readOnly"].bool ?? false
            atWork = j["atWork"].bool ?? false
            consolidated = j["consolidated"]
            title = j["title"].str
            resumeNote = j["resumeNote"].string
            pauseNote = Problem(j["pauseNote"])
            tokenNote = j["tokenNote"].string
            quota = j["board"]["pending"].array.compactMap(QuotaWait.init)
            timeline = ServedTimeline(j["timeline"])
            page = ServedPage(j["page"])
            checks = Dictionary(j["checks"].object.compactMap { k, v in Int(k).map { ($0, CheckView.list(v, in: lines)) } }, uniquingKeysWith: { a, _ in a })
            feed = Feed(j["feed"])
            seq = j["seq"].int ?? 0
            events = j["events"].array.map(Event.init)
            // An initializer sets `events` without its observer.
            infos = Self.infos(sessions, events: events)
        }

        /// Puts in conversation `key` as the view read for it has it (`other`), with what its rows are
        /// drawn from: the panel shows one conversation beside the one in the middle, and a view lays
        /// out only the one it was asked for.
        package mutating func add(session key: String, of other: Record) {
            guard let session = other.sessions[key] else { return }
            sessions[key] = session
            let more = other.events.filter { event($0.seq) == nil }
            lines.merge(other.lines) { mine, _ in mine }
            diffs.merge(other.diffs) { mine, _ in mine }
            checks.merge(other.checks) { mine, _ in mine }
            for (id, theirs) in other.page.subtasks where !theirs.trace.isEmpty { page.subtasks[id] = theirs }
            // Works the sessions out again, with the one put in.
            events = (events + more).sorted { $0.seq < $1.seq }
        }

        /// What rows just opened draw (`GET /api/runs/{id}/drawn`): their events, in seq order with
        /// those the view brought, and their lines; what the view has already stays as it is (it may
        /// be newer than the answer).
        package mutating func add(drawn j: JSON) {
            let more = j["events"].array.map(Event.init).filter { event($0.seq) == nil }
            if !more.isEmpty { events = (events + more).sorted { $0.seq < $1.seq } }
            for (k, v) in j["lines"].object {
                if let seq = Int(k), lines[seq] == nil, let line = ServedLine(v) { lines[seq] = line }
            }
        }

        package var orderedSubtasks: [SubtaskState] { order.compactMap { subtasks[$0] } }
        /// The one-click answers the server gives for request `item`.
        func actions(of item: InboxItem) -> [QuickAction] {
            board.pending.first { $0.you && $0.seq == item.seq && $0.kind == item.kind }?.actions ?? []
        }
        /// The event `seq` among those the view brought: they are in seq order.
        package func event(_ seq: Int) -> Event? {
            var lo = 0, hi = events.count
            while lo < hi {
                let mid = (lo + hi) / 2
                if events[mid].seq < seq { lo = mid + 1 } else { hi = mid }
            }
            return lo < events.count && events[lo].seq == seq ? events[lo] : nil
        }
    }
}

/// One member's row in the members panel, as the server works it out (`backend/crates/janus-view/src/card.rs`):
/// what it is doing, what it is on, and how its work in this run went.
package struct MemberLine {
    package let id: String
    /// How it runs: its Agent, model, effort and permission mode, in the server's words.
    package let setup: String
    /// 「数字员工第 3 版」: the version of its employee it was made from; none for older runs.
    package let version: String?
    let lead: Bool
    /// No longer in the team: what they did stays, nothing more goes to them.
    package let left: Bool
    /// What it is doing as a phase: the panel draws `pill`; the end-to-end state reports this one.
    package let phase: MemberStatus
    /// What it is doing, in the server's words and colour.
    package let pill: (String, Tone)
    package let line: String
    /// Its newest event while it works.
    let beat: Double?
    /// 「本次 2/3 首次通过 · 验证没通过 1」, for a collaborator whose subtasks ended.
    package let stats: String?
    let progress: Double?

    init(_ j: JSON) {
        id = j["id"].str
        setup = j["setup"].str
        version = j["version"].string
        lead = j["lead"].bool ?? false
        left = j["left"].bool ?? false
        phase = MemberStatus(j["phase"].str)
        pill = servedPill(j["pill"])
        line = j["line"].str
        beat = j["beat"].double
        stats = j["stats"].string
        progress = j["progress"].double
    }
}

/// What can be done to the whole run now, as the server answers it (the rule of the record's kind, `backend/crates/janus-model/src/record/ops.rs`):
/// each action by its `type` (`pause`, `resume`, `cancel`, `start`, `accept`, `resumeRun`,
/// `delete`), and why not. At a replayed position nothing can be done.
package struct RunActions {
    package var answers: [String: JSON] = [:]
    package init(answers: [String: JSON] = [:]) {
        self.answers = answers
    }
    package func ok(_ op: String) -> Bool { answers[op]?["ok"].bool ?? false }
    /// Why `op` cannot be done now; empty when it can.
    package func why(_ op: String) -> String { answers[op]?["why"].str ?? "" }
}

// MARK: - Shared board

/// Something that holds work up until someone acts, as the server words it.
struct PendingFact: Identifiable {
    let id: String
    let seq: Int?
    let title: String
    let text: String
    let subtasks: [String]
    let members: [String]
    let you: Bool
    let sub: String
    /// What it is (`question`, `approval`, `input`, `session`, `lead_stall`, `conflict` …).
    let kind: String
    /// Its kind in a word or two.
    let label: String
    /// Choices that answer the request in one click, where it is a plain choice.
    let actions: [QuickAction]

    init(_ j: JSON) {
        id = j["key"].str
        seq = j["seq"].int
        title = j["title"].str
        text = j["text"].str
        subtasks = j["subtasks"].strings
        members = j["members"].strings
        you = j["you"].bool ?? false
        sub = j["sub"].str
        kind = j["kind"].str
        label = j["label"].str
        actions = j["actions"].array.map(QuickAction.init)
    }
}

/// One click that settles a request: the request body the server prepared, sent as it is.
package struct QuickAction: Equatable {
    package let label: String
    package let help: String
    /// The answer the server suggests: the one ⌘↩ gives above the composer.
    package let prominent: Bool
    /// Offered but not to be picked (`help` says why).
    package let disabled: Bool
    /// An approval's plain refusal: the one ⌘⌫ gives above the composer.
    package let deny: Bool
    package let body: JSON

    package init(_ j: JSON) {
        label = j["label"].str
        help = j["help"].str
        prominent = j["prominent"].bool ?? false
        disabled = j["disabled"].bool ?? false
        deny = j["deny"].bool ?? false
        body = j["body"]
    }
}

/// What the shared board holds up, as the server words it; the board's results, handoffs and
/// decisions reach the app as posts in the lead's conversation (`Feed`).
struct BoardFacts {
    var pending: [PendingFact] = []

    init() {}

    init(_ j: JSON) {
        pending = j["pending"].array.map(PendingFact.init)
    }
}
/// What the run page shows around the board, as the server writes it (`page` of the view,
/// `backend/crates/janus-view/src/page.rs`): the delivery in one line and as text to copy, what the round
/// changed, the deliveries before, the lists of changes and files, each subtask's trace and setting.
package struct ServedPage {
    package struct Earlier { package let n: Int; package let seq: Int; package let line: String; package let accepted: Bool }
    package struct SubtaskPage {
        package var trace: [TraceRow] = []
        package var downstream: [String] = []
        package var structure = ""
        package var env: [(String, String)] = []
        package init(trace: [TraceRow] = [], downstream: [String] = [], structure: String = "", env: [(String, String)] = []) {
            self.trace = trace
            self.downstream = downstream
            self.structure = structure
            self.env = env
        }
    }

    /// The page's title, as the server names a run of its kind (`title`).
    package var title = ""
    /// How a stopped goal nothing can be done in stands, in the title bar (`subtitle`).
    package var subtitle: String?
    /// A consolidation that ended without finishing: what its page says (`unfinished`).
    package var unfinished: String?
    /// The delivery card's headings over what the round changed and its subtasks (`headings`).
    package var headings = (changes: "", subtasks: "")
    package var reviewLine: String?
    package var summary: String?
    package var progress: String?
    package var diff: Output?
    package var others: [JSON] = []
    /// The pages the lead published as Artifacts in the round (`changes.reports`).
    package var reports: [ReportLink] = []
    /// The round delivered nothing but those reports (`changes.reportOnly`).
    package var reportOnly = false
    /// Whether the delivery card shows the lead's conclusion: a report that is all there is stands for it.
    package var showsConclusion: Bool { !reportOnly }
    package var earlier: [Earlier] = []
    package var diffs: [Output] = []
    package var files: [Output] = []
    package var delivered: [RunDoc] = []
    /// Markdown files the agents wrote, not delivered yet, outside Git (`inspector.written`).
    package var written: [RunDoc] = []
    package var subtasks: [String: SubtaskPage] = [:]
    /// Where a run in its own worktree was made from and where its result goes (`git`).
    package var git: GitPlace?

    /// A report the lead published in a round: what opens it and what it is called.
    package struct ReportLink { package let artifact: String; package let version: Int; package let title: String }

    /// The server's `GitPlace`: two lines to read and the places the result can go instead.
    package struct GitPlace {
        package struct Target { package let label: String; package let chosen: Bool; package let body: JSON }
        package let from, to: String
        package let targets: [Target]
        /// How to see a result that is on a new branch: in words, and the command.
        package let look: (text: String, command: String)?
    }

    init() {}

    init(_ j: JSON) {
        title = j["title"].str
        subtitle = j["subtitle"].string
        unfinished = j["unfinished"].string
        headings = (j["headings"]["changes"].str, j["headings"]["subtasks"].str)
        reviewLine = j["reviewLine"].string
        summary = j["summary"].string
        progress = j["progress"].string
        diff = j["changes"]["diff"].isNull ? nil : Output(j["changes"]["diff"])
        others = j["changes"]["others"].array
        reports = j["changes"]["reports"].array.map { ReportLink(artifact: $0["artifact"].str, version: $0["version"].int ?? 1, title: $0["title"].str) }
        reportOnly = j["changes"]["reportOnly"].bool ?? false
        earlier = j["earlier"].array.map { Earlier(n: $0["n"].int ?? 0, seq: $0["seq"].int ?? 0, line: $0["line"].str, accepted: $0["accepted"].bool ?? false) }
        diffs = j["inspector"]["diffs"].array.map(Output.init)
        files = j["inspector"]["files"].array.map(Output.init)
        delivered = j["inspector"]["delivered"].array.map(RunDoc.init)
        written = j["inspector"]["written"].array.map(RunDoc.init)
        subtasks = j["subtasks"].object.mapValues { t in
            SubtaskPage(trace: t["trace"].array.map(TraceRow.init), downstream: t["downstream"].strings, structure: t["structure"].str,
                     env: t["env"].array.map { ($0["label"].str, $0["value"].str) })
        }
        let g = j["git"]
        git = g.isNull ? nil : GitPlace(from: g["from"].str, to: g["to"].str, targets: g["targets"].array.map {
            GitPlace.Target(label: $0["label"].str, chosen: $0["chosen"].bool ?? false, body: $0["body"])
        }, look: g["look"].isNull ? nil : (g["look"]["text"].str, g["look"]["command"].str))
    }
}

/// One row of a subtask's execution trace, as the server writes it (`TraceRow` in
/// `backend/crates/janus-view/src/page.rs`): an attempt's header, or an event with its mark, who did it, its
/// text and what it shows under that.
package struct TraceRow: Identifiable {
    package struct Attempt { package let title, agentName, session, place: String }
    /// Under the row: `checks` shows the view's `checks` at the row's seq, with the risks as `text`.
    package struct Detail { package let kind: DetailKind?; package let text: String; package let tone: Tone }
    /// What a row shows under its text (`Detail.kind` of `page.rs`): a call and its answer, a note,
    /// a command, or a result's checks.
    package enum DetailKind: String, CaseIterable { case call, note, code, checks }

    package let seq: Int
    package let ts: Double
    package let attempt: Attempt?
    package let mark: EventMark
    package let who: String
    package let text: String
    package let detail: Detail?
    package var id: Int { seq }

    init(_ j: JSON) {
        seq = j["seq"].int ?? 0
        ts = j["ts"].double ?? 0
        let a = j["attempt"]
        attempt = a.isNull ? nil : Attempt(title: a["title"].str, agentName: a["agentName"].str, session: a["session"].str, place: a["place"].str)
        mark = EventMark(j["mark"])
        who = j["who"].str
        text = j["text"].str
        let d = j["detail"]
        detail = d.isNull ? nil : Detail(kind: DetailKind(rawValue: d["kind"].str), text: d["text"].str, tone: d.tone())
    }
}

/// An event kind's symbol and colour, as the server names them (`event_mark`).
package struct EventMark {
    /// The symbol's name (`event_mark` in `backend/crates/janus-view/src/page.rs`).
    package enum Icon: String, CaseIterable {
        case created, stop, pause, start, next, assign, fail, retry, reopen, submit, done, output, handoff
        case question, escalate, reply, flag, delivered, blocked, forward, waiting, tool, route, quote
        case hand, interrupt, warning, stall, split, dot
    }

    /// Nil for a symbol this app does not know.
    package let icon: Icon?
    package let tone: Tone?

    init(_ j: JSON) {
        icon = Icon(rawValue: j["icon"].str)
        tone = j["tone"].string.flatMap(Tone.init(rawValue:))
    }
}
