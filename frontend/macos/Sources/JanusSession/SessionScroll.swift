import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The conversation itself, newest at the bottom. While the person is at the bottom it follows what
/// arrives; once they scroll up it stays where they are, and a button takes them back to the
/// newest. Only the newest rows are built, and every row built is measured, never estimated
/// (`SessionWindow`): older ones come a batch at a time from a button at the top.
package struct SessionScroll: View {
    let run: RecordModel
    let st: Served.Record
    let rows: [Served.Session.Row]
    let target: SessionTarget
    let empty: Bool
    /// The session's turn runs and the line that the agent is at it shows (`Served.Session.working`).
    let working: Bool
    /// The session's last event: it changes whenever anything arrives.
    let last: Int
    /// Bumped when the person sends a message, which brings them to the newest.
    let sent: Int
    let density: SessionDensity
    /// Since when the running turn has sent nothing.
    let quiet: SessionQuiet?
    /// The space round the conversation.
    let inset: EdgeInsets
    /// The waiting requests answered above the composer, not in the conversation, by key.
    let docked: [String]
    /// A row to bring into view, once per new value.
    var jump: RecordModel.Jump?
    /// The person opened or folded a turn or a group of calls (row id, open).
    let toggle: (Int, Bool) -> Void
    @Local private var follow = SessionFollow()
    @Local private var position = ScrollPosition(edge: .bottom)
    /// Flips with each scroll to the end, so the next one is a new position (`toNewest`).
    @Local private var nudge = false
    /// The content offset that shows the end, from the last measurement.
    @Local private var endOffset: CGFloat = 0
    /// The person is scrolling: dragging, swiping, or the swipe running on.
    @Local private var person = false
    /// How far the opening conversation got in building its newest batch, a step a frame
    /// (`SessionWindow.steps`).
    @Local private var step = 0
    /// The running turn whose own line went out of view at the top, by its row.
    @Local private var passed: Int?

    package var body: some View {
        let all = lines
        let start = SessionWindow.start(all.map(\.id), from: run.sessionFrom[target], step: step)
        // A reader rather than scroll targets for 「@你」: targets would have the position follow
        // the top row on every frame of a scroll, and the whole conversation built again with it.
        ScrollViewReader { proxy in
            ScrollView {
                // Every row here is built and measured: the content's height is what it is, so the
                // scroll bar and the place the person reads at never move by themselves. Rows the
                // lazy list had not built were estimated, far off for rows that run from one line to
                // a long result card, and the estimate changed while an agent wrote: the scroll bar
                // jumped, scrolling up flickered, and the relayout could take the whole main thread.
                VStack(alignment: .leading, spacing: 0) {
                    if empty { Text(L.text("开跑后，对话和工具调用会实时出现在这里")).foregroundStyle(.secondary) }
                    // While it opens, rows above come by themselves; once the person scrolled, or
                    // when the batch is built, they come from the button.
                    if start > 0 && (step >= SessionWindow.steps.count || run.sessionFrom[target] != nil) { earlier(start) }
                    ForEach(all[start...]) { line($0) }
                }
                .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
            // A margin of the scroll view, not padding around the rows, so that scrolling to the newest
            // row leaves the margin below it in view.
            .contentMargins(.all, inset, for: .scrollContent)
            .probedSessionScroll(following: follow.following)
            .scrollPosition($position)
            // Opens at the newest item. While following, content that grows or shrinks keeps the
            // bottom where it is, so a streaming reply needs no scroll of its own; scrolled up, the
            // person's place stays put.
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .defaultScrollAnchor(follow.following ? .bottom : nil, for: .sizeChanges)
            .onScrollPhaseChange { _, phase in
                let now = phase == .tracking || phase == .interacting || phase == .decelerating
                if now != person { person = now }
                if run.scrolling != now { run.scrolling = now }
                // The person takes the view: it stops going to the end by itself until it is sent
                // there (`SessionFollow.held`).
                if now { update { $0.grabbed() } }
            }
            // Gone in the middle of a scroll (another page, another run): updates go on.
            .onDisappear { if person { run.scrolling = false } }
            // Where the end is, as an offset of the content: what the scroll to the end goes to. The
            // largest offset there is, margin included, which is where the bottom edge puts the view
            // too: two ends a few points apart had the view bounce between them as a reply streamed.
            .onScrollGeometryChange(for: CGFloat.self) { g in
                g.contentSize.height + g.contentInsets.bottom - g.containerSize.height
            } action: { _, end in endOffset = end }
            // While it opens: once what is built covers the view twice over, the opening stops
            // there, as when the person scrolls away; older rows come from the button.
            .onScrollGeometryChange(for: Bool.self) { g in
                SessionWindow.fills(content: g.contentSize.height, view: g.containerSize.height)
            } action: { _, now in
                guard now, step < SessionWindow.steps.count, run.sessionFrom[target] == nil else { return }
                let ids = lines.map(\.id)
                run.sessionFrom[target] = ids[SessionWindow.start(ids, from: nil, step: step)]
            }
            // How much content lies below the visible area, reported on every scroll and every change
            // of the content's size; the state changes only when the answer does.
            .onScrollGeometryChange(for: CGFloat.self) { g in
                g.contentSize.height - g.visibleRect.maxY
            } action: { _, below in
                var again = false
                update { again = $0.measured(below: below, last: last, person: person) }
                // To the newest row again, on the next turn of the main loop, unless the person took
                // the view meanwhile.
                if again { DispatchQueue.main.async { if follow.following && !follow.held && !person { toNewest() } } }
            }
            // A new reply while following: go to it at once; the measurements above finish the landing.
            // Keeping up with what arrives is not a way back to the newest batch: the rows built
            // stay (the window frozen while it opened would otherwise grow to the batch at once).
            // After the person scrolled, the view still goes to it; whether it then chases the end
            // is `SessionFollow.arrived`'s: a swipe still being applied is not undone.
            .onChange(of: last) {
                guard follow.following && !person else { return }
                update { $0.arrived() }
                toNewest()
            }
            // Rows the person loaded stay while they read; back at the newest, the window shrinks
            // to the newest batch again once it grew well past it (out of view above the end).
            .onChange(of: rows.count) {
                guard follow.following, !person, let from = run.sessionFrom[target] else { return }
                let ids = lines.map(\.id)
                // Back to the newest batch: the opening is over by then.
                if ids.count - SessionWindow.start(ids, from: from) > 2 * SessionWindow.batch { step = SessionWindow.steps.count; run.sessionFrom[target] = nil }
            }
            // Leaving the end, the window holds still: new rows at the bottom no longer push the
            // oldest ones out at the top, which would move what the person reads.
            // (Also while it opens: the rows built so far stay, and none more are put above what
            // the person reads.)
            .onChange(of: follow.following) { _, now in
                guard !now, run.sessionFrom[target] == nil else { return }
                let ids = lines.map(\.id)
                run.sessionFrom[target] = ids[SessionWindow.start(ids, from: nil, step: step)]
            }
            // Older rows loaded above: the row that was first stays where the person saw it.
            .onChange(of: run.sessionFrom[target]) { old, new in
                let ids = lines.map(\.id)
                let was = SessionWindow.start(ids, from: old)
                guard !follow.following, SessionWindow.start(ids, from: new) < was else { return }
                let keep = ids[was]
                DispatchQueue.main.async { proxy.scrollTo(keep, anchor: .top) }
            }
            // Another session, or this one opened again: it starts from the newest batch, the rows
            // the person sees first, the rest of the batch a step a frame after them.
            .onAppear { run.sessionFrom[target] = nil }
            // Counted from the first rows, not from the view's appearing: the run page appears
            // before its conversation is read.
            .task(id: rows.isEmpty) {
                while !rows.isEmpty, step < SessionWindow.steps.count, run.sessionFrom[target] == nil {
                    try? await Task.sleep(nanoseconds: SessionWindow.settle)
                    if Task.isCancelled { return }
                    step += 1
                }
            }
            .onChange(of: sent) { toEnd() }
            .onChange(of: density) { if follow.following { toEnd() } }
            // A scroll that stopped short of the end moves nothing more, so nothing above asks again:
            // look once more a moment later while following.
            .task(id: follow) {
                guard follow.following, !follow.landed, !person else { return }
                try? await Task.sleep(nanoseconds: 150_000_000)
                guard !Task.isCancelled, !person else { return }
                var again = false
                update { again = $0.retry() }
                if again { toNewest() }
            }
            .overlay(alignment: .bottom) { if !follow.following { back } }
            // Taken to a row further up (「@你」): the person reads there, so the view lets go of the end.
            .onChange(of: jump) { go(to: jump, proxy) }
            // Opened by it (「@你」 from a collaborator's tab): it stops following the end at once, so
            // the landing at the newest row does not take the view back down, and goes there once
            // the rows are laid out, then once more after they were measured.
            .task {
                guard let jump, Date().timeIntervalSince(jump.at) < 1 else { return }
                update { $0.left() }
                for wait: UInt64 in [80_000_000, 200_000_000] {
                    try? await Task.sleep(nanoseconds: wait)
                    guard !Task.isCancelled else { return }
                    reveal(jump.row)
                    proxy.scrollTo(jump.row, anchor: .top)
                }
            }
        }
    }

    /// The live preview's row, always last.
    static let liveId = Int.min / 2

    /// The ids of a conversation's lines (`lines`): its rows, then the live preview.
    package static func ids(_ rows: [Served.Session.Row]) -> [Int] { rows.map(\.id) + [liveId] }

    /// One line of the list: a conversation row at its place, or the live preview after them all.
    struct Line: Identifiable {
        let index: Int
        let row: Served.Session.Row?
        var id: Int { row?.id ?? SessionScroll.liveId }
    }

    private var lines: [Line] { rows.enumerated().map { Line(index: $0.offset, row: $0.element) } + [Line(index: rows.count, row: nil)] }

    /// Above the rows built: the older ones, a batch more at a time.
    private func earlier(_ start: Int) -> some View {
        Button(L.text("显示更早的 \(min(SessionWindow.batch, start)) 条（还有 \(start) 条）")) {
            run.sessionFrom[target] = SessionWindow.earlier(lines.map(\.id), from: run.sessionFrom[target])
        }
        .buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
        .padding(.bottom, SessionRhythm.round)
    }

    /// Loads the rows down from `id` when it is older than the rows built.
    private func reveal(_ id: Int) {
        let ids = lines.map(\.id)
        guard let i = ids.firstIndex(of: id), i < SessionWindow.start(ids, from: run.sessionFrom[target]) else { return }
        run.sessionFrom[target] = id
    }

    @ViewBuilder private func line(_ l: Line) -> some View {
        if let r = l.row {
            let above = l.index == 0 ? nil : rows[l.index - 1]
            let back = Self.returns(r, after: above)
            // One-line updates in a row read as a list.
            let named = Self.named(r, under: above)
            let gap: CGFloat = l.index == 0 ? 0 : named ? SessionRhythm.block : back ? SessionRhythm.round : Self.brief(r) && above.map(Self.brief) == true ? SessionRhythm.block / 2 : Self.points(r.gap)
            VStack(alignment: .leading, spacing: 6) {
                if back { Speaker(who: run.who("lead")) }
                row(r, named: named)
            }
            .padding(.top, gap).probedSessionRow(r.id, order: l.index)
        } else {
            LiveRow(run: run, st: st, target: target, working: working, going: beneath, quiet: quiet)
        }
    }

    /// The running turn when its line, which says what the agent is at, is above what is in view or built.
    private var beneath: Served.Session.Head? {
        guard !working, let at = rows.lastIndex(where: { if case .head(_, let t, _, _) = $0 { t.running } else { false } }), case .head(let id, let turn, _, _) = rows[at] else { return nil }
        let start = SessionWindow.start(SessionScroll.ids(rows), from: run.sessionFrom[target], step: step)
        return passed == id || at < start ? turn : nil
    }

    /// Whether the lead goes on in its turn after someone else's update: its name is said again.
    static func returns(_ r: Served.Session.Row, after above: Served.Session.Row?) -> Bool {
        guard case .post(_, let p, _, _) = above, p.by != "lead" else { return false }
        switch r {
        case .text, .activity: return true
        default: return false
        }
    }

    /// Whether what the lead handed out comes right under its own turn's line, which names it.
    static func named(_ r: Served.Session.Row, under above: Served.Session.Row?) -> Bool {
        guard case .post(_, let p, _, _) = r, p.kind == .dispatch, case .head(_, let turn, _, _) = above else { return false }
        return turn.member == p.by
    }

    /// An update that shows as one line: someone started, a line of its own, or a result not opened.
    static func brief(_ r: Served.Session.Row) -> Bool {
        guard case .post(_, let p, let folded, _) = r else { return false }
        if case .act = p.drawn { return true }
        return p.kind == .start || folded?.open == false
    }

    /// The space the server puts above a row (turns and sections stand apart, the blocks of one
    /// turn sit close), in points.
    static func points(_ gap: Served.Session.Gap) -> CGFloat {
        switch gap {
        case .none: return 0
        case .round: return SessionRhythm.round
        case .block: return SessionRhythm.block
        case .half: return SessionRhythm.block / 2
        case .line: return SessionRhythm.line
        case .loose: return SessionRhythm.line + 4
        }
    }

    @ViewBuilder private func row(_ r: Served.Session.Row, named: Bool) -> some View {
        let workdir = st.run.workdir
        switch r {
        case .section(let e, let injected, _):
            VStack(alignment: .leading, spacing: 6) {
                SessionItem(run: run, st: st, e: e, docked: docked)
                ForEach(injected) { SessionItem(run: run, st: st, e: $0, docked: docked) }
            }
        case .item(let e, _): SessionItem(run: run, st: st, e: e, docked: docked)
        case .head(let id, let t, let open, _):
            TurnHead(run: run, st: st, turn: t, quiet: t.running ? quiet : nil, open: open) { toggle(r.id, !(open ?? false)) }
                // The line at the end makes the page taller, which moves this one further out of view while the
                // end is followed, and back into it when the line goes: neither undoes the other.
                .onGeometryChange(for: Bool.self) { t.running && $0.frame(in: .scrollView).maxY < SessionRhythm.block } action: { out in
                    if out { passed = id } else if passed == id { passed = nil }
                }
        case .activity(_, let es, let open, let summary, _): ActivityRow(run: run, events: es, open: open, summary: summary, st: st) { toggle(r.id, !(open ?? true)) }
        case .text(_, let es, let reply, let folded, _):
            TextRow(events: es, reply: reply, folded: folded) { toggle(r.id, !(folded?.open ?? true)) }
        case .edits(_, let files, _): EditsCard(run: run, files: files, diffs: st.diffs, workdir: workdir)
        case .post(_, let p, let folded, _):
            PostRow(run: run, st: st, post: p, named: named, docked: docked, folded: folded) { toggle(r.id, !(folded?.open ?? true)) }
        }
    }

    /// Back to the newest item, following again.
    private var back: some View {
        Button { toEnd() } label: {
            Label(follow.unseen ? L.text("有新消息") : L.text("回到最新"), systemImage: "arrow.down")
                .font(.note)
                .foregroundStyle(follow.unseen ? Color.ink : Color.dim)
                .padding(.horizontal, 12).padding(.vertical, 6)
                .background(Color.up2, in: Capsule())
                .overlay(Capsule().strokeBorder(Color.line2))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .padding(.bottom, 10)
        .help(L.text("回到最新的消息，之后的新消息会继续显示在底部"))
        .accessibilityLabel(follow.unseen ? L.text("有新消息，回到最新") : L.text("回到最新"))
    }

    private func go(to jump: RecordModel.Jump?, _ proxy: ScrollViewProxy) {
        guard let jump else { return }
        update { $0.left() }
        reveal(jump.row)
        // Once a row just loaded for it is laid out.
        DispatchQueue.main.async { proxy.scrollTo(jump.row, anchor: .top) }
    }

    private func toEnd() {
        update { $0.jumped() }
        // Back to the newest batch: what is dropped above is out of view on the way to the end.
        if run.sessionFrom[target] != nil { step = SessionWindow.steps.count; run.sessionFrom[target] = nil }
        toNewest()
    }

    /// To the end: the bottom edge. Every row shown is built, so the edge is measured, not
    /// estimated; scrolling to a row of a lazy list by its id landed where its estimate put it,
    /// short of the end, and the same position again did nothing.
    private func toNewest() {
        // The same position again does nothing: alternate two ways of saying the end, so a try
        // after rows above were measured (which moves the end) is a scroll too. The offset is the
        // measured end, never an out-of-range number: macOS 15 does not clamp one to the end.
        nudge.toggle()
        if nudge { position.scrollTo(edge: .bottom) } else { position.scrollTo(y: max(0, endOffset)) }
    }

    private func update(_ change: (inout SessionFollow) -> Void) {
        var f = follow
        change(&f)
        if f != follow { follow = f }
    }
}

/// Which rows of a conversation are built: the newest batch, or from an earlier row on once the
/// person loaded older ones or scrolled up (`RecordModel.sessionFrom`, that row's id). A whole session
/// built cost too much: a lead's session of 452 rows (193 groups of tool calls) took a second to
/// open and over 100 ms each update with 400 rows built; with 60, 0.26 s and about 20 ms.
/// A conversation that opens builds only its newest few rows, what the view shows at its bottom,
/// and the rest of the batch in steps once they are drawn (`steps`): long replies and result cards
/// out of view held the first frame of a finished run for half a second. The person scrolling up
/// stops the steps where they are: rows put above what they read moved it, and while the view
/// still followed the end it was taken back down, so a run seemed stuck for a second or two.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#session_window
package enum SessionWindow {
    static let batch = 60
    /// How many of the newest rows an opening conversation builds at each step before `batch`.
    static let steps = [4, 8, 16, 32]
    /// How long the rows of a step have to be drawn before the next step is built (nanoseconds).
    static let settle: UInt64 = 30_000_000

    /// Rows `content` points tall fill a view `view` points tall twice over: the opening steps stop,
    /// as what is built covers the view and a scroll's worth above it. A run's newest few rows
    /// are often a long report and its delivery, and building the batch of 60 under them only
    /// held the page (a session switch settled in half the time without it).
    static func fills(content: CGFloat, view: CGFloat) -> Bool { view > 0 && content >= 2 * view }

    /// Where the rows built start among lines `ids`: from row `from` when there is one (the person
    /// loaded older rows or scrolled away from the end), else the newest `batch` (the newest of
    /// `steps` at `step` while the conversation opens).
    static func start(_ ids: [Int], from: Int?, step: Int = steps.count) -> Int {
        if let from, let i = ids.firstIndex(of: from) { return i }
        return max(0, ids.count - (step < steps.count ? steps[step] : batch))
    }

    /// The first row once a batch more is loaded above the rows built.
    package static func earlier(_ ids: [Int], from: Int?) -> Int? {
        let s = start(ids, from: from)
        return s > 0 ? ids[max(0, s - batch)] : from
    }
}

/// The newest row of a conversation: the reply its session is writing right now, and while its
/// turn runs, a line that it is at work: at the detail level always (`WorkingLine`), else once the turn's
/// own line is out of view (`RunningLine`). Reads the run's live
/// previews itself, so a frame redraws this row and nothing else.
struct LiveRow: View {
    let run: RecordModel
    let st: Served.Record
    let target: SessionTarget
    /// The session's turn runs and the line that it is at work shows (`Served.Session.working`).
    let working: Bool
    /// The running turn whose own line is out of view.
    let going: Served.Session.Head?
    let quiet: SessionQuiet?

    var body: some View {
        let live = !run.isReplaying
        let s = live ? run.preview[target.label] : nil
        let text = s?.text ?? ""
        let atWork = live && working, going = live ? going : nil
        VStack(alignment: .leading, spacing: 0) {
            if !text.isEmpty {
                // The space the server puts above text written while a turn runs, so the record
                // that takes its place sits exactly where it was.
                StreamingMarkdown(text: text)
                    .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
                    .padding(.top, SessionScroll.points(.loose))
            }
            if atWork {
                WorkingLine(thought: text.isEmpty ? s?.thought ?? "" : "").padding(.top, SessionRhythm.block)
            }
            if let going {
                RunningLine(run: run, st: st, turn: going, quiet: quiet, counts: false).padding(.top, SessionRhythm.block)
                    .probedSessionGoing(RunningLine.words(run, st, going, counts: false, now: going.start))
            }
            if text.isEmpty && !atWork && going == nil { Color.clear.frame(height: 1) }
        }
    }
}

/// Whether a conversation follows what arrives: only while its end is in view. The person's own
/// scrolling lets go of the end or takes it up again, and so does a way to the end that never
/// lands (`landingTries`, `landingTime`); scrolled up, the person keeps their place, and what
/// arrived meanwhile is noted for the way back.
struct SessionFollow: Equatable {
    /// The newest item is in view, so what moves the end is followed.
    var following = true
    /// The person took the view, and nothing has sent it to the end since: the view does not go
    /// to the end by itself, and where it is measured decides whether it follows. The scroll view
    /// applies a swipe on the display's frames, so on a busy main thread (a conversation still
    /// opening, a loaded Mac) the move is measured only after the scroll phase said the gesture
    /// was over; taken for the end moving by itself, it had the view go back to the end.
    private(set) var held = false
    /// Something arrived while the person was reading further up.
    var unseen = false
    /// Scrolls to the end made since the view set out for it. Rows are measured over a few passes
    /// (more on a busy Mac), and on macOS 15 SwiftUI moves the offset while it measures them, so the
    /// end moves while the view goes there.
    var landing = 0
    /// When the view set out for the end (seconds), while it has not got there.
    var landingSince: Double?
    /// The session's newest event at the last measurement.
    var seen = 0
    /// The last measurement found the end in view.
    var atEnd = true
    /// The last measurement found the very end in view, not only within the slack. Kept as a
    /// yes or no, not as the distance: the view's state changes only when this does, and the
    /// distance changes on every frame of a scroll, which had the whole conversation built again
    /// on each one.
    private(set) var landed = true
    /// How close to the bottom still counts as being there.
    static let slack: CGFloat = 32
    /// Giving up takes both this many scrolls and `landingTime`: a busy Mac measures a tall row
    /// (a long reply with a table) over many more passes than an idle one, and a count alone ran out
    /// before the row had its height, leaving the view short of the end.
    static let landingTries = 8
    static let landingTime: Double = 3

    /// `below` points of content lie under the visible area, the session's newest event is
    /// `last`, and `person` says whether the person is scrolling. True when the view should
    /// scroll to the end.
    mutating func measured(below: CGFloat, last: Int, person: Bool, now: Double = Date.timeIntervalSinceReferenceDate) -> Bool {
        let atEnd = below <= Self.slack
        let new = last != seen
        // Held at the very end and not scrolling, the view measured below it because something new
        // arrived: content grew under the end, the person did not leave it. SwiftUI reports this
        // before the new event reaches `arrived`, and on macOS 15 it moves the offset while it
        // measures the new rows, so the end is chased again. A swipe measured late brings nothing new.
        if held && !person && new && landed { jumped() }
        self.atEnd = atEnd
        self.landed = below <= 1
        seen = last
        if person || held {
            following = atEnd
            if atEnd { unseen = false } else if new { unseen = true }
            landing = 0
            landingSince = nil
            return false
        }
        if !following {
            if new { unseen = true }
            return false
        }
        // Following, and not the person: new content, rows measured or the offset adjusted moved
        // the end. Go after it until it is reached, or for a few scrolls and seconds at most. The
        // slack says whether the person is at the end; going there, the view goes all the way.
        if landed { landing = 0; landingSince = nil; return false }
        return land(now: now)
    }

    /// Still short of the end a moment after the last scroll, with nothing moved since (a scroll
    /// that stopped short reports no further change): true to scroll again.
    mutating func retry(now: Double = Date.timeIntervalSinceReferenceDate) -> Bool {
        guard following, !held, !landed else { return false }
        return land(now: now)
    }

    private mutating func land(now: Double) -> Bool {
        let since = landingSince ?? now
        landingSince = since
        landing += 1
        // Never got there: let go, and the button takes the person back.
        if landing > Self.landingTries && now - since > Self.landingTime {
            following = false
            landing = 0
            landingSince = nil
            return false
        }
        return true
    }

    /// Something new arrived while following, the person not scrolling. Left by the person at the
    /// very end, the view follows again as when sent there: on macOS 15 SwiftUI moves the offset
    /// while it measures the new rows, and a single scroll to them stopped short, the view then
    /// letting go of the end. Held anywhere else (a swipe measured late took it up), it stays held.
    mutating func arrived() {
        if !held || landed { jumped() }
    }

    /// The person began to scroll.
    mutating func grabbed() {
        held = true
        landing = 0
        landingSince = nil
    }

    /// The view is taken to a row further up: it no longer follows the end.
    mutating func left() {
        following = false
        landing = 0
        landingSince = nil
    }

    /// The view is sent to the newest item: sending a message, the button, a new display level.
    mutating func jumped() {
        following = true
        held = false
        unseen = false
        landing = 0
        landingSince = nil
    }
}
