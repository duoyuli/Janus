import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Where a conversation is drawn.
package enum SessionPlace {
    /// In the middle of its record's own page: what stopped it and how to go on sit over its composer.
    case page
    /// In the middle of another page (a watch's, a consolidation's), which says those itself.
    case plain
    /// In the panel beside another conversation, narrower and closer set.
    case panel
    /// In the panel too, but the whole of a piece of work handed out: what stopped it is said there as on its own page.
    case work
    /// In the panel, to read only: nothing is said there, and there is no composer.
    case reading

    /// Narrower and closer set.
    var narrow: Bool { self == .panel || self == .work || self == .reading }
    /// Says over its composer what its record's own page would.
    var whole: Bool { self == .page || self == .work }
}

/// One conversation view for every session.
package struct SessionCard: View {
    let run: RecordModel
    let st: Served.Record
    /// Whose conversation it is, for VoiceOver.
    let title: String
    let info: Served.Session
    let target: SessionTarget
    /// In the composer: who a message goes to, or where they work.
    let note: String
    let place: SessionPlace
    /// How much of the agent's work to show (`SessionDensity`). One choice for all conversations,
    /// remembered on this Mac.
    @AppStorage(SessionDensity.key, store: .janus) private var density = SessionDensity.summary
    /// Counts the person's messages: sending one brings the conversation to its newest item.
    @Local private var sent = 0

    package init(run: RecordModel, st: Served.Record, title: String, info: Served.Session, target: SessionTarget, note: String = "", place: SessionPlace = .plain) {
        self.run = run
        self.st = st
        self.title = title
        self.info = info
        self.target = target
        self.note = note
        self.place = place
    }

    package var body: some View {
        let side: CGFloat = place.narrow ? 16 : 24
        VStack(spacing: 0) {
            if !place.narrow, let work = st.page.dispatched { DispatchedBar(run: run, work: work) }
            SessionScroll(run: run, st: st, rows: Self.rows(run: run, st: st, info: info, target: target), target: target, empty: info.evs.isEmpty, working: info.working,
                          last: info.evs.last?.seq ?? 0, sent: sent, density: density, quiet: info.quiet,
                          inset: EdgeInsets(top: place.narrow ? 14 : 22, leading: side, bottom: 14, trailing: side),
                          docked: run.canAct ? info.requests.map(\.key) : [], jump: run.jump.flatMap { $0.target == target ? $0 : nil }) { id, open in
                run.sessionOpen[target, default: [:]][id] = open
            }
                // Each conversation keeps its own place; another subtask's session opens at its newest.
                .id(target)
            // Its own view: what the person types is read there, so a key press redraws the
            // composer and not the conversation above it.
            if place != .reading { ComposerArea(run: run, st: st, info: info, target: target, note: note, place: place) { sent += 1 } }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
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
    package static func rows(run: RecordModel, st: Served.Record, info: Served.Session, target: SessionTarget) -> [Served.Session.Row] {
        Served.Session.rows(info.rows, events: st.event, open: run.sessionOpen[target] ?? [:])
    }
}

/// Under a conversation: what waits on the person, the composer with its suggestions, the
/// session's settings and the buttons the server offers. The only part that reads the draft.
struct ComposerArea: View {
    let run: RecordModel
    let st: Served.Record
    let info: Served.Session
    let target: SessionTarget
    let note: String
    let place: SessionPlace
    /// A message went out.
    let sent: () -> Void
    @Environment(\.sendKey) private var sendKey
    /// The slash commands or files offered above the composer, and the one the keys are on.
    @Local private var picker = SuggestionPicker()
    /// The request shown above the composer, by key, when the person turned to another one than
    /// the oldest; each card keeps its own draft (`RecordModel.picks`, `notes`, `forms`).
    @Local private var turned: String?
    /// How much of the window is above the composer.
    @Local private var over: CGFloat = 0
    /// Whose buttons these are, for a scenario to click.
    @Local private var buttonsId = UUID()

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
    private func dock(_ live: Bool) -> RecordModel.Dock? {
        let list = requests
        guard live, draft.isEmpty, images.isEmpty, !list.isEmpty else { return nil }
        let card = list[shownIndex(list)].card
        guard card.kind == .approval else { return nil }
        return RecordModel.Dock(target: target, key: card.key, primary: card.actions.first { $0.prominent && !$0.disabled },
                             deny: card.actions.first { $0.deny && !$0.disabled }, of: card.of?.ref)
    }

    var body: some View {
        let live = run.canAct
        let m = info.mode
        let placeholder = canTakeBack ? L.text("\(m.placeholder) · Esc 撤回上一条") : m.placeholder
        // The composer is a little wider than the conversation over it: their words line up.
        let inner: CGFloat = place.narrow ? 0 : 16
        VStack(spacing: 8) {
            // What the agent waits on sits right above where the person answers; the conversation
            // keeps one line where it was asked. A long one (an approval with a big diff) scrolls in
            // its place instead of pushing the conversation and the composer out of the window.
            let list = live ? requests : []
            let noted = place.whole && Notices.any(run, st)
            if noted || !list.isEmpty {
                Yielding {
                    VStack(alignment: .leading, spacing: 8) {
                        if noted { Notices(run: run, st: st) }
                        if !list.isEmpty {
                            let i = shownIndex(list)
                            let shown = list[i]
                            if list.count > 1 { pager(i, of: list) }
                            RequestCard(run: run, st: st, card: shown.card, docked: place != .work,
                                        showAsked: shown.row.map { row in { run.showAsked(target, row: row) } })
                                // Its own field: the next request does not take over the keys typed on this one.
                                .id(shown.card.key)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal, inner)
            }
            PlanStrip(steps: info.plan, left: info.planLeft).padding(.horizontal, inner)
            if let b = info.background { BackgroundStrip(run: run, target: target, running: b).padding(.horizontal, inner) }
            PendingTray(pending: info.pending).padding(.horizontal, inner)
            if place.whole, let left = st.page.copy?.left {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Image(systemName: "square.on.square").font(.icon(.small)).accessibilityHidden(true)
                    Text(verbatim: left.text).lineLimit(1).truncationMode(.middle)
                    Button(L.text("看改动")) { run.showChanges() }.buttonStyle(.textLink)
                        .probedButton(L.text("看改动"), id: buttonsId) { run.showChanges() }
                }
                .font(.note).foregroundStyle(Color.dim)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, inner)
            }
            let to = target
            let draft = Binding(get: { run.sessionDrafts[to] ?? "" }, set: { run.sessionDrafts[to] = $0 })
            let caret = Binding(get: { run.sessionCarets[to] }, set: { run.sessionCarets[to] = $0 })
            if m.enabled { Suggestions(offered: run.suggestions[to], draft: draft, caret: caret, picker: picker) }
            if let b = blocked { Text(b).font(.note).foregroundStyle(Color.you).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, inner) }
            // For what opens over the composer, once it is measured: less the popover's inset, its
            // arrow and a gap to the window's top.
            let room = over - 60
            Composer(text: draft, images: Binding(get: { run.sessionImages[to] ?? [] }, set: { run.sessionImages[to] = $0 }), placeholder: placeholder, disabled: !m.enabled,
                     minHeight: place.narrow ? 22 : 40, focus: to == .member("lead") ? run.leadFocus : 0,
                     caret: caret, onNavigate: { picker.handle($0, draft: draft, caret: caret) || ($0 == .dismiss && takeBack()) }, ghost: run.suggestions[to].flatMap { $0.draft == draft.wrappedValue ? $0.ghost : nil },
                     large: !place.narrow, onSubmit: { send(.message) }) { footer(live) }
                .popover(isPresented: Binding(get: { run.janusPanel[to] != nil && room > 0 }, set: { if !$0 { run.janusPanel[to] = nil } }),
                         width: run.janusPanel[to] == .mcp ? Popover.wide : Popover.table, arrowEdge: .top) {
                    SessionResources(run: run, target: to, command: run.janusPanel[to] ?? .skills, room: room)
                }
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { over = $0 }
                .probedComposer(place == .work ? "work" : to.label)
                .onAppear { picker.opened = { run.janusPanel[to] = $0 } }
        }
        .frame(maxWidth: SessionRhythm.reading + 32)
        .padding(.horizontal, place.narrow ? 12 : 8).padding(.top, 6).padding(.bottom, place.narrow ? 12 : 14)
        .frame(maxWidth: .infinity)
        .onChange(of: dock(live), initial: true) { _, now in
            if now != nil || run.dock?.target == target { run.dock = now }
        }
        .onDisappear { if run.dock?.target == target { run.dock = nil } }
    }

    /// Under what is typed: the session's settings and whose it is, then the buttons as the server
    /// works them out. Always one row; narrower than it needs, the context keeps only its ring, then
    /// the settings scroll sideways, so nothing pushes the conversation wider than its place.
    private func footer(_ live: Bool) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 6) { settings(live); words.fixedSize(); Spacer(minLength: 8); buttons }
            HStack(spacing: 6) { settings(live); words; Spacer(minLength: 0); buttons }.frame(minWidth: 380)
            HStack(spacing: 6) { settings(live); Spacer(minLength: 0); buttons.fixedSize() }
            HStack(spacing: 6) { settings(live, narrow: true); Spacer(minLength: 0); buttons.fixedSize() }
            HStack(spacing: 6) {
                ScrollView(.horizontal, showsIndicators: false) { HStack(spacing: 6) { settings(live, narrow: true) } }
                buttons.fixedSize()
            }
        }
        .frame(maxWidth: .infinity)
    }

    /// Who hears what is typed; while the session is in other hands than usual, how it stands.
    @ViewBuilder private var words: some View {
        let m = info.mode
        let words = m.enabled && !m.tone.needsPerson && !note.isEmpty ? note : m.state
        // The field says it already once the session is over.
        let said = words == m.placeholder ? "" : words
        Text(verbatim: said).font(.note).foregroundStyle(m.tone.needsPerson ? Color.you : .faint).lineLimit(1).help(said)
    }

    /// 「‹ 2 / 3 ›」 over the requests waiting above the composer.
    private func pager(_ i: Int, of list: [(card: ServedCard, row: Int?)]) -> some View {
        HStack(spacing: 4) {
            IconButton(symbol: "chevron.left", label: L.text("上一个请求"), size: .small) { turned = list[i - 1].card.key }
                .disabled(i == 0)
            Text(verbatim: L.text("\(i + 1) / \(list.count) 个请求")).font(.note.monospacedDigit()).foregroundStyle(Color.dim)
            IconButton(symbol: "chevron.right", label: L.text("下一个请求"), size: .small) { turned = list[i + 1].card.key }
                .disabled(i == list.count - 1)
        }
    }

    /// The session's own settings, as the server says to show them, and its context.
    @ViewBuilder private func settings(_ live: Bool, narrow: Bool = false) -> some View {
        if info.controlsState != .hidden {
            SessionControls(run: run, target: target, controls: info.controls, ready: live && info.controlsState == .ready)
        }
        if let u = info.usage { ContextMeter(usage: u, ring: narrow).padding(.horizontal, 4) }
    }

    private var buttons: some View {
        HStack(spacing: 6) {
            ForEach(Array(info.mode.buttons.enumerated()), id: \.offset) { _, b in btn(b) }
        }
    }

    @ViewBuilder private func btn(_ b: Served.Session.Mode.Button) -> some View {
        let nothing = draft.isEmpty && images.isEmpty
        if b.primary {
            SendButton(label: b.label, enabled: !nothing && blocked == nil) { send(b.act) }
                .help(blocked ?? (nothing ? L.text("写点什么，或者贴张图") : "\(b.label) \(sendKey.symbol)"))
        } else if b.danger, !place.narrow {
            // ⌘. stops the turn, as it stops a running command elsewhere on the Mac: the one in the
            // middle of the page, not the one beside it.
            Button(b.label) { send(b.act) }.buttonStyle(.option).keyboardShortcut(".", modifiers: .command).help("⌘.")
                .probedButton(b.label, id: buttonsId) { send(b.act) }
        } else {
            Button(b.label) { send(b.act) }.buttonStyle(.option)
                .probedButton(b.label, id: buttonsId) { send(b.act) }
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
                let data = await run.store.picture(run.imageURL(path))
                if let p = Attach.prepare(data, name: (path as NSString).lastPathComponent) { pics.append(p) }
            }
            let typed = run.sessionDrafts[key] ?? ""
            run.sessionDrafts[key] = typed.isEmpty ? r.text : r.text + "\n" + typed
            run.sessionImages[key] = Array((pics + (run.sessionImages[key] ?? [])).prefix(Attach.maxImages))
        }
        return true
    }

    private func send(_ verb: Served.Session.Mode.Act) {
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
    let pending: [Served.Session.Pending]

    var body: some View {
        if !pending.isEmpty {
            Yielding {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(pending, id: \.id) { m in
                        HStack(spacing: 8) {
                            if m.delivery == .pending { ProgressView().controlSize(.mini) }
                            Text(m.label).foregroundStyle(m.tone.needsPerson ? Color.you : .faint)
                            Text(m.text).foregroundStyle(Color.dim).lineLimit(2)
                        }
                        .font(.note)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(L.text("待发送 \(pending.count)"))
        }
    }
}
