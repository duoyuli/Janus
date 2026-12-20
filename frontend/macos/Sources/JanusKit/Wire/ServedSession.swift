import Foundation

/// Who a session view is about: a subtask's attempts, or everything one member did in the run. Subtask
/// ids and member ids are separate names (a subtask may be called `lead`), so the case is part of
/// every key built from it: drafts, pasted images, folds and inbox entries.
enum SessionTarget: Hashable {
    case subtask(String), member(String)
    /// Its key, as the server writes a conversation (`sessions::subtask_key`) and the end-to-end
    /// driver's `page` command names it: `subtask:T1`, `member:lead`.
    var label: String { switch self { case .subtask(let t): return "subtask:" + t; case .member(let a): return "member:" + a } }
    init?(label: String) {
        let p = label.split(separator: ":", maxSplits: 1).map(String.init)
        guard p.count == 2 else { return nil }
        switch p[0] {
        case "subtask": self = .subtask(p[1])
        case "member": self = .member(p[1])
        default: return nil
        }
    }
    var body: JSON { switch self { case .subtask(let t): return ["subtask": JSON(t), "member": ""]; case .member(let a): return ["subtask": "", "member": JSON(a)] } }
}

/// Whether a session's controls show under its composer and can be switched now
/// (`backend/crates/janus-view/src/sessions.rs`, `ControlsState`).
enum ControlsState: String {
    case hidden, ready
    /// A chat's session that is not open yet: shown greyed with their last values.
    case opening
}

extension Served {
    /// One session as the server works it out (`SessionView` in `backend/crates/janus-view/src/sessions.rs`):
    /// the events it shows, whether it is open, whose turn it is, what its composer offers, its
    /// rows in turns and what sits beside them (the types below).
    // @project-doc docs/architecture/20261213-macos_session_card.md#session_view
    struct Session {
        var evs: [Event]
        var open: Bool
        var human: Bool
        var idle: Bool
        /// The lead's first goal is done, but its session is still open for a regular conversation;
        /// or a chat, which is always a conversation.
        var converse: Bool
        /// A chat with one digital employee: sending reopens it whenever its session is gone.
        var chat: Bool
        var composer: SessionComposer
        /// Its newest turn runs: the session works on its own or on the person's message.
        var busy: Bool
        /// The line under the conversation that the agent is at it, with its thinking (`WorkingLine`):
        /// the detail level's while the turn runs, as the server says.
        var working: Bool
        /// Since when its running turn has sent nothing, as the server says; nil while it is not
        /// running or waits on the person.
        var quiet: SessionQuiet?
        /// The rows as served (`Served.Session.rows` applies the person's clicks).
        var rows: JSON
        var plan: [Served.Session.Step]
        var controls: [Served.Session.Control]
        /// Whether the controls show and can be switched now, as the server says (`ControlsState`).
        var controlsState: ControlsState
        var usage: Served.Session.Usage?
        /// A subtask's latest attempt's Git facts in one line.
        var git: String?
        /// What each section's opening event says about its session, by seq.
        var notes: [Int: Served.Session.Note]
        /// What its composer shows and offers.
        var mode: Served.Session.Mode
        var pending: [Served.Session.Pending]
        /// Its approvals and forms waiting on the person, oldest first: each one's key, and the row of
        /// the conversation it is about (the call an approval asks about), when there is one.
        var requests: [(key: String, row: Int?)]
        /// The person's newest message here that Esc in an empty composer takes back.
        var retract: Served.Session.Retract?

        /// `evs`: the session's own events, picked out once for all sessions (`Served.Record.infos`).
        init(_ j: JSON, evs: [Event]) {
            self.evs = evs
            open = j["open"].bool ?? false
            human = j["human"].bool ?? false
            idle = j["idle"].bool ?? false
            converse = j["converse"].bool ?? false
            chat = j["chat"].bool ?? false
            composer = SessionComposer(served: j["composer"].str, idle: idle)
            busy = j["busy"].bool ?? false
            working = j["working"].bool ?? false
            quiet = SessionQuiet(j["quiet"])
            rows = j["rows"]
            plan = j["plan"].array.map { Served.Session.Step(content: $0["content"].str, status: PlanStepStatus(rawValue: $0["status"].str)) }
            controls = j["controls"].array.map(Served.Session.Control.init)
            controlsState = ControlsState(rawValue: j["controlsState"].str) ?? .hidden
            usage = j["usage"].isNull ? nil : Served.Session.Usage(j["usage"])
            git = j["git"].string
            notes = Dictionary(j["notes"].object.compactMap { k, v in Int(k).map { ($0, Served.Session.Note(note: v["note"].str, git: v["git"].string)) } }, uniquingKeysWith: { a, _ in a })
            pending = j["pending"].array.map { Served.Session.Pending(id: $0["id"].str, text: $0["text"].str, delivery: MessageDelivery($0["delivery"].str) ?? .pending, label: $0["label"].str,
                                                           tone: $0.tone()) }
            requests = j["requests"].array.map { (key: $0["key"].str, row: $0["row"].int) }
            retract = Served.Session.Retract(j["retract"])
            mode = Served.Session.Mode(j["mode"])
        }
    }
}

extension Served.Record {
    /// The conversation of `target`: a subtask's attempts, or everything an agent did in the run (the
    /// lead's is a chat's or a Loop's one session).
    func session(_ target: SessionTarget) -> Served.Session {
        infos[target.label] ?? Served.Session(.null, evs: [])
    }

    /// Every session as the server served it, with its events picked out in one pass over the run:
    /// read on every redraw, so worked out once per update instead of a pass per read.
    static func infos(_ sessions: [String: JSON], events: [Event]) -> [String: Served.Session] {
        var of: [Int: [String]] = [:]
        for (key, j) in sessions {
            for seq in j["events"].array.compactMap(\.int) { of[seq, default: []].append(key) }
        }
        var evs: [String: [Event]] = [:]
        for e in events {
            for key in of[e.seq] ?? [] { evs[key, default: []].append(e) }
        }
        return sessions.reduce(into: [:]) { out, s in out[s.key] = Served.Session(s.value, evs: evs[s.key] ?? []) }
    }
}

/// What a session's composer offers. Replaying shows a past position, so nothing can be sent
/// whatever the session allowed at the time.
enum SessionComposer: Equatable {
    case replay
    /// The person has taken over the open session; `idle` when it waits for their message.
    case human(idle: Bool)
    /// The open session runs on its own; a message cuts in.
    case managed
    /// The run stopped part-way; sending resumes it.
    case interrupted
    /// The lead's goal is done and its session takes ordinary prompts (reopened first when not live).
    case converse
    /// No open session; a message waits for the agent's next one.
    case leave
    case ended

    init(served: String, idle: Bool) {
        switch served {
        case "replay": self = .replay
        case "human": self = .human(idle: idle)
        case "managed": self = .managed
        case "interrupted": self = .interrupted
        case "converse": self = .converse
        case "leave": self = .leave
        default: self = .ended
        }
    }
}

/// A running turn that has sent nothing for a while (`quiet` of the session view): from when to
/// say so, since when it counts, and the server's words.
struct SessionQuiet: Equatable {
    let since: Double
    let from: Double
    let text: String
    let help: String

    init?(_ j: JSON) {
        guard let since = j["since"].double, let from = j["from"].double else { return nil }
        self.since = since
        self.from = from
        text = j["text"].str
        help = j["help"].str
    }

    /// What the header says at `now` (ms): nothing before `from`, then the words and for how long.
    func line(at now: Double) -> String? {
        now >= from ? "\(text) · \(L.dur(now - since))" : nil
    }
}

/// A session's conversation as the server lays it out (`backend/crates/janus-view/src/turns.rs` and `aside.rs`):
/// its rows in turns at the display level the app asked for, the agent's plan, the controls and
/// commands it offers, this session's usage, its Git facts, the messages on their way to it and
/// the requests waiting above its composer. The app decodes them and applies only the person's own
/// clicks (`rows(_:events:open:)`); it groups and words nothing itself
/// (docs/decisions/20261126-backend_owns_derived_state.md).
// @project-doc docs/architecture/20261213-macos_session_card.md#session_turns
extension Served.Session {
    /// The space above a row: turns and sections stand apart, the blocks of one turn sit close.
    enum Gap: String {
        case none, round, block, half, line, loose
    }

    /// A file a turn changed: its lines added and removed over all its edits, and each edit as
    /// the event and the place of the change in its `diffs` (`Served.Record.diffs`).
    struct EditedFile: Equatable {
        let path: String
        let added: Int
        let removed: Int
        let changes: [Change]
        struct Change: Equatable { let seq: Int; let index: Int }

        init(_ j: JSON) {
            path = j["path"].str
            added = j["added"].int ?? 0
            removed = j["removed"].int ?? 0
            changes = j["changes"].array.map { Change(seq: $0["seq"].int ?? 0, index: $0["index"].int ?? 0) }
        }
    }

    /// The agent's line at the top of its turn.
    struct Head: Equatable {
        let turn: Int
        let member: String
        let running: Bool
        let start: Double
        let end: Double
        /// What the turn's tools did, after a running turn's clock.
        let stats: String
        /// A finished turn's line: how long it worked and what it did.
        let summary: String
        /// In the summary, the step a running turn is on: its newest call, worded by that call's
        /// line (`TurnHead`).
        let step: Int?
    }

    /// A long reply or a result the summary shows in brief: the opening the server cut (`text`;
    /// none for a result whose own words are short, which then hides only its checks and lines),
    /// and whether the person opened it whole.
    struct Folded: Equatable {
        let text: String?
        let open: Bool
    }

    /// What a served row is (`Row` in `backend/crates/janus-view/src/turns.rs`, its `kind`).
    enum RowKind: String, CaseIterable {
        case section, item, head, activity, text, edits, post
    }

    /// One row as it shows now. Ids are the server's: stable while events arrive.
    enum Row: Identifiable, Equatable {
        /// A section's opening event and what Janus injected under it.
        case section(Event, injected: [Event], gap: Gap)
        /// What opened a turn, or any single event shown as itself.
        case item(Event, gap: Gap)
        /// `open` is nil when the turn did nothing but reply.
        case head(id: Int, Head, open: Bool?, gap: Gap)
        /// Calls and thinking in a row under one line (`summary`); `open` nil: no line of their own.
        case activity(id: Int, events: [Event], open: Bool?, summary: String, gap: Gap)
        /// The agent's text, `reply` when it ended the turn; `folded` when the summary shows it in brief.
        case text(id: Int, events: [Event], reply: Bool, folded: Folded?, gap: Gap)
        case edits(id: Int, files: [EditedFile], gap: Gap)
        /// A team update, in the lead's conversation at its place (`Feed`); `folded` when the
        /// summary shows a result in brief.
        case post(id: Int, Post, folded: Folded?, gap: Gap)

        var id: Int {
            switch self {
            case .section(let e, _, _), .item(let e, _): return e.seq
            case .head(let id, _, _, _), .activity(let id, _, _, _, _), .text(let id, _, _, _, _), .edits(let id, _, _), .post(let id, _, _, _): return id
            }
        }

        var gap: Gap {
            switch self {
            case .section(_, _, let g), .item(_, let g), .head(_, _, _, let g), .activity(_, _, _, _, let g), .text(_, _, _, _, let g), .edits(_, _, let g), .post(_, _, _, let g): return g
            }
        }
    }

    /// The rows the server laid out (`rows` of a conversation), with the person's own clicks
    /// (`open`, by row id) applied: a folded turn leaves out what folds with it, an opened group of
    /// calls shows open. `events` finds an event by its seq.
    static func rows(_ served: JSON, events: @escaping (Int) -> Event?, open: [Int: Bool]) -> [Row] {
        let all = served.array
        let evs = { (j: JSON) in j.array.compactMap { $0.int.flatMap(events) } }
        // A row the summary shows in brief, as the person left it.
        let inSummary = { (r: JSON, id: Int) in r["open"].bool.map { Folded(text: r["summary"].string, open: open[id] ?? $0) } }
        // Each turn's line as it stands: the person's click, else how it starts.
        var folded = Set<Int>()
        for r in all where RowKind(rawValue: r["kind"].str) == .head {
            guard let start = r["open"].bool, let id = r["id"].int, let turn = r["turn"].int else { continue }
            if !(open[id] ?? start) { folded.insert(turn) }
        }
        var out: [Row] = []
        for r in all {
            let gap = Gap(rawValue: r["gap"].str) ?? .none
            let id = r["id"].int ?? 0
            let hidden = r["fold"].bool == true && r["turn"].int.map(folded.contains) == true
            if hidden { continue }
            switch RowKind(rawValue: r["kind"].str) {
            case .section:
                guard let e = r["seq"].int.flatMap(events) else { continue }
                out.append(.section(e, injected: evs(r["injected"]), gap: gap))
            case .item:
                guard let e = r["seq"].int.flatMap(events) else { continue }
                out.append(.item(e, gap: gap))
            case .head:
                let h = Head(turn: r["turn"].int ?? 0, member: r["member"].str, running: r["running"].bool ?? false,
                             start: r["start"].double ?? 0, end: r["end"].double ?? 0, stats: r["stats"].str, summary: r["summary"].str,
                             step: r["step"].int)
                out.append(.head(id: id, h, open: r["open"].bool.map { open[id] ?? $0 }, gap: gap))
            case .activity:
                let shown = evs(r["events"])
                let state = r["open"].bool.map { open[id] ?? $0 }
                // A folded group shows its own line without its calls, which the view brings once
                // the group is opened (`RecordModel.viewPath`); meanwhile it is drawn without them.
                guard !shown.isEmpty || !r["events"].array.isEmpty else { continue }
                out.append(.activity(id: id, events: shown, open: state, summary: r["summary"].str, gap: gap))
            case .text:
                let shown = evs(r["events"])
                guard !shown.isEmpty else { continue }
                out.append(.text(id: id, events: shown, reply: r["reply"].bool ?? false, folded: inSummary(r, id), gap: gap))
            case .edits:
                out.append(.edits(id: id, files: r["files"].array.map(EditedFile.init), gap: gap))
            case .post:
                out.append(.post(id: id, Post(r["post"]), folded: inSummary(r, id), gap: gap))
            case nil:
                continue
            }
        }
        return out
    }

    // MARK: Beside the conversation

    /// A step of the agent's plan, and how far it is (nil: a status this app does not know,
    /// shown as not started).
    struct Step: Equatable { let content: String; let status: PlanStepStatus? }

    /// A control the agent offers for its session, in its own terms; `label` is its name and the
    /// current choice's.
    struct Control: Equatable, Identifiable {
        let id: String
        let name: String
        /// `mode` for an ACP session mode, `config` for a config option.
        let via: String
        let current: String
        /// The current choice's name, as the server says.
        let value: String
        let label: String
        let options: [(value: String, name: String)]
        static func == (a: Control, b: Control) -> Bool { a.id == b.id && a.current == b.current && a.label == b.label }

        init(_ j: JSON) {
            id = j["id"].str; name = j["name"].str; via = j["via"].str; current = j["current"].str; value = j["value"].str; label = j["label"].str
            options = j["options"].array.map { (value: $0["value"].str, name: $0["name"].str) }
        }
    }

    /// This session's context and its last turn, as the meter shows them.
    struct Usage: Equatable {
        let percent: Int?
        /// `26%`, or `15.4K tokens` without a size.
        let meter: String
        let labels: String
        let help: String
        /// The ring's colour: amber once the context is nearly full, as the server judges it.
        let tone: Tone

        init(_ j: JSON) {
            percent = j["percent"].int; meter = j["meter"].str; labels = j["labels"].str; help = j["help"].str
            tone = j.tone()
        }
    }

    /// What a section's opening event says about its session: an attempt's note after its
    /// Agent, and where it works.
    struct Note: Equatable {
        let note: String
        let git: String?
    }

    /// A message on its way to the session, and the tray's badge for it, in the server's words
    /// and colour.
    struct Pending: Equatable {
        let id: String
        let text: String
        let delivery: MessageDelivery
        let label: String
        let tone: Tone
    }

    /// The person's message Esc takes back into the composer: its words as written and the
    /// stored paths of its images (`backend/crates/janus-view/src/aside.rs`, `Retract`).
    struct Retract: Equatable {
        let id: String
        let text: String
        let images: [String]

        init?(_ j: JSON) {
            guard !j.isNull else { return nil }
            id = j["id"].str; text = j["text"].str; images = j["images"].strings
        }
    }

    /// A command Janus answers itself in a session's composer (`JanusCommand` in
    /// `backend/crates/janus-view/src/suggest.rs`): it opens a panel of what the session has.
    enum JanusCommand: String, CaseIterable {
        case mcp, skills
    }

    /// What the composer offers for a draft (`GET /api/runs/{id}/suggest`).
    struct Suggestions: Equatable {
        struct Row: Equatable {
            let label: String
            let detail: String
            /// The heading above this row, when it starts a group.
            let group: String?
            /// Where a command comes from (`Agent`, `Skill`, `Janus`), grey after its name.
            let from: String?
            /// A Janus command: picking it opens what it shows.
            let janus: JanusCommand?
            /// The draft once this row is picked.
            let completion: String
        }

        /// The draft these are for.
        var draft = ""
        var rows: [Row] = []
        /// The arguments a command picked from the list still takes.
        var ghost: String?
        /// Over the commands when they are not the open session's own: they may change once it is.
        var note: String?
        /// Why the draft cannot be sent: it starts with `/` but names no command.
        var blocked: String?
        /// The draft is this Janus command: sending it opens what it shows, nothing is sent.
        var janus: JanusCommand?

        init() {}

        init(_ j: JSON, draft: String) {
            self.draft = draft
            rows = j["rows"].array.map { Row(label: $0["label"].str, detail: $0["detail"].str, group: $0["group"].string, from: $0["from"].string, janus: JanusCommand(rawValue: $0["janus"].str), completion: $0["completion"].str) }
            ghost = j["ghost"].string
            note = j["note"].string
            blocked = j["blocked"].string
            janus = JanusCommand(rawValue: j["janus"].str)
        }
    }
}

/// One file change an event carries, as the server worked it out (`RunView.diffs`): the changed
/// lines with three lines of context.
struct ServedDiff: Equatable {
    let path: String
    let added: Int
    let removed: Int
    /// `+` added, `-` removed, ` ` kept, and the line.
    let lines: [(mark: String, text: String)]
    static func == (a: ServedDiff, b: ServedDiff) -> Bool { a.path == b.path && a.lines.map(\.text) == b.lines.map(\.text) }

    init(_ j: JSON) {
        path = j["path"].str
        added = j["added"].int ?? 0
        removed = j["removed"].int ?? 0
        lines = j["lines"].array.map { (mark: $0["mark"].str, text: $0["text"].str) }
    }
}

/// A Markdown file of the run, as the inspector's 文件 page lists it (`page.inspector.delivered`,
/// `page.inspector.written`).
struct RunDoc: Equatable {
    let path: String
    let name: String
    /// The folder it is in, with `~`.
    let dir: String

    init(_ j: JSON) {
        path = j["path"].str
        name = j["name"].str
        dir = j["dir"].str
    }
}

/// What a conversation's session is writing and running right now, before it is on record, as
/// the run's stream sends it (`live` frames: `backend/crates/janus-view/src/preview.rs`).
// @project-doc docs/architecture/20261213-macos_session_card.md#live_preview
struct LivePreview: Equatable {
    struct Tool: Equatable {
        let title: String
        let tool: String
        let input: String
        let output: String
        let status: String
        /// The call in one line as it stands now, as the server words it.
        let verb: String
        let what: String
        let mono: Bool
    }

    var text = ""
    var thought = ""
    var tools: [String: Tool] = [:]

    init(_ j: JSON) {
        text = j["text"].str
        thought = j["thought"].str
        tools = j["tools"].object.mapValues {
            Tool(title: $0["title"].str, tool: $0["tool"].str, input: $0["input"].str, output: $0["output"].str, status: $0["status"].str,
                 verb: $0["verb"].str, what: $0["what"].str, mono: $0["mono"].bool ?? false)
        }
    }
}

/// One event of a conversation in one line, as the server words it (`backend/crates/janus-view/src/lines.rs`).
/// A reply has none: it is the agent's own text.
enum ServedLine {
    /// What a served line is (`Line` in `backend/crates/janus-view/src/lines.rs`, its `kind`).
    enum Kind: String, CaseIterable {
        case divider, attempt, note, prompt, bubbles, result, request, tool, thought, proposal, artifact
    }

    struct Bubble { let text: String; let images: [String]; let via: String; let insert: Bool }
    struct Tool {
        /// Where the call stands, as the server says.
        enum State: String {
            case waiting, running, done, failed, cancelled
            var running: Bool { self == .waiting || self == .running }
        }
        let board: Bool
        let tag: String
        let verb: String
        let what: String
        let mono: Bool
        let state: State
        /// How it ended, or that it waits, in a word.
        let badge: (text: String, tone: Tone)?
        let summary: String
        let files: String
        /// 「等你审批」 while the agent waits for the person to approve this call.
        let asks: String
        /// What the opened call leaves out of its whole input or output.
        let cut: [String]
        /// The SF Symbol before the line; none for Janus's own tools.
        let icon: String
        /// `用时 42 秒`, for a long call.
        let took: String
        /// What the agent said a command is for.
        let about: String
        /// The files it named: where each is, and how the line names it.
        let open: [CallFile]
        /// While it runs: the conversation whose live preview holds its newest frame.
        let preview: String
    }
    struct CallFile { let path: String; let name: String; let line: Int? }

    case divider(text: String, sub: String?, git: String?, images: [String])
    case attempt(title: String, git: String?, promptLabel: String)
    case note(String, Tone?)
    case prompt(label: String, hint: String)
    case bubbles([Bubble])
    case result(title: String, pills: [(String, Tone)], evidence: String?, risks: String?)
    case request(key: String, open: Bool, text: String, tone: Tone?, docked: String)
    case tool(Tool)
    /// A thought folded to how long the agent thought.
    case thought(label: String)
    case proposal(ProposalLine)
    case artifact(ArtifactLine)

    init?(_ j: JSON) {
        let tone = Tone(rawValue: j["tone"].str)
        switch Kind(rawValue: j["kind"].str) {
        case .divider: self = .divider(text: j["text"].str, sub: j["sub"].string, git: j["git"].string, images: j["images"].strings)
        case .attempt: self = .attempt(title: j["title"].str, git: j["git"].string, promptLabel: j["promptLabel"].str)
        case .note: self = .note(j["text"].str, tone)
        case .prompt: self = .prompt(label: j["label"].str, hint: j["hint"].str)
        case .bubbles: self = .bubbles(j["items"].array.map { Bubble(text: $0["text"].str, images: $0["images"].strings, via: $0["via"].str, insert: $0["insert"].bool ?? false) })
        case .result:
            self = .result(title: j["title"].str, pills: j["pills"].array.map { ($0["text"].str, $0.tone()) },
                           evidence: j["evidence"].string, risks: j["risks"].string)
        case .request: self = .request(key: j["key"].str, open: j["open"].bool ?? false, text: j["text"].str, tone: tone, docked: j["docked"].str)
        case .thought: self = .thought(label: j["label"].str)
        case .tool:
            self = .tool(Tool(board: j["board"].bool ?? false, tag: j["tag"].str, verb: j["verb"].str, what: j["what"].str, mono: j["mono"].bool ?? false,
                              state: Tool.State(rawValue: j["state"].str) ?? .done,
                              badge: j["badge"].isNull ? nil : (j["badge"]["text"].str, j["badge"].tone()),
                              summary: j["summary"].str, files: j["files"].str, asks: j["asks"].str, cut: j["cut"].strings,
                              icon: j["icon"].str, took: j["took"].str, about: j["about"].str,
                              open: j["open"].array.map { CallFile(path: $0["path"].str, name: $0["name"].str, line: $0["line"].int) },
                              preview: j["preview"].str))
        case .proposal: self = .proposal(ProposalLine(j))
        case .artifact: self = .artifact(ArtifactLine(j))
        case nil: return nil
        }
    }
}

/// The card a request waiting on the person is answered with, as the server words it
/// (`backend/crates/janus-view/src/cards.rs`), its form already read into fields.
// @project-doc docs/architecture/20261206-macos_run_page.md#request_cards
struct ServedCard {
    enum Kind: String { case question, decision, approval, link, form, session }
    struct Field {
        enum Kind: String { case choice, multi, bool, number, line, text }
        struct Choice: Hashable { let value: JSON; let label: String; let desc: String }
        let key: String
        let title: String
        let description: String
        let required: Bool
        let kind: Kind
        let choices: [Choice]
        /// The field for the person's own answer beside the choices, and its placeholder.
        let custom: (key: String, placeholder: String)?

        init(_ j: JSON) {
            key = j["key"].str; title = j["title"].str; description = j["description"].str
            required = j["required"].bool ?? false
            kind = Kind(rawValue: j["kind"].str) ?? .text
            choices = j["choices"].array.map { Choice(value: $0["value"], label: $0["label"].str, desc: $0["desc"].str) }
            custom = j["custom"].isNull ? nil : (key: j["custom"]["key"].str, placeholder: j["custom"]["placeholder"].str)
        }
    }

    /// How the person's answer is sent, as the server lays it out (`RequestCard.reply`): the body
    /// with their values still empty, the field each value goes into and what must be filled
    /// first. The app puts the values where it says and reads what is missing; the rules are the
    /// server's.
    struct Reply {
        struct Need: Equatable { let at: [String]; let title: String }
        let body: JSON
        let pick: String
        let text: String
        /// Where the text goes instead while no option is picked.
        let free: String
        let form: String
        let needs: [Need]

        init(_ j: JSON) {
            body = j["body"]; pick = j["pick"].str; text = j["text"].str; free = j["free"].str; form = j["form"].str
            needs = j["needs"].array.map { Need(at: $0["at"].strings, title: $0["title"].str) }
        }

        /// The body with the person's values in it, and the needs still unfilled.
        func fill(pick picked: String? = nil, text written: String = "", form values: [String: JSON] = [:]) -> (body: JSON, missing: [Need]) {
            var b = body
            let picked = picked ?? ""
            if !pick.isEmpty && !picked.isEmpty { b[pick] = JSON(picked) }
            if !text.isEmpty { b[picked.isEmpty && !free.isEmpty ? free : text] = JSON(written.trimmingCharacters(in: .whitespacesAndNewlines)) }
            if !form.isEmpty { b[form] = .object(values.filter { !Self.blank($0.value) }) }
            return (b, needs.filter { Self.blank($0.at.reduce(b) { $0[$1] }) })
        }

        private static func blank(_ v: JSON) -> Bool {
            switch v {
            case .null: return true
            case .string(let s): return s.isEmpty
            case .array(let a): return a.isEmpty
            default: return false
            }
        }
    }

    let kind: Kind
    let key: String
    let seq: Int
    let ts: Double
    let pill: (String, Tone)
    let member: String
    let title: String
    let text: String
    /// A line to read before answering: an approval holds characters that do not show.
    let warning: String
    let reason: String
    let command: String
    let url: String
    let facts: [(String, String)]
    let options: [String]
    let recommend: String
    let actions: [QuickAction]
    let impact: String
    let always: String
    let fields: [Field]
    let footnote: String
    /// The conversation a session's card opens.
    let session: SessionTarget?
    /// None for an approval, whose `actions` carry their bodies.
    let reply: Reply?
    /// It can be answered now, as the server says (`RequestCard.answerable`): a lead's decision
    /// also while the service does not hold the run, which answering it brings back.
    let answerable: Bool

    init(_ j: JSON) {
        kind = Kind(rawValue: j["kind"].str) ?? .session
        key = j["key"].str
        seq = j["seq"].int ?? 0
        ts = j["ts"].double ?? 0
        pill = (j["pill"]["text"].str, j["pill"].tone(.amber))
        member = j["member"].str
        title = j["title"].str
        text = j["text"].str
        warning = j["warning"].str
        reason = j["reason"].str
        command = j["command"].str
        url = j["url"].str
        facts = j["facts"].array.map { ($0[0].str, $0[1].str) }
        options = j["options"].strings
        recommend = j["recommend"].str
        actions = j["actions"].array.map(QuickAction.init)
        impact = j["impact"].str
        always = j["always"].str
        fields = j["fields"].array.map(Field.init)
        footnote = j["footnote"].str
        session = SessionTarget(label: j["session"].str)
        reply = j["reply"].isNull ? nil : Reply(j["reply"])
        answerable = j["answerable"].bool ?? false
    }
}

extension Served.Session {
    /// What a composer shows and offers, as the server works it out from its session: the state
    /// in a pill, the buttons, the placeholder (`keys`: add how to paste and send) and whether it
    /// takes a message.
    struct Mode {
        enum Act: String { case message, interrupt, takeOver, handBack, finish, resumeRun }
        struct Button { let act: Act; let label: String; let primary: Bool; let danger: Bool }
        let state: String
        let tone: Tone
        let buttons: [Button]
        let placeholder: String
        let keys: Bool
        let enabled: Bool

        init(_ j: JSON) {
            state = j["state"].str
            tone = j.tone()
            buttons = j["buttons"].array.compactMap { b in
                Act(rawValue: b["act"].str).map { Button(act: $0, label: b["label"].str, primary: b["primary"].bool ?? false, danger: b["danger"].bool ?? false) }
            }
            placeholder = j["placeholder"].str
            keys = j["keys"].bool ?? false
            enabled = j["enabled"].bool ?? false
        }
    }
}

/// Digital employees a chat proposed, as their card in the conversation reads (`Line::Proposal`):
/// who they are (new, or a change to a saved one), and whether the person still has them to save or
/// what became of them.
// @project-doc docs/domains/20261120-chats.md#proposed_employees
struct ProposalLine {
    enum State: String { case open, created, declined, replaced }
    struct Employee: Identifiable {
        let n: String
        let name: String
        let duty: String
        let initials: String
        let color: String
        let lead: Bool
        /// A change to a saved digital employee, not a new one.
        let change: Bool
        var id: String { n }
    }
    /// The `employees.proposed` event: creating or declining names it.
    let proposal: Int
    let title: String
    let employees: [Employee]
    let state: State
    let status: String
    /// Those made from it and those changed, `(id, name)`.
    let created: [(id: String, name: String)]
    let updated: [(id: String, name: String)]

    init(_ j: JSON) {
        proposal = j["proposal"].int ?? 0
        title = j["title"].str
        employees = j["employees"].array.map {
            Employee(n: $0["n"].str, name: $0["name"].str, duty: $0["duty"].str, initials: $0["displayInitials"].str,
                     color: $0["color"].truthy ? $0["color"].str : "#64748b", lead: $0["lead"].truthy, change: $0["change"].truthy)
        }
        state = State(rawValue: j["state"].str) ?? .replaced
        status = j["status"].str
        created = j["created"].array.map { (id: $0["id"].str, name: $0["name"].str) }
        updated = j["updated"].array.map { (id: $0["id"].str, name: $0["name"].str) }
    }
}

/// A version of a page an agent published, as its card in the conversation reads
/// (`Line::Artifact`): what it is, its files, and the artifact's newest version.
// @project-doc docs/domains/20261209-artifacts.md#artifact_card
struct ArtifactLine {
    let artifact: String
    let version: Int
    let title: String
    let description: String
    let meta: String
    let newest: Int
    /// Said once a newer version came; empty while this is the newest.
    let status: String

    init(_ j: JSON) {
        artifact = j["artifact"].str
        version = j["version"].int ?? 1
        title = j["title"].str
        description = j["description"].str
        meta = j["meta"].str
        newest = max(j["newest"].int ?? 1, version)
        status = j["status"].str
    }
}
