import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// A task's page: the conversation with its lead under the team's timeline, and beside it what a
/// member or a subtask did, the changes, the acceptance criteria, the audit log. Waiting in the
/// dispatch queue, what it will do and where it waits.
package struct RunView: View {
    let run: RecordModel

    package init(run: RecordModel) {
        self.run = run
    }

    package var body: some View {
        if QueuedWork.holds(run) {
            QueuedView(run: run)
        } else {
            let st = run.shown
            SessionPage(run: run, plan: L.text("验收标准"), note: L.text("发给 \(run.who("lead").name)。要和别人说，点时间线上那个人的一段")) {
                if run.isReplaying { ReplayBar(run: run) }
                if let t = st.timeline { TimelinePane(run: run, st: st, timeline: t).tourSpot(.subtasks, run.store.tourStage) }
            } pane: { RunPane(run: run, open: $0) }
            // Its delivery is on this page: looked at, it leaves the inbox. Not under the settings.
            .task(id: run.loaded && !run.store.showingSettings ? run.store.inbox.delivery(of: run.id)?.key : nil) { await run.store.inbox.see(run.store) }
        }
    }
}

/// The tabs of the panel that are a task's own.
package struct RunPane: View {
    let run: RecordModel
    let open: RunPanel

    package init(run: RecordModel, open: RunPanel) {
        self.run = run
        self.open = open
    }

    package var body: some View {
        let st = run.shown
        switch open {
        case .subtask(let id): SubtaskPane(run: run, st: st, id: id).id(id)
        case .member(let id): MemberPane(run: run, st: st, id: id).id(id)
        case .plan: PlanPane(run: run, st: st)
        case .audit: AuditPane(run: run)
        case .changes, .files, .work: EmptyView()
        }
    }
}

/// Who worked on what, when, over the conversation: a stretch opens its subtask in the panel, a name
/// opens that member's work, and a stretch of the lead's own goes to it in the conversation.
struct TimelinePane: View {
    let run: RecordModel
    let st: Served.Record
    let timeline: ServedTimeline
    /// Folded for every task, until opened again.
    @AppStorage("janus.timelineFolded", store: .janus) private var folded = false

    var body: some View {
        let rows = Self.rows(timeline) { run.who($0).person }
        // The tour points at someone's stretch.
        let folded = folded && run.store.tourStage == nil
        ScrollView {
            Timeline(rows: rows, ticks: timeline.ticks.map { Timeline.Tick(at: $0.at, label: $0.label) },
                     gaps: timeline.gaps.map { Timeline.Gap(from: $0.from, to: $0.to, shown: $0.shown, label: $0.label) }, from: timeline.from, to: timeline.to,
                     live: timeline.live && !run.isReplaying, selected: selected(rows), folded: folded, fold: { withAnimation(Motion.quick) { self.folded.toggle() } }) { row, block in
                if let id = subtask(of: block, in: row) { run.showSubtask(id) } else { seek(block.from) }
            } pickRow: { row in
                run.panel = .member(row.id)
            }
        }
        // A big team's scrolls in its place: the conversation keeps most of the page.
        .scrollBounceBehavior(.basedOnSize)
        .frame(height: min(Timeline.height(rows: rows.count, folded: folded), 232))
        .pane()
        .accessibilityValue(timeline.line)
    }

    /// The timeline's rows as the design draws them.
    static func rows(_ t: ServedTimeline, person: (String) -> Person) -> [Timeline.Row] {
        t.tracks.map { track in
            var seen = Set<String>()
            return Timeline.Row(id: track.member, person: person(track.member), name: track.name, blocks: track.segments.enumerated().map { i, s in
                // A line comes down from the lead where a try begins, not where its work goes on
                // after a wait.
                let handed = s.attempt.map { n in s.subtask.map { seen.insert("\($0)#\(n)").inserted } ?? false } ?? false
                return Timeline.Block(id: "\(track.member)#\(i)", title: [s.subtask, s.title].compactMap { $0 }.joined(separator: " "), from: s.from, to: s.to,
                                      look: look(s), handedOut: handed, status: s.pill.0)
            })
        }
    }

    private static func look(_ s: ServedTimeline.Segment) -> Timeline.Block.Look {
        switch s.state {
        case .working: .working
        case .waiting: s.pill.1.needsPerson ? .asking : .waiting
        case .failed, .interrupted: .cut
        case .done, .cancelled, nil: .done
        }
    }

    private func subtask(of block: Timeline.Block, in row: Timeline.Row) -> String? {
        guard let i = row.blocks.firstIndex(of: block), let track = timeline.tracks.first(where: { $0.member == row.id }) else { return nil }
        return track.segments[i].subtask
    }

    /// The newest stretch of the subtask the panel shows.
    private func selected(_ rows: [Timeline.Row]) -> String? {
        guard case .subtask(let id) = run.panel else { return nil }
        for track in timeline.tracks {
            if let i = track.segments.lastIndex(where: { $0.subtask == id }) { return "\(track.member)#\(i)" }
        }
        return nil
    }

    /// Brings the lead's turn at that moment into view.
    private func seek(_ at: Double) {
        let rows = SessionCard.rows(run: run, st: st, info: st.session(.member("lead")), target: .member("lead"))
        let turns = rows.compactMap { row -> (id: Int, start: Double)? in if case .head(let id, let head, _, _) = row { (id, head.start) } else { nil } }
        // A stretch starts with its turn, give or take the moment between the two records.
        guard let turn = turns.last(where: { $0.start <= at + 2000 }) ?? turns.first else { return }
        run.showAsked(.member("lead"), row: turn.id)
    }
}

/// A run waiting in the dispatch queue: it starts by itself once a slot is free; the person may
/// start it now (past the slots) or cancel it. One stopped while it waited has nothing more to show.
struct QueuedView: View {
    let run: RecordModel

    var body: some View {
        VStack(spacing: 6) {
            SessionBar(run: run, st: run.state, plan: nil)
            QueuedWork(run: run).pane()
        }
    }
}

/// What a waiting run will do, where it stands in the queue, and starting it now.
package struct QueuedWork: View {
    let run: RecordModel

    package init(run: RecordModel) { self.run = run }

    /// Whether `run` waits there, or was stopped while it did: it has only this to show.
    package static func holds(_ run: RecordModel) -> Bool {
        run.state.run.status == .queued || run.state.run.status == .cancelled && run.members.isEmpty
    }

    package var body: some View {
        let st = run.state
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                Said(run: run, st: st, text: st.run.goal, images: st.run.images, by: st.page.goalBy)
                VStack(alignment: .leading, spacing: 10) {
                    Text(verbatim: runLabel(run.runJSON).0).font(.strong)
                    let waits = st.run.status == .queued
                    Text(waits ? L.text("同时做的任务已经到上限，前面的做完或暂停后，这个会自动开始。") : L.text("排队时就停下了，没有人开始做。"))
                        .foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                    if waits {
                        HStack(spacing: 8) {
                            Button(L.text("马上开工")) { Task { await run.act(.start) } }.buttonStyle(.primary)
                                .disabled(!st.allowed.ok("start")).help(st.allowed.ok("start") ? L.text("跳过排队，马上开工") : st.allowed.why("start"))
                            Button(L.text("取消任务")) { cancelRun(run) }.buttonStyle(.line)
                        }
                    }
                }
                .padding(.horizontal, 16).padding(.vertical, 14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.pane))
            }
            .frame(maxWidth: SessionRhythm.reading)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
    }
}

/// Over the page while it shows an earlier moment: where that is among the events, the way to step
/// through them, and back to now.
struct ReplayBar: View {
    let run: RecordModel

    var body: some View {
        let n = run.lastSeq
        let pos = run.replay ?? n
        // The log is read for the bar (`loadLog`); until then it shows the position alone.
        let log = run.log ?? []
        let e = pos >= 1 && pos <= log.count ? log[pos - 1] : nil
        HStack(spacing: 10) {
            Text(L.text("回放")).font(.strong).help(L.text("只读，当时的状态"))
            IconButton(symbol: "chevron.left", label: L.text("上一条事件"), size: .small, help: L.text("上一条事件（←）")) { run.replay = max(1, pos - 1) }
                .keyboardShortcut(.leftArrow, modifiers: [])
            Slider(value: Binding(get: { Double(pos) }, set: { run.replay = max(1, min(n, Int($0.rounded()))) }), in: 1...Double(max(n, 2)))
                .controlSize(.small).frame(minWidth: 80, maxWidth: 260)
                .accessibilityLabel(L.text("回放位置"))
                .accessibilityValue(L.text("第 \(pos) 条，共 \(n) 条"))
            IconButton(symbol: "chevron.right", label: L.text("下一条事件"), size: .small, help: L.text("下一条事件（→）")) { run.replay = min(n, pos + 1) }
                .keyboardShortcut(.rightArrow, modifiers: [])
            Text(verbatim: "\(pos) / \(n)").font(.mono).foregroundStyle(Color.dim).fixedSize()
            Text(verbatim: e.map { "\(L.clock($0.ts)) · \(L.text("\(run.who($0.actor).name)：\(L.short($0.text.isEmpty ? $0.raw["type"].str : $0.text, 60))"))" } ?? "").font(.note).foregroundStyle(Color.dim).lineLimit(1)
            Spacer(minLength: 0)
            Button(L.text("回到实时")) { run.replay = nil }.buttonStyle(.primary).controlSize(.small).help(L.text("退出回放（Esc）"))
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
        .pane()
        .task { run.loadLog() }
    }
}
