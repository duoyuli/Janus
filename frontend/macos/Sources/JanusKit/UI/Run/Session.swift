import SwiftUI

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

/// One conversation as the server works it out (`backend/crates/janus-view/src/sessions.rs`): the events it
/// shows, whether its session is open, whose turn it is, what its composer offers, its rows in
/// turns and what sits beside it (`Conversation`).
// @project-doc docs/architecture/20261213-macos_session_card.md#session_view
/// Whether a session's controls show under its composer and can be switched now
/// (`backend/crates/janus-view/src/sessions.rs`, `ControlsState`).
enum ControlsState: String {
    case hidden, ready
    /// A chat's session that is not open yet: shown greyed with their last values.
    case opening
}

struct SessionInfo {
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
    /// The rows as served (`Conversation.rows` applies the person's clicks).
    var rows: JSON
    var plan: [Conversation.Step]
    var controls: [Conversation.Control]
    /// Whether the controls show and can be switched now, as the server says (`ControlsState`).
    var controlsState: ControlsState
    var usage: Conversation.Usage?
    /// A subtask's latest attempt's Git facts in one line.
    var git: String?
    /// What each section's opening event says about its session, by seq.
    var notes: [Int: Conversation.Note]
    /// What its composer shows and offers.
    var mode: Conversation.Mode
    var pending: [Conversation.Pending]
    /// Its approvals and forms waiting on the person, oldest first: each one's key, and the row of
    /// the conversation it is about (the call an approval asks about), when there is one.
    var requests: [(key: String, row: Int?)]
    /// The person's newest message here that Esc in an empty composer takes back.
    var retract: Conversation.Retract?

    /// `evs`: the session's own events, picked out once for all sessions (`RunState.infos`).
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
        plan = j["plan"].array.map { Conversation.Step(content: $0["content"].str, status: PlanStepStatus(rawValue: $0["status"].str)) }
        controls = j["controls"].array.map(Conversation.Control.init)
        controlsState = ControlsState(rawValue: j["controlsState"].str) ?? .hidden
        usage = j["usage"].isNull ? nil : Conversation.Usage(j["usage"])
        git = j["git"].string
        notes = Dictionary(j["notes"].object.compactMap { k, v in Int(k).map { ($0, Conversation.Note(note: v["note"].str, git: v["git"].string)) } }, uniquingKeysWith: { a, _ in a })
        pending = j["pending"].array.map { Conversation.Pending(id: $0["id"].str, text: $0["text"].str, delivery: MessageDelivery($0["delivery"].str) ?? .pending, label: $0["label"].str,
                                                       tone: $0.tone()) }
        requests = j["requests"].array.map { (key: $0["key"].str, row: $0["row"].int) }
        retract = Conversation.Retract(j["retract"])
        mode = Conversation.Mode(j["mode"])
    }
}

extension RunState {
    /// The conversation of `target`: a subtask's attempts, or everything an agent did in the run (the
    /// lead's is a chat's or a Loop's one session).
    func session(_ target: SessionTarget) -> SessionInfo {
        infos[target.label] ?? SessionInfo(.null, evs: [])
    }

    /// Every session as the server served it, with its events picked out in one pass over the run:
    /// read on every redraw, so worked out once per update instead of a pass per read.
    static func infos(_ sessions: [String: JSON], events: [Event]) -> [String: SessionInfo] {
        var of: [Int: [String]] = [:]
        for (key, j) in sessions {
            for seq in j["events"].array.compactMap(\.int) { of[seq, default: []].append(key) }
        }
        var evs: [String: [Event]] = [:]
        for e in events {
            for key in of[e.seq] ?? [] { evs[key, default: []].append(e) }
        }
        return sessions.reduce(into: [:]) { out, s in out[s.key] = SessionInfo(s.value, evs: evs[s.key] ?? []) }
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

/// One conversation view for every session.
// @project-doc docs/architecture/20261213-macos_session_card.md#session_messages
struct SessionCard: View {
    let run: RunModel
    let st: RunState
    let title: String
    let info: SessionInfo
    let target: SessionTarget
    /// Drawn as a card with its own header; the run page draws it bare, under its own header.
    var chrome = true
    /// How much of the agent's work to show (`SessionDensity`). One choice for all conversations,
    /// remembered on this Mac.
    @AppStorage("janus.sessionDensity", store: .janus) private var density = SessionDensity.summary
    /// Counts the person's messages: sending one brings the conversation to its newest item.
    @Local private var sent = 0

    var body: some View {
        let card = VStack(alignment: .leading, spacing: 0) {
            if chrome {
                HStack {
                    Text(title).font(.headline)
                    Spacer()
                    if let quiet = info.quiet { QuietNote(quiet: quiet) }
                    DensityPicker(density: $density)
                    Pill(info.mode.state, info.mode.tone)
                }
                .padding(12)
                Divider()
            }
            PlanStrip(steps: info.plan)
            SessionScroll(run: run, st: st, rows: Self.rows(run: run, st: st, info: info, target: target), target: target, empty: info.evs.isEmpty, working: info.working, last: info.evs.last?.seq ?? 0, sent: sent, density: density, docked: run.canAct, jump: run.jump.flatMap { $0.target == target ? $0 : nil }) { id, open in
                run.sessionOpen[target, default: [:]][id] = open
            }
                // Each conversation keeps its own place; another subtask's session opens at its newest.
                .id(target)
            PendingTray(pending: info.pending)
            Divider()
            // Its own view: what the person types is read there, so a key press redraws the
            // composer and not the conversation above it.
            ComposerArea(run: run, st: st, info: info, target: target, chrome: chrome) { sent += 1 }
        }
        Group {
            if chrome {
                Card(padding: 0, spacing: 0) { card }
            } else {
                card
            }
        }
        // A new level applies to every turn: what the person opened or folded by hand gives way to
        // it, and the server lays the conversations out again at that level.
        .onChange(of: density) {
            run.sessionOpen = [:]
            run.sessionFrom = [:]
            run.loadServed()
        }
    }

    /// The conversation in turns as the server laid it out at the display level, with what the
    /// person opened or folded by hand.
    static func rows(run: RunModel, st: RunState, info: SessionInfo, target: SessionTarget) -> [Conversation.Row] {
        Conversation.rows(info.rows, events: st.event, open: run.sessionOpen[target] ?? [:])
    }
}

/// Under a conversation: what waits on the person, the composer with its suggestions, the
/// session's settings and the buttons the server offers. The only part that reads the draft.
struct ComposerArea: View {
    let run: RunModel
    let st: RunState
    let info: SessionInfo
    let target: SessionTarget
    let chrome: Bool
    /// A message went out.
    let sent: () -> Void
    private var sendKey: SendKey { SendKeySetting.shared.value }
    /// The slash commands or files offered above the composer, and the one the keys are on.
    @Local private var picker = SuggestionPicker()
    /// The request shown above the composer, by key, when the person turned to another one than
    /// the oldest; each card keeps its own draft (`RunModel.picks`, `notes`, `forms`).
    @Local private var turned: String?

    /// Requests of the session still waiting for the person, oldest first, each with the row of
    /// the conversation it is about.
    private var requests: [(card: ServedCard, row: Int?)] {
        info.requests.compactMap { r in st.cards.first { $0.key == r.key }.map { (card: $0, row: r.row) } }
    }

    /// Where the request shown is among them: the one turned to while it waits, else the oldest.
    private func shownIndex(_ list: [(card: ServedCard, row: Int?)]) -> Int {
        list.firstIndex { $0.card.key == turned } ?? 0
    }

    /// What ⌘↩ and ⌘⌫ answer now (the 「任务」 menu's items): the approval shown above the
    /// composer, while the composer is empty, so a key pressed while typing never answers it.
    private func dock(_ live: Bool) -> RunModel.Dock? {
        let list = requests
        guard live, draft.isEmpty, images.isEmpty, !list.isEmpty else { return nil }
        let card = list[shownIndex(list)].card
        guard card.kind == .approval else { return nil }
        return RunModel.Dock(target: target, key: card.key, primary: card.actions.first { $0.prominent && !$0.disabled },
                             deny: card.actions.first { $0.deny && !$0.disabled })
    }

    var body: some View {
        let live = run.canAct
        let m = info.mode
        let typed = m.keys ? L.text("\(m.placeholder) · ⌘V 贴截图 · \(sendKey.symbol) 发送") : m.placeholder
        let placeholder = canTakeBack ? L.text("\(typed) · Esc 撤回上一条") : typed
        VStack(alignment: .trailing, spacing: 8) {
            // What the agent waits on sits right above where the person answers, as in Lody;
            // the conversation keeps one line where it was asked.
            // A long one (an approval with a big diff) scrolls in its place instead of pushing the
            // conversation and the composer out of the window.
            let list = requests
            if live, !list.isEmpty {
                let i = shownIndex(list)
                let shown = list[i]
                Yielding {
                    VStack(alignment: .leading, spacing: 4) {
                        if list.count > 1 { pager(i, of: list) }
                        RequestCard(run: run, st: st, card: shown.card, docked: true,
                                    showAsked: shown.row.map { row in { run.showAsked(target, row: row) } })
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            let to = target
            let draft = Binding(get: { run.sessionDrafts[to] ?? "" }, set: { run.sessionDrafts[to] = $0 })
            if m.enabled { Suggestions(run: run, target: to, draft: draft, picker: picker) }
            Composer(text: draft, images: Binding(get: { run.sessionImages[to] ?? [] }, set: { run.sessionImages[to] = $0 }), placeholder: placeholder, disabled: !m.enabled, minHeight: 44, focus: to == .member("lead") ? run.leadFocus : 0,
                     onNavigate: { picker.handle($0, draft: draft) || ($0 == .dismiss && takeBack()) }, ghost: run.suggestions[to].flatMap { $0.draft == draft.wrappedValue ? $0.ghost : nil }) { send(.message) }
                .popover(isPresented: Binding(get: { run.janusPanel[to] != nil }, set: { if !$0 { run.janusPanel[to] = nil } }),
                         width: run.janusPanel[to] == .mcp ? Popover.wide : Popover.table, arrowEdge: .top) {
                    SessionResources(run: run, target: to, command: run.janusPanel[to] ?? .skills)
                }
                .onAppear { picker.opened = { run.janusPanel[to] = $0 } }
            if let b = blocked { Text(b).font(.caption).foregroundStyle(.orange).frame(maxWidth: .infinity, alignment: .leading) }
            // Always one row; narrower than it needs, the session's settings scroll sideways
            // under the composer, as on the new-chat page, so nothing pushes the conversation
            // wider than its place.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) {
                    settings(live)
                    Spacer()
                    if !chrome { Pill(m.state, m.tone) }
                    buttons(m)
                }
                HStack(spacing: 10) {
                    ScrollView(.horizontal, showsIndicators: false) { HStack(spacing: 10) { settings(live) } }
                    if !chrome { Pill(m.state, m.tone).fixedSize() }
                    buttons(m).fixedSize()
                }
            }
        }
        .padding(12)
        .onChange(of: dock(live), initial: true) { _, now in
            if now != nil || run.dock?.target == target { run.dock = now }
        }
        .onDisappear { if run.dock?.target == target { run.dock = nil } }
    }

    /// 「‹ 2 / 3 ›」 over the requests waiting above the composer.
    private func pager(_ i: Int, of list: [(card: ServedCard, row: Int?)]) -> some View {
        HStack(spacing: 4) {
            IconButton(symbol: "chevron.left", label: L.text("上一个请求"), size: 11) { turned = list[i - 1].card.key }
                .disabled(i == 0)
            Text(verbatim: L.text("\(i + 1) / \(list.count) 个请求")).font(.caption).foregroundStyle(.secondary).monospacedDigit()
            IconButton(symbol: "chevron.right", label: L.text("下一个请求"), size: 11) { turned = list[i + 1].card.key }
                .disabled(i == list.count - 1)
        }
    }

    /// The session's own settings, as the server says to show them, and its context.
    @ViewBuilder private func settings(_ live: Bool) -> some View {
        if info.controlsState != .hidden {
            SessionControls(run: run, target: target, controls: info.controls, ready: live && info.controlsState == .ready)
        }
        if let u = info.usage { ContextMeter(usage: u) }
    }

    /// The buttons as the server works them out.
    private func buttons(_ m: Conversation.Mode) -> some View {
        HStack {
            ForEach(Array(m.buttons.enumerated()), id: \.offset) { _, b in btn(b) }
        }
    }

    private func btn(_ b: Conversation.Mode.Button) -> some View {
        let (act, label, primary, danger) = (b.act, b.label, b.primary, b.danger)
        return Group {
            if primary {
                SendButton(label: label, enabled: !(draft.isEmpty && images.isEmpty) && blocked == nil) { send(act) }
                    .help(blocked ?? (draft.isEmpty && images.isEmpty ? L.text("写点什么，或者贴张图") : "\(label) \(sendKey.symbol)"))
            }
            // ⌘. stops the turn, as it stops a running command elsewhere on the Mac.
            else if danger { Button(label, role: .destructive) { send(act) }.keyboardShortcut(".", modifiers: .command).help("⌘.") }
            else { Button(label) { send(act) } }
        }
    }

    /// The draft as typed; the service trims it, keeping a space that makes a leading `/` words.
    private var typed: String { run.sessionDrafts[target] ?? "" }
    private var draft: String { typed.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// Why the draft cannot go, as the service said for this very draft.
    private var blocked: String? { run.suggestions[target].flatMap { $0.draft == typed ? $0.blocked : nil } }
    private var images: [PastedImage] { run.sessionImages[target] ?? [] }

    /// Esc in the empty composer takes back the newest message the server offers.
    private var canTakeBack: Bool { info.retract != nil && info.mode.enabled && draft.isEmpty && images.isEmpty }

    /// Take back the newest message: once the server has it, its words and images come back into
    /// the composer to edit; anything typed meanwhile stays after them. False when there is
    /// nothing to take back, so Esc does what it did.
    private func takeBack() -> Bool {
        guard canTakeBack, let r = info.retract else { return false }
        let key = target
        Task {
            guard await run.act(.retract(key, id: r.id)) else { return }
            var pics: [PastedImage] = []
            for path in r.images {
                let data = try? await run.api.data("\(run.base)/image?path=\(API.q(path))")
                if let p = Attach.prepare(data, name: (path as NSString).lastPathComponent) { pics.append(p) }
            }
            let typed = run.sessionDrafts[key] ?? ""
            run.sessionDrafts[key] = typed.isEmpty ? r.text : r.text + "\n" + typed
            run.sessionImages[key] = Array((pics + (run.sessionImages[key] ?? [])).prefix(Attach.maxImages))
        }
        return true
    }

    private func send(_ verb: Conversation.Mode.Act) {
        switch verb {
        case .resumeRun: Task { await run.act(.resumeRun) }
        case .interrupt: Task { await run.act(.interrupt(target)) }
        case .takeOver: Task { await run.act(.takeOver(target)) }
        case .handBack: Task { await run.act(.handBack(target)) }
        case .finish:
            guard confirm(L.text("用当前产出完成这个子任务？"), L.text("子任务里已有的改动会照常记录成 diff。"), ok: L.text("完成"), destructive: false) else { return }
            Task { await run.act(.finish(target)) }
        case .message:
            let text = typed
            let images = images
            guard !draft.isEmpty || !images.isEmpty, blocked == nil else { return }
            let key = target
            guard text.hasPrefix("/") else { deliver(text, images: images); return }
            // A slash command goes once the service has checked it, also when it was typed faster
            // than the list followed; Janus's own opens its panel and sends nothing.
            Task {
                let s = await run.offered(key, draft: text)
                guard run.sessionDrafts[key] == text else { return }
                if let j = s?.janus {
                    run.sessionDrafts[key] = ""
                    run.janusPanel[key] = j
                } else if s?.blocked == nil {
                    deliver(text, images: images)
                }
            }
        }
    }

    /// Send the message and clear the composer; one that did not go out comes back into it,
    /// unless the person has started another one meanwhile.
    private func deliver(_ text: String, images: [PastedImage]) {
        let key = target
        let message = RunAction.message(key, text: text, images: images.map(\.json))
        run.sessionDrafts[key] = ""
        run.sessionImages[key] = []
        sent()
        Task {
            if await run.act(message) { return }
            if (run.sessionDrafts[key] ?? "").isEmpty && (run.sessionImages[key] ?? []).isEmpty {
                run.sessionDrafts[key] = text
                run.sessionImages[key] = images
            }
        }
    }
}

/// Messages sent to this session that have not reached the agent yet, newest last.
struct PendingTray: View {
    let pending: [Conversation.Pending]

    var body: some View {
        let list = pending
        if !list.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: L.text("待发送 \(list.count)")).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                Yielding {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(list, id: \.id) { m in
                            HStack(spacing: 8) {
                                if m.delivery == .pending { ProgressView().controlSize(.mini) }
                                Pill(m.label, m.tone)
                                Text(m.text).font(.callout).lineLimit(2)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.secondary.opacity(0.05))
        }
    }
}

// MARK: - Agent page
