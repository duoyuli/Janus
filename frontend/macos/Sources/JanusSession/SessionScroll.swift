import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The conversation itself, newest at the bottom. While the person is at the bottom it follows what
/// arrives; once they scroll up it stays where they are, and a button takes them back to the
/// newest (`ThreadScroll`). Only the newest rows are built, and every row built is measured, never estimated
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
    @Local private var thread = ThreadScroll()
    /// The newest event while the end was in view: a later one is news to a person reading further up.
    @Local private var seen: Int?
    /// The person is scrolling: dragging, swiping, or the swipe running on.
    @Local private var person = false
    /// How far the opening conversation got in building its newest batch, a step a frame
    /// (`SessionWindow.steps`).
    @Local private var step = 0
    /// The running turn whose own line went out of view at the top, by its row.
    @Local private var passed: Int?
    /// How many of the newest rows cover the view twice over, as tall as those built are (`SessionWindow.fit`).
    @Local private var fit = SessionWindow.batch
    /// The view is taken to a row further up, which is built for it also where rows rush by.
    @Local private var sought = false

    package var body: some View {
        let all = lines
        let start = first(all)
        let built = all.count - start
        return ScrollView {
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
                ForEach(all[start...]) { l in
                    line(l).marked(String(l.id), in: thread, Self.space, on: l.id == jump?.row)
                }
            }
            .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
            .frame(maxWidth: .infinity)
            .coordinateSpace(.named(Self.space))
            .background(ThreadScrollFinder(thread: thread, first: [all[start].id] + all[start...].compactMap(\.from)))
        }
        // A margin of the scroll view, not padding around the rows, so that the end has the margin
        // below it in view.
        .contentMargins(.all, inset, for: .scrollContent)
        .environment(\.threadScroll, thread)
        .probedSessionScroll(following: thread.near)
        .onScrollPhaseChange { _, phase in
            let now = phase == .tracking || phase == .interacting || phase == .decelerating
            if now != person { person = now }
            if run.scrolling != now { run.scrolling = now }
        }
        // Gone in the middle of a scroll (another page, another run): updates go on.
        .onDisappear { if person { run.scrolling = false } }
        // While it opens: once what is built covers the view twice over, the opening stops
        // there, as when the person scrolls away; older rows come from the button.
        .onScrollGeometryChange(for: Bool.self) { g in
            SessionWindow.fills(content: g.contentSize.height, view: g.containerSize.height)
        } action: { _, now in if now, step < SessionWindow.steps.count { hold() } }
        .onScrollGeometryChange(for: Int.self) { g in
            SessionWindow.fit(built, content: g.contentSize.height, view: g.containerSize.height)
        } action: { _, now in fit = now }
        .onChange(of: last, initial: true) { if thread.atEnd { seen = last } }
        // Rows the person loaded stay while they read; back at the newest, the window shrinks
        // to the newest batch again once it grew well past it (out of view above the end).
        .onChange(of: rows.count) {
            guard thread.atEnd, !person, let from = run.sessionFrom[target] else { return }
            let ids = lines.map(\.id)
            // Back to the newest batch: the opening is over by then.
            if ids.count - SessionWindow.start(ids, from: from) > 2 * SessionWindow.batch { step = SessionWindow.steps.count; run.sessionFrom[target] = nil }
        }
        // Leaving the end, the window holds still: new rows at the bottom no longer push the
        // oldest ones out at the top. (Also while it opens: the rows built so far stay, and none
        // more are put above what the person reads.)
        // Back at the newest, a turn that was over meanwhile folds.
        .onChange(of: thread.near) { _, near in
            sought = false
            guard near else { run.away(target); return hold() }
            seen = last
            run.release(target)
        }
        // Neither the turn that runs in view nor the reply folds over what the person reads further up.
        .onChange(of: held) { _, ids in for id in ids { run.hold(id, in: target) } }
        // Another session, or this one opened again: it starts from the newest batch, the rows
        // the person sees first, the rest of the batch a step a frame after them. Opened by 「@你」, at that row.
        .onAppear {
            run.sessionFrom[target] = nil
            run.release(target)
            if let jump, Date().timeIntervalSince(jump.at) < 1 { go(to: jump) }
        }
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
        .onChange(of: density) { if thread.near { toEnd() } }
        .overlay(alignment: .bottom) { if !thread.near { back } }
        // Taken to a row further up (「@你」): the person reads there.
        .onChange(of: jump) { go(to: jump) }
    }

    private static let space = "session"

    /// The first of `all` that is built. Where rows rush by at the end, only as many as are seen: the others would be
    /// out of view again, or gone, before anyone got to them.
    private func first(_ all: [Line]) -> Int {
        let start = SessionWindow.start(all.map(\.id), from: run.sessionFrom[target], step: step)
        return thread.near && !sought && SessionWindow.rushes(rows) ? max(start, all.count - fit) : start
    }

    /// What would fold as the conversation goes on, by its row, while the person reads further up: the running turn once it
    /// is over (its line goes where there is no work under it), and the newest reply, shown whole, once there is a newer one.
    private var held: [Int] {
        guard !thread.near else { return [] }
        let turn = rows.last { if case .head(_, let t, _, _) = $0 { t.running } else { false } }
        let reply = rows.last { if case .text(_, _, true, nil, _) = $0 { true } else { false } }
        return [turn.flatMap { if case .head(let id, _, let open, _) = $0, open != false { id } else { nil } }, reply?.id].compactMap { $0 }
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
        /// What asks for the older rows left out here: another one once more of them came.
        var from: Int? { if case .older(_, _, let from, _)? = row { from } else { nil } }
    }

    private var lines: [Line] { rows.enumerated().map { Line(index: $0.offset, row: $0.element) } + [Line(index: rows.count, row: nil)] }

    /// Above the rows built: the older ones, a batch more at a time.
    private func earlier(_ start: Int) -> some View {
        // With those the view leaves out of them.
        let more = rows[..<start].reduce(start) { if case .older(_, let count, _, _) = $1 { $0 + count - 1 } else { $0 } }
        return OlderLink(next: min(SessionWindow.batch, start), count: more) { run.sessionFrom[target] = SessionWindow.earlier(lines.map(\.id), from: run.sessionFrom[target]) }
            .padding(.bottom, SessionRhythm.round)
    }

    /// Loads the rows down from `id` when it is older than the rows built.
    private func reveal(_ id: Int) {
        let ids = lines.map(\.id)
        guard let i = ids.firstIndex(of: id), i < SessionWindow.start(ids, from: run.sessionFrom[target], step: step) else { return }
        (run.sessionFrom[target], sought) = (id, true)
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
    private var beneath: (turn: Served.Session.Head, open: Bool)? {
        guard !working, let at = rows.lastIndex(where: { if case .head(_, let t, _, _) = $0 { t.running } else { false } }), case .head(let id, let turn, let open, _) = rows[at] else { return nil }
        let start = first(lines)
        return passed == id || at < start ? (turn, open == true) : nil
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
            TurnHead(run: run, st: st, target: target, turn: t, quiet: t.running ? quiet : nil, open: open, held: run.sessionHeld[target]?.contains(id) == true) { toggle(r.id, !(open ?? false)) }
                // The line at the end makes the page taller, which moves this one further out of view while the
                // end is followed, and back into it when the line goes: neither undoes the other.
                .onGeometryChange(for: Bool.self) { t.running && $0.frame(in: .scrollView).maxY < SessionRhythm.block } action: { out in
                    if out { passed = id } else if passed == id { passed = nil }
                }
        case .activity(_, let es, let open, let summary, _): ActivityRow(run: run, events: es, open: open, summary: summary, st: st) { toggle(r.id, !(open ?? true)) }
        case .older(_, let count, let from, _): OlderLink(next: min(SessionWindow.batch, count), count: count) { run.showOlder(from: from, in: target) }
        case .text(_, let es, let reply, let folded, _):
            TextRow(events: es, reply: reply, folded: folded) { toggle(r.id, !(folded?.open ?? true)) }
                .modifier(ReplyFoot(run: run, said: st.session(target).saidAt[r.id], events: es))
        case .edits(_, let files, _): EditsCard(run: run, files: files, diffs: st.diffs, workdir: workdir)
        case .post(_, let p, let folded, _):
            PostRow(run: run, st: st, post: p, named: named, docked: docked, folded: folded) { toggle(r.id, !(folded?.open ?? true)) }
        }
    }

    /// Something came while the person reads further up.
    private var unseen: Bool { !thread.near && last != seen }

    /// Back to the newest item, following again.
    private var back: some View {
        Button { toEnd() } label: {
            Label(unseen ? L.text("有新消息") : L.text("回到最新"), systemImage: "arrow.down")
                .font(.note)
                .foregroundStyle(unseen ? Color.ink : Color.dim)
                .padding(.horizontal, 12).padding(.vertical, 6)
                .background(Color.up2, in: Capsule())
                .overlay(Capsule().strokeBorder(Color.line2))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .overOthers()
        .padding(.bottom, 10)
        .help(L.text("回到最新的消息，之后的新消息会继续显示在底部"))
        .accessibilityLabel(unseen ? L.text("有新消息，回到最新") : L.text("回到最新"))
    }

    private func go(to jump: RecordModel.Jump?) {
        guard let jump, rows.contains(where: { $0.id == jump.row }) else { return }
        reveal(jump.row)
        thread.go(to: .mark(String(jump.row), middle: false), animated: false)
    }

    private func toEnd() {
        sought = false
        // Back to the newest batch: what is dropped above is out of view on the way to the end.
        if run.sessionFrom[target] != nil { step = SessionWindow.steps.count; run.sessionFrom[target] = nil }
        thread.go(to: .end, animated: false)
    }

    /// The rows built stay as they are: none more come above by themselves, none go.
    private func hold() {
        guard run.sessionFrom[target] == nil else { return }
        let ids = lines.map(\.id)
        run.sessionFrom[target] = ids[SessionWindow.start(ids, from: nil, step: step)]
    }
}

/// Brings the `next` of the `count` older rows that are not there.
private struct OlderLink: View {
    let next: Int
    let count: Int
    let action: () -> Void
    @Local private var probe = UUID()

    var body: some View {
        let words = L.text("显示更早的 \(next) 条（还有 \(count) 条）")
        Button(words, action: action).buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim).probedButton(words, id: probe, action: action)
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

    /// How many rows as tall as the `built` ones, `content` points in all, cover a view `view` points tall twice over,
    /// in tens, so that it seldom changes.
    static func fit(_ built: Int, content: CGFloat, view: CGFloat) -> Int {
        guard built > 0, content > 0, view > 0 else { return batch }
        return min(batch, max(20, Int((2 * view * CGFloat(built) / content / 10).rounded(.up)) * 10))
    }

    /// Whether `rows` come faster than anyone reads: the newest `many` within `while` milliseconds.
    static func rushes(_ rows: [Served.Session.Row], many: Int = 30, while ms: Double = 3000) -> Bool {
        guard rows.count > many, let last = rows.last?.at, let before = rows[rows.count - 1 - many].at else { return false }
        return last - before < ms
    }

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
    /// The running turn whose own line is out of view, and whether its work is in view.
    let going: (turn: Served.Session.Head, open: Bool)?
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
                let line = RunningLine(run: run, st: st, target: target, turn: going.turn, quiet: quiet, counts: false, open: going.open)
                line.padding(.top, SessionRhythm.block).probedSessionGoing(line.said(now: going.turn.start))
            }
            if text.isEmpty && !atWork && going == nil { Color.clear.frame(height: 1) }
        }
    }
}
