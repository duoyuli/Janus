import Foundation
import JanusBase

/// Who a session view is about: a subtask's attempts, or everything one member did in the run. Subtask
/// ids and member ids are separate names (a subtask may be called `lead`), so the case is part of
/// every key built from it: drafts, pasted images, folds and inbox entries.
package enum SessionTarget: Hashable {
    case subtask(String), member(String)
    /// Its key, as the server writes a conversation (`sessions::subtask_key`) and the end-to-end
    /// driver's `page` command names it: `subtask:T1`, `member:lead`.
    package var label: String { switch self { case .subtask(let t): return "subtask:" + t; case .member(let a): return "member:" + a } }
    package init?(label: String) {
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
package enum ControlsState: String {
    case hidden, ready
    /// A chat's session that is not open yet: shown greyed with their last values.
    case opening
}

extension Served {
    /// One session as the server works it out (`SessionView` in `backend/crates/janus-view/src/sessions.rs`):
    /// the events it shows, whether it is open, whose turn it is, what its composer offers, its
    /// rows in turns and what sits beside them (the types below).
    package struct Session {
        package var evs: [Event]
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
        package var working: Bool
        /// Since when its running turn has sent nothing, as the server says; nil while it is not
        /// running or waits on the person.
        package var quiet: SessionQuiet?
        /// The rows as served (`Served.Session.rows` applies the person's clicks).
        package var rows: JSON
        package var plan: [Served.Session.Step]
        /// Whether anything of the plan is left to do: it shows over the composer only then.
        package var planLeft: Bool
        package var controls: [Served.Session.Control]
        /// Whether the controls show and can be switched now, as the server says (`ControlsState`).
        package var controlsState: ControlsState
        package var usage: Served.Session.Usage?
        /// A subtask's latest attempt's Git facts in one line.
        package var git: String?
        /// What each section's opening event says about its session, by seq.
        var notes: [Int: Served.Session.Note]
        /// What its composer shows and offers.
        package var mode: Served.Session.Mode
        package var pending: [Served.Session.Pending]
        /// What its agent runs in the background, over the composer while it does.
        package var background: Served.Session.Background?
        /// Its approvals and forms waiting on the person, oldest first: each one's key, and the row of
        /// the conversation it is about (the call an approval asks about), when there is one.
        package var requests: [(key: String, row: Int?)]
        /// The person's newest message here that Esc in an empty composer takes back.
        package var retract: Served.Session.Retract?
        /// When each finished turn's reply was said, by its row.
        package let saidAt: [Int: String]
        /// In a chat: every file its turns changed, each once, the one changed last first.
        package let edited: [Served.Session.EditedFile]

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
            plan = j["plan"].array.map { Served.Session.Step(content: $0["content"].str, status: PlanStepStatus(rawValue: $0["status"].str), over: $0["over"].bool ?? false) }
            planLeft = j["planLeft"].bool ?? false
            controls = j["controls"].array.map(Served.Session.Control.init)
            controlsState = ControlsState(rawValue: j["controlsState"].str) ?? .hidden
            usage = j["usage"].isNull ? nil : Served.Session.Usage(j["usage"])
            git = j["git"].string
            notes = Dictionary(j["notes"].object.compactMap { k, v in Int(k).map { ($0, Served.Session.Note(note: v["note"].str, git: v["git"].string)) } }, uniquingKeysWith: { a, _ in a })
            pending = j["pending"].array.map { Served.Session.Pending(id: $0["id"].str, text: $0["text"].str, delivery: MessageDelivery($0["delivery"].str) ?? .pending, label: $0["label"].str,
                                                           tone: $0.tone(), images: $0["images"].strings, acts: $0["acts"].array.compactMap(Served.Session.WaitingButton.init)) }
            background = Served.Session.Background(j["background"])
            requests = j["requests"].array.map { (key: $0["key"].str, row: $0["row"].int) }
            retract = Served.Session.Retract(j["retract"])
            saidAt = Dictionary(j["saidAt"].object.compactMap { k, v in Int(k).map { ($0, v.str) } }, uniquingKeysWith: { a, _ in a })
            edited = j["edited"].array.map(Served.Session.EditedFile.init)
            mode = Served.Session.Mode(j["mode"])
        }
    }
}

extension Served.Record {
    /// The conversation of `target`: a subtask's attempts, or everything an agent did in the run (the
    /// lead's is a chat's or a Loop's one session).
    package func session(_ target: SessionTarget) -> Served.Session {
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
package struct SessionQuiet: Equatable {
    let since: Double
    let from: Double
    let text: String
    package let help: String

    init?(_ j: JSON) {
        guard let since = j["since"].double, let from = j["from"].double else { return nil }
        self.since = since
        self.from = from
        text = j["text"].str
        help = j["help"].str
    }

    /// What the header says at `now` (ms): nothing before `from`, then the words and for how long.
    package func line(at now: Double) -> String? {
        now >= from ? "\(text) · \(L.dur(now - since))" : nil
    }
}

/// A session's conversation as the server lays it out (`backend/crates/janus-view/src/turns.rs` and `aside.rs`):
/// its rows in turns at the display level the app asked for, the agent's plan, the controls and
/// commands it offers, this session's usage, its Git facts, the messages on their way to it and
/// the requests waiting above its composer. The app decodes them and applies only the person's own
/// clicks (`rows(_:events:open:)`); it groups and words nothing itself.
extension Served.Session {
    /// The space above a row: turns and sections stand apart, the blocks of one turn sit close.
    package enum Gap: String {
        case none, round, block, half, line, loose
    }

    /// A file a turn changed: its lines added and removed over all its edits, and each edit as
    /// the event and the place of the change in its `diffs` (`Served.Record.diffs`).
    package struct EditedFile: Equatable {
        package let path: String
        package let added: Int
        package let removed: Int
        package let changes: [Change]
        package struct Change: Equatable { package let seq: Int; package let index: Int }

        init(_ j: JSON) {
            path = j["path"].str
            added = j["added"].int ?? 0
            removed = j["removed"].int ?? 0
            changes = j["changes"].array.map { Change(seq: $0["seq"].int ?? 0, index: $0["index"].int ?? 0) }
        }
    }

    /// The agent's line at the top of its turn.
    package struct Head: Equatable {
        let turn: Int
        package let member: String
        package let running: Bool
        package let start: Double
        let end: Double
        /// What the turn's tools did, after a running turn's clock.
        package let stats: String
        /// A finished turn's line: how long it worked and what it did.
        package let summary: String
        /// In the summary, the step a running turn is on: its newest call, worded by that call's
        /// line (`TurnHead`).
        package let step: Int?
        /// What a running turn's agent last said it was thinking about, when it gave that a heading.
        package let heading: String?
        /// The first row of its work the view has, of a turn that is long or may become so (`Served.Session.kept`).
        let kept: Int?
    }

    /// A long reply or a result the summary shows in brief: the opening the server cut of a reply
    /// (`text`; a result has its line in `Post.brief`), and whether the person opened it whole.
    package struct Folded: Equatable {
        package let text: String?
        package let open: Bool
    }

    /// What a served row is (`Row` in `backend/crates/janus-view/src/turns.rs`, its `kind`).
    enum RowKind: String, CaseIterable {
        case section, item, head, activity, older, text, edits, post
    }

    /// One row as it shows now. Ids are the server's: stable while events arrive.
    package enum Row: Identifiable, Equatable {
        /// A section's opening event and what Janus injected under it.
        case section(Event, injected: [Event], gap: Gap)
        /// What opened a turn, or any single event shown as itself.
        case item(Event, gap: Gap)
        /// `open` is nil when the turn did nothing but reply.
        case head(id: Int, Head, open: Bool?, gap: Gap)
        /// Calls and thinking in a row under one line (`summary`); `open` nil: no line of their own.
        case activity(id: Int, events: [Event], open: Bool?, summary: String, gap: Gap)
        /// The older rows of a turn's work the view leaves out: `from` asks for the next of them (`RecordModel.showOlder`).
        case older(id: Int, count: Int, from: Int, gap: Gap)
        /// The agent's text, `reply` when it ended the turn; `folded` when the summary shows it in brief.
        case text(id: Int, events: [Event], reply: Bool, folded: Folded?, gap: Gap)
        case edits(id: Int, files: [EditedFile], gap: Gap)
        /// A team update, in the lead's conversation at its place (`Feed`); `folded` when the
        /// summary shows a result in brief.
        case post(id: Int, Post, folded: Folded?, gap: Gap)

        package var id: Int {
            switch self {
            case .section(let e, _, _), .item(let e, _): return e.seq
            case .head(let id, _, _, _), .activity(let id, _, _, _, _), .older(let id, _, _, _), .text(let id, _, _, _, _), .edits(let id, _, _), .post(let id, _, _, _): return id
            }
        }

        /// When what it shows began (ms), of a row made of events.
        package var at: Double? {
            switch self {
            case .section(let e, _, _), .item(let e, _): return e.ts
            case .activity(_, let es, _, _, _), .text(_, let es, _, _, _): return es.first?.ts
            default: return nil
            }
        }

        package var gap: Gap {
            switch self {
            case .section(_, _, let g), .item(_, let g), .head(_, _, _, let g), .activity(_, _, _, _, let g), .older(_, _, _, let g), .text(_, _, _, _, let g), .edits(_, _, let g), .post(_, _, _, let g): return g
            }
        }
    }

    /// Where the work of its long turns starts in the view: what the next one is asked to start from as well, while the
    /// person reads further up, so that nothing goes from under them.
    package var kept: [Int] { rows.array.compactMap { $0["kept"].int } }

    /// The rows the server laid out (`rows` of a conversation), with the person's own clicks
    /// (`open`, by row id) applied: a folded turn leaves out what folds with it, an opened group of
    /// calls shows open. `events` finds an event by its seq.
    package static func rows(_ served: JSON, events: @escaping (Int) -> Event?, open: [Int: Bool]) -> [Row] {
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
            // Its changes are in view where the running turn made them: the card is for when it is folded.
            if r["whileFolded"].bool == true, r["turn"].int.map(folded.contains) != true { continue }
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
                             step: r["step"].int, heading: r["heading"].string, kept: r["kept"].int)
                out.append(.head(id: id, h, open: r["open"].bool.map { open[id] ?? $0 }, gap: gap))
            case .activity:
                let shown = evs(r["events"])
                let state = r["open"].bool.map { open[id] ?? $0 }
                // A folded group shows its own line without its calls, which the view brings once
                // the group is opened (`RecordModel.viewPath`); meanwhile it is drawn without them.
                guard !shown.isEmpty || !r["events"].array.isEmpty else { continue }
                out.append(.activity(id: id, events: shown, open: state, summary: r["summary"].str, gap: gap))
            case .older:
                out.append(.older(id: id, count: r["count"].int ?? 0, from: r["from"].int ?? 0, gap: gap))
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
    /// shown as not started); `over` once nothing more comes of it.
    package struct Step: Equatable { package let content: String; package let status: PlanStepStatus?; package let over: Bool }

    /// A control the agent offers for its session, in its own terms; `label` is its name and the
    /// current choice's.
    package struct Control: Equatable, Identifiable {
        package let id: String
        package let name: String
        /// `mode` for an ACP session mode, `config` for a config option.
        package let via: String
        package let current: String
        /// The current choice's name, as the server says.
        package let value: String
        package let label: String
        package let options: [(value: String, name: String)]
        package static func == (a: Control, b: Control) -> Bool { a.id == b.id && a.current == b.current && a.label == b.label }

        package init(_ j: JSON) {
            id = j["id"].str; name = j["name"].str; via = j["via"].str; current = j["current"].str; value = j["value"].str; label = j["label"].str
            options = j["options"].array.map { (value: $0["value"].str, name: $0["name"].str) }
        }
    }

    /// This session's context and its last turn, as the meter shows them.
    package struct Usage: Equatable {
        package let percent: Int?
        /// `26%`, or `15.4K tokens` without a size.
        package let meter: String
        package let labels: String
        package let help: String
        /// The ring's colour: amber once the context is nearly full, as the server judges it.
        package let tone: Tone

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
    package struct Pending: Equatable {
        package let id: String
        package let text: String
        package let delivery: MessageDelivery
        package let label: String
        package let tone: Tone
        /// Stored paths of its images.
        package let images: [String]
        /// What the person can still do to it, as the server words it.
        package let acts: [WaitingButton]
    }

    /// What the person does to a message that waits (`WaitingAct` in `backend/crates/janus-view/src/waiting.rs`).
    package enum WaitingAct: String, CaseIterable {
        case sendNow, edit, delete
    }

    package struct WaitingButton: Equatable {
        package let act: WaitingAct
        package let label: String
        package let help: String

        init?(_ j: JSON) {
            guard let act = WaitingAct(rawValue: j["act"].str) else { return nil }
            self.act = act
            label = j["label"].str; help = j["help"].str
        }
    }

    /// The person's message Esc takes back into the composer: its words as written and the
    /// stored paths of its images (`backend/crates/janus-view/src/aside.rs`, `Retract`).
    package struct Retract: Equatable {
        package let id: String
        package let text: String
        package let images: [String]

        init?(_ j: JSON) {
            guard !j.isNull else { return nil }
            id = j["id"].str; text = j["text"].str; images = j["images"].strings
        }
    }

    /// A command Janus answers itself in a session's composer (`JanusCommand` in
    /// `backend/crates/janus-view/src/suggest.rs`): it opens a panel of what the session has.
    package enum JanusCommand: String, CaseIterable {
        case mcp, skills
    }

    /// What the composer offers for a draft (`GET /api/runs/{id}/suggest`, `POST /api/start/suggest`).
    package struct Suggestions: Equatable {
        package struct Row: Equatable {
            package let label: String
            package let detail: String
            /// The heading above this row, when it starts a group.
            package let group: String?
            /// Where a command comes from (`Agent`, `Skill`, `Janus`), grey after its name.
            package let from: String?
            /// A Janus command: picking it opens what it shows.
            package let janus: JanusCommand?
            /// The draft once this row is picked, and where the caret is in it then.
            package let completion: String
            package let caret: Int
        }

        /// The draft these are for, as it was before and after the caret.
        package var before = "", after = ""
        package var draft: String { before + after }
        package var rows: [Row] = []
        /// The arguments a command picked from the list still takes.
        package var ghost: String?
        /// Over the commands when they are not the open session's own: they may change once it is.
        package var note: String?
        /// Why the draft cannot be sent: it starts with `/` but names no command.
        package var blocked: String?
        /// The draft is this Janus command: sending it opens what it shows, nothing is sent.
        package var janus: JanusCommand?

        init() {}

        package init(_ j: JSON, before: String, after: String = "") {
            self.before = before
            self.after = after
            rows = j["rows"].array.map { Row(label: $0["label"].str, detail: $0["detail"].str, group: $0["group"].string, from: $0["from"].string, janus: JanusCommand(rawValue: $0["janus"].str), completion: $0["completion"].str, caret: $0["caret"].int ?? 0) }
            ghost = j["ghost"].string
            note = j["note"].string
            blocked = j["blocked"].string
            janus = JanusCommand(rawValue: j["janus"].str)
        }

        /// Whether these are for the draft as it is now, the caret where it is.
        package func fits(_ draft: String, at caret: DraftCaret?) -> Bool { DraftCaret.cut(draft, at: caret) == (before, after) }

        /// Whether the draft is still the word these were offered for, with a letter more or less: they stay
        /// in view until the server has said what there is for it now.
        package func leads(to draft: String, at caret: DraftCaret?) -> Bool {
            let now = DraftCaret.cut(draft, at: caret)
            let (short, long) = now.before.count < before.count ? (now.before, before) : (before, now.before)
            return now.after == after && long.hasPrefix(short) && !long.dropFirst(short.count).contains(where: \.isWhitespace)
        }
    }
}

/// One file change an event carries, as the server worked it out (`RunView.diffs`): the changed
/// lines with three lines of context.
package struct ServedDiff: Equatable {
    package let path: String
    package let added: Int
    package let removed: Int
    package let lines: [Line]
    /// How many changed lines come after the last of `lines`.
    package let rest: Int

    package struct Line: Equatable {
        /// `+` added, `-` removed, ` ` kept.
        package let mark: String
        package let text: String
        /// Its number in the file, a removed line's the one it had; nil where nobody said.
        package let line: Int?
    }

    init(_ j: JSON) {
        path = j["path"].str
        added = j["added"].int ?? 0
        removed = j["removed"].int ?? 0
        lines = j["lines"].array.map { Line(mark: $0["mark"].str, text: $0["text"].str, line: $0["line"].int) }
        rest = j["rest"].int ?? 0
    }

    private init(_ whole: ServedDiff, lines: [Line]) {
        (path, added, removed, rest) = (whole.path, whole.added, whole.removed, whole.rest)
        self.lines = lines
    }

    /// Its first `n` lines.
    package func first(_ n: Int) -> ServedDiff { lines.count <= n ? self : ServedDiff(self, lines: Array(lines.prefix(n))) }
}

/// A command, the end of what it wrote, and what that leaves out in the server's words, empty for nothing
/// (`backend/crates/janus-view/src/output.rs`).
package struct OutputTail: Equatable {
    package let command: String
    package let text: String
    package let cut: String

    init?(_ j: JSON) {
        guard !j.isNull else { return nil }
        (command, text, cut) = (j["command"].str, j["text"].str, j["cut"].str)
    }
}

/// A Markdown file of the run, as the panel's 产出 lists it (`page.inspector.delivered`,
/// `page.inspector.written`).
package struct RunDoc: Equatable {
    package let path: String
    package let name: String
    /// The folder it is in, with `~`.
    package let dir: String

    init(_ j: JSON) {
        path = j["path"].str
        name = j["name"].str
        dir = j["dir"].str
    }
}

/// What a conversation's session is writing and running right now, before it is on record, as
/// the run's stream sends it (`live` frames: `backend/crates/janus-view/src/preview.rs`).
package struct LivePreview: Equatable {
    package struct Tool: Equatable {
        package let title: String
        let tool: String
        package let input: String
        package let output: String
        /// The end of what a command wrote so far.
        package let tail: OutputTail?
        let status: String
        /// The call in one line as it stands now, as the server words it.
        package let verb: String
        package let what: String
        package let mono: Bool
    }

    package var text = ""
    package var thought = ""
    /// What it says it is thinking about, when it gave that a heading.
    package var heading: String?
    package var tools: [String: Tool] = [:]
    /// The last lines of what runs in the background, by its id.
    package var background: [String: String] = [:]
    /// The agents it handed work to by itself that are at work, by id.
    package var subagents: [String: Subagent] = [:]

    package init(_ j: JSON) {
        text = j["text"].str
        thought = j["thought"].str
        heading = j["heading"].string
        tools = j["tools"].object.mapValues {
            Tool(title: $0["title"].str, tool: $0["tool"].str, input: $0["input"].str, output: $0["output"].str, tail: OutputTail($0["tail"]), status: $0["status"].str,
                 verb: $0["verb"].str, what: $0["what"].str, mono: $0["mono"].bool ?? false)
        }
        background = j["background"].object.mapValues(\.str)
        subagents = j["subagents"].object.mapValues { Subagent(doing: $0["doing"].str, moved: $0["moved"].int ?? 0) }
    }
}

/// One event of a conversation in one line, as the server words it (`backend/crates/janus-view/src/lines.rs`).
/// A reply has none: it is the agent's own text.
package enum ServedLine {
    /// What a served line is (`Line` in `backend/crates/janus-view/src/lines.rs`, its `kind`).
    enum Kind: String, CaseIterable {
        case divider, attempt, note, prompt, bubbles, tool, thought, proposal, artifact, dispatched, handedBack, act, asked, submitted, found, merged, subagent
    }

    /// `by`: handed over by the conversation that handed the work out, not said by the person.
    package struct Bubble { package let text: String; package let images: [String]; package let via: String; package let insert: Bool; package let by: HandedOut? }
    package struct Tool {
        /// Where the call stands, as the server says.
        package enum State: String {
            case waiting, running, done, failed, cancelled
            package var running: Bool { self == .waiting || self == .running }
        }
        /// Janus's own: only what it did, with nothing to open.
        package let board: Bool
        package let verb: String
        package let what: String
        package let mono: Bool
        package let state: State
        /// How it ended, or that it waits, in a word.
        package let badge: (text: String, tone: Tone)?
        package let summary: String
        package let files: String
        /// 「等你审批」, 「等项目主控审批」 while the agent waits for someone to approve this call.
        package let asks: String
        /// What the opened call leaves out of its whole input or output.
        package let cut: [String]
        /// The SF Symbol before the line.
        package let icon: String
        /// `用时 42 秒`, for a command, and any other call that took long.
        package let took: String
        /// The end of what a command wrote; while it runs, its newest frame has it.
        package let tail: OutputTail?
        /// Since when a command still out has been running.
        package let since: Double?
        /// What the agent said a command is for.
        package let about: String
        /// The files it named: where each is, and how the line names it.
        package let open: [CallFile]
        /// While it runs: the conversation whose live preview holds its newest frame.
        package let preview: String
    }
    package struct CallFile { package let path: String; package let name: String; package let line: Int? }

    case divider(text: String, sub: String?, git: String?, images: [String])
    case attempt(title: String, git: String?, promptLabel: String)
    case note(String, Tone?)
    case prompt(label: String, hint: String)
    case bubbles([Bubble])
    case tool(Tool)
    /// A thought folded to how long the agent thought.
    case thought(label: String)
    case proposal(ProposalLine)
    case artifact(ArtifactLine)
    /// Work handed out to others, by its record's id: `ServedPage.dispatched` has how it stands.
    case dispatched(id: String)
    case handedBack(HandedBack)
    /// Something done to work, a question or an issue that is there already.
    case act(Shown.Act)
    case asked(Shown.Asked)
    case submitted(Shown.Submitted)
    case found(Shown.Found)
    case merged(Shown.Brought)
    /// Work handed to an agent of the agent's own.
    case subagent(ServedSubagent)

    init?(_ j: JSON) {
        let tone = Tone(rawValue: j["tone"].str)
        switch Kind(rawValue: j["kind"].str) {
        case .divider: self = .divider(text: j["text"].str, sub: j["sub"].string, git: j["git"].string, images: j["images"].strings)
        case .attempt: self = .attempt(title: j["title"].str, git: j["git"].string, promptLabel: j["promptLabel"].str)
        case .note: self = .note(j["text"].str, tone)
        case .prompt: self = .prompt(label: j["label"].str, hint: j["hint"].str)
        case .bubbles: self = .bubbles(j["items"].array.map { Bubble(text: $0["text"].str, images: $0["images"].strings, via: $0["via"].str, insert: $0["insert"].bool ?? false, by: HandedOut($0["by"])) })
        case .thought: self = .thought(label: j["label"].str)
        case .tool:
            self = .tool(Tool(board: j["board"].bool ?? false, verb: j["verb"].str, what: j["what"].str, mono: j["mono"].bool ?? false,
                              state: Tool.State(rawValue: j["state"].str) ?? .done,
                              badge: j["badge"].isNull ? nil : (j["badge"]["text"].str, j["badge"].tone()),
                              summary: j["summary"].str, files: j["files"].str, asks: j["asks"].str, cut: j["cut"].strings,
                              icon: j["icon"].str, took: j["took"].str, tail: OutputTail(j["tail"]), since: j["since"].double, about: j["about"].str,
                              open: j["open"].array.map { CallFile(path: $0["path"].str, name: $0["name"].str, line: $0["line"].int) },
                              preview: j["preview"].str))
        case .proposal: self = .proposal(ProposalLine(j))
        case .artifact: self = .artifact(ArtifactLine(j))
        case .dispatched: self = .dispatched(id: j["id"].str)
        case .handedBack: self = .handedBack(HandedBack(j))
        case .act: self = .act(Shown.Act(j))
        case .asked: self = .asked(Shown.Asked(j))
        case .submitted: self = .submitted(Shown.Submitted(j))
        case .found: self = .found(Shown.Found(j))
        case .merged: self = .merged(Shown.Brought(j))
        case .subagent: self = .subagent(ServedSubagent(j))
        case nil: return nil
        }
    }
}

/// The card a request waiting on the person is answered with, as the server words it
/// (`backend/crates/janus-view/src/cards.rs`), its form already read into fields.
package struct ServedCard {
    package enum Kind: String { case question, decision, approval, plan, link, form, session }
    package struct Field {
        package enum Kind: String { case choice, multi, bool, number, line, text }
        package struct Choice: Hashable { package let value: JSON; package let label: String; package let desc: String }
        package let key: String
        package let title: String
        package let description: String
        package let required: Bool
        package let kind: Kind
        package let choices: [Choice]
        /// The field for the person's own answer beside the choices, and its placeholder.
        package let custom: (key: String, placeholder: String)?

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
    package struct Reply {
        package struct Need: Equatable { let at: [String]; package let title: String }
        package let body: JSON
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
        package func fill(pick picked: String? = nil, text written: String = "", form values: [String: JSON] = [:]) -> (body: JSON, missing: [Need]) {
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

    /// A piece of work handed out, as a card it asks with names it.
    package struct Asker {
        package let ref: RecordRef
        /// Who of those on it asks.
        package let by: Person?
        /// The folder it works in.
        package let folder: String

        init?(_ j: JSON) {
            guard let ref = RecordRef(j) else { return nil }
            self.ref = ref
            by = j["by"].isNull ? ref.people.first : Person(j["by"])
            folder = j["folder"].str
        }
    }

    /// The words the person wrote on it: the note, then each text of the form under its field's name.
    /// What is only picked can be picked again.
    package func written(note: String, form: [String: JSON]) -> String {
        var lines = [note.trimmingCharacters(in: .whitespacesAndNewlines)]
        for f in fields {
            let key = f.kind == .line || f.kind == .text ? f.key : f.custom?.key
            guard let text = key.flatMap({ form[$0]?.string })?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { continue }
            lines.append(L.text("\(f.title)：\(text)"))
        }
        return lines.filter { !$0.isEmpty }.joined(separator: "\n")
    }

    package let kind: Kind
    package let key: String
    /// 「#4」, what the person and the agents call it by; empty for one from before requests had numbers.
    package let code: String
    package let seq: Int
    package let ts: Double
    package let pill: (String, Tone)
    package let member: String
    package let title: String
    package let text: String
    /// A line to read before answering: an approval holds characters that do not show.
    package let warning: String
    package let reason: String
    package let command: String
    package let url: String
    package let facts: [(String, String)]
    package let options: [String]
    package let recommend: String
    package let actions: [QuickAction]
    package let impact: String
    package let always: String
    package let fields: [Field]
    package let footnote: String
    /// The conversation a session's card opens.
    package let session: SessionTarget?
    /// None for an approval, whose `actions` carry their bodies; a plan's sends what to change in it.
    package let reply: Reply?
    /// It can be answered now, as the server says (`RequestCard.answerable`): a lead's decision
    /// also while the service does not hold the run, which answering it brings back.
    package let answerable: Bool
    /// The work handed out that asks: the card shows where it was handed out, and is answered there. Nil for one of this record's own.
    package let of: Asker?
    /// The changes an approval of `of` is about; one of this record's own has them by its event (`Served.Record.diffs`).
    package let diffs: [ServedDiff]

    package init(_ j: JSON) {
        kind = Kind(rawValue: j["kind"].str) ?? .session
        key = j["key"].str
        code = j["code"].str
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
        of = Asker(j["of"])
        diffs = j["diffs"].array.map(ServedDiff.init)
    }
}

extension Served.Session {
    /// What a composer shows and offers, as the server works it out from its session: the state,
    /// the buttons, the placeholder and whether it takes a message.
    package struct Mode {
        package enum Act: String { case message, interrupt, takeOver, handBack, finish, resumeRun }
        package struct Button { package let act: Act; package let label: String; package let primary: Bool; package let danger: Bool }
        package let state: String
        package let tone: Tone
        package let buttons: [Button]
        package let placeholder: String
        package let enabled: Bool

        init(_ j: JSON) {
            state = j["state"].str
            tone = j.tone()
            buttons = j["buttons"].array.compactMap { b in
                Act(rawValue: b["act"].str).map { Button(act: $0, label: b["label"].str, primary: b["primary"].bool ?? false, danger: b["danger"].bool ?? false) }
            }
            placeholder = j["placeholder"].str
            enabled = j["enabled"].bool ?? false
        }
    }
}

/// Digital employees a chat proposed, as their card in the conversation reads (`Line::Proposal`):
/// who they are (new, or a change to a saved one), and whether the person still has them to save or
/// what became of them.
package struct ProposalLine {
    package enum State: String { case open, created, declined, replaced }
    package struct Employee: Identifiable {
        package let n: String
        package let name: String
        package let duty: String
        package let person: Person
        package let lead: Bool
        /// A change to a saved digital employee, not a new one.
        package let change: Bool
        package var id: String { n }
    }
    /// The `employees.proposed` event: creating or declining names it.
    package let proposal: Int
    package let title: String
    package let employees: [Employee]
    package let state: State
    package let status: String
    /// Those made from it and those changed, `(id, name)`.
    package let created: [(id: String, name: String)]
    package let updated: [(id: String, name: String)]

    init(_ j: JSON) {
        proposal = j["proposal"].int ?? 0
        title = j["title"].str
        employees = j["employees"].array.map {
            Employee(n: $0["n"].str, name: $0["name"].str, duty: $0["duty"].str,
                     person: Person(id: "", name: $0["name"].str, hue: Hue($0["hue"])), lead: $0["lead"].truthy, change: $0["change"].truthy)
        }
        state = State(rawValue: j["state"].str) ?? .replaced
        status = j["status"].str
        created = j["created"].array.map { (id: $0["id"].str, name: $0["name"].str) }
        updated = j["updated"].array.map { (id: $0["id"].str, name: $0["name"].str) }
    }
}

/// A version of a page an agent published, as its card in the conversation reads
/// (`Line::Artifact`): what it is, its files, and the artifact's newest version.
package struct ArtifactLine {
    package let artifact: String
    package let version: Int
    package let title: String
    package let description: String
    package let meta: String
    package let newest: Int
    /// Said once a newer version came; empty while this is the newest.
    package let status: String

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
