import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// One subtask in the panel: whose it is and how it stands, then its session, to follow and to step
/// into, what was asked for, what came of it, and everything that happened to it.
struct SubtaskPane: View {
    enum Part: CaseIterable { case session, brief, result, course }
    let run: RecordModel
    let st: Served.Record
    let id: String
    /// Nil until the person picks one: its session once there is one, before that what it is for.
    @Local private var part: Part?

    var body: some View {
        if let t = st.subtasks[id] {
            let info = st.session(.subtask(id))
            let shown = part ?? (info.evs.isEmpty ? .brief : .session)
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 10) {
                    head(t)
                    Text(t.title).font(.strong).selectable().fixedSize(horizontal: false, vertical: true)
                    Segmented(Part.allCases, selection: Binding(get: { shown }, set: { part = $0 }), label: L.text("看这个子任务的什么"), title: Self.title)
                }
                .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 10)
                switch shown {
                case .session: SessionCard(run: run, st: st, title: run.who(t.member).name, info: info, target: .subtask(id), place: .panel)
                case .brief: PanelScroll { SubtaskBrief(run: run, st: st, t: t) }
                case .result: PanelScroll { SubtaskResult(run: run, st: st, t: t) }
                case .course: PanelScroll { SubtaskCourse(run: run, st: st, t: t) }
                }
            }
        } else {
            PanelScroll { EmptyNote(run.isReplaying ? L.text("在当前回放位置，这个子任务还不存在。") : L.text("这个任务里没有 \(id)。")) }
        }
    }

    static func title(_ part: Part) -> String {
        switch part {
        case .session: L.text("会话")
        case .brief: L.text("要求")
        case .result: L.text("结果")
        case .course: L.text("经过")
        }
    }

    private func head(_ t: SubtaskState) -> some View {
        let w = run.who(t.member)
        let (label, tone) = t.pill
        return HStack(spacing: 10) {
            Face(w.person, size: 30).memberHover(w)
            VStack(alignment: .leading, spacing: 0) {
                Text(w.name).font(.strong).lineLimit(1)
                Text(verbatim: w.setup.isEmpty ? w.agentName : w.setup).font(.note).foregroundStyle(Color.faint).lineLimit(1)
            }
            Spacer(minLength: 8)
            Text(verbatim: [t.attemptLabel, label].compactMap { $0 }.joined(separator: " · ")).font(.note).foregroundStyle(tone.needsPerson ? Color.you : .dim).fixedSize()
        }
    }
}

/// What the lead asked for: the words it handed over, what the work is checked against, what it
/// waits for and what waits for it, and where it runs.
struct SubtaskBrief: View {
    let run: RecordModel
    let st: Served.Record
    let t: SubtaskState

    var body: some View {
        let page = st.page.subtasks[t.id] ?? ServedPage.SubtaskPage()
        VStack(alignment: .leading, spacing: 8) {
            Text(L.text("\(run.who("lead").name) 派的活。做完把结果交回给 \(run.who("lead").name)。")).font(.note).foregroundStyle(Color.faint)
            if !t.description.isEmpty { MarkdownText(text: t.description) }
            if !page.structure.isEmpty { Text(verbatim: page.structure).font(.note).foregroundStyle(Color.dim).selectable() }
            if let git = st.session(.subtask(t.id)).git { Text(verbatim: git).font(.note).foregroundStyle(Color.dim).selectable() }
            if !t.accept.isEmpty {
                PartTitle(L.text("验收标准"))
                CriteriaList(t.accept)
            }
            others(L.text("等它们做完才开始"), t.deps)
            others(L.text("等它做完才开始"), page.downstream)
            if !page.env.isEmpty { Fold(L.text("运行环境")) { KV(rows: page.env) }.padding(.top, 6) }
        }
    }

    @ViewBuilder private func others(_ title: String, _ ids: [String]) -> some View {
        if !ids.isEmpty {
            PartTitle(title)
            VStack(spacing: 0) { ForEach(ids, id: \.self) { SubtaskRow(run: run, st: st, id: $0) } }
        }
    }
}

/// Acceptance criteria, as the lead wrote them.
struct CriteriaList: View {
    let criteria: [String]
    init(_ criteria: [String]) { self.criteria = criteria }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(criteria.enumerated()), id: \.offset) { _, c in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(verbatim: "·").foregroundStyle(Color.faint).accessibilityHidden(true)
                    Text(MD.inline(c)).selectable().fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }
}

/// What came of it: each try and why it ended, the result in the executor's words, the
/// issues found in it (those it found, for a critique), what it left behind.
struct SubtaskResult: View {
    let run: RecordModel
    let st: Served.Record
    let t: SubtaskState

    /// Whether nothing below has anything to show, as in a first try still at work.
    static func isEmpty(_ t: SubtaskState, issues: [IssueLine]) -> Bool {
        t.attempts.count < 2 && t.attempts.allSatisfy { $0.problem == nil } && t.summary.isEmpty && issues.isEmpty && t.outputs.isEmpty
    }

    var body: some View {
        let issues = st.page.subtasks[t.id]?.issues ?? []
        VStack(alignment: .leading, spacing: 10) {
            if Self.isEmpty(t, issues: issues) { EmptyNote(L.text("还没有结果。")) }
            // Told once tried more than once, or when a try failed.
            if t.attempts.count > 1 || t.attempts.contains(where: { $0.problem != nil }) {
                ForEach(t.attempts.indices, id: \.self) { i in
                    let a = t.attempts[i]
                    HStack(spacing: 8) {
                        Text(verbatim: L.text("第 \(a.n) 次"))
                        Text(verbatim: a.pill.0).foregroundStyle(a.pill.1.needsPerson ? Color.you : .faint)
                        Spacer(minLength: 0)
                        Text(L.clock(a.start)).font(.mono).foregroundStyle(Color.faint)
                    }
                    .font(.note).help(a.session)
                    if let p = a.problem { ProblemNote(problem: p, store: run.store) }
                }
            }
            if !t.summary.isEmpty { MarkdownText(text: t.summary) }
            if !issues.isEmpty {
                PartTitle(L.text("问题"))
                ForEach(issues) { i in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        SubtaskId(i.id)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(MD.inline(i.text)).fixedSize(horizontal: false, vertical: true)
                            if !i.detail.isEmpty {
                                Text(MD.inline(i.detail)).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                            }
                        }
                        .selectable()
                        Spacer(minLength: 4)
                        Text(verbatim: i.pill.0).font(.note).foregroundStyle(i.pill.1.needsPerson ? Color.you : .faint)
                    }
                }
            }
            if !t.outputs.isEmpty {
                PartTitle(L.text("产出"))
                VStack(spacing: 0) { ForEach(t.outputs, id: \.seq) { OutputRow(run: run, output: $0) } }
            }
        }
    }
}

/// What happened to it: what was said about it, then its trace, which is long and repeats the audit
/// log, folded until asked for.
struct SubtaskCourse: View {
    let run: RecordModel
    let st: Served.Record
    let t: SubtaskState

    var body: some View {
        let posts = st.feed.topics[t.id] ?? []
        let trace = st.page.subtasks[t.id]?.trace ?? []
        VStack(alignment: .leading, spacing: 16) {
            if posts.isEmpty && trace.isEmpty { EmptyNote(L.text("还没有发生什么。")) }
            ForEach(posts) { PostRow(run: run, st: st, post: $0, inTopic: true) }
            if !trace.isEmpty {
                Fold(L.text("执行轨迹 \(trace.count) 条")) {
                    // Lazy: a long subtask has hundreds of events, built only as they scroll into view.
                    LazyVStack(alignment: .leading, spacing: 8) { ForEach(trace) { TraceLine(run: run, row: $0) } }
                }
                Button(L.text("在审计日志中查看")) { run.showAudit(subtask: t.id) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
            }
        }
    }
}

/// One row of a subtask's trace, as the server writes it.
struct TraceLine: View {
    let run: RecordModel
    let row: TraceRow

    var body: some View {
        if let a = row.attempt {
            HStack(spacing: 8) {
                Text(verbatim: a.title).foregroundStyle(Color.ink)
                Text(verbatim: a.agentName)
                Spacer(minLength: 0)
                time
            }
            .font(.note).foregroundStyle(Color.faint).lineLimit(1)
            .help([a.session, a.place].joined(separator: "\n"))
        } else {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: Self.symbol(row.mark.icon)).font(.icon(.small, .medium))
                    .foregroundStyle(row.mark.tone?.needsPerson == true ? Color.you : .faint).frame(width: 14).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    (Text(row.who).foregroundStyle(Color.ink) + Text(verbatim: "  " + row.text).foregroundStyle(Color.dim)).font(.note).selectable()
                    if let d = row.detail { detail(d) }
                }
                Spacer(minLength: 0)
                time
            }
        }
    }

    private var time: some View {
        Button { run.showAudit(at: row.seq) } label: { Text(L.clock(row.ts)).font(.monoFine).foregroundStyle(Color.faint) }
            .buttonStyle(.plain).help(L.text("在审计日志中查看这条事件"))
    }

    @ViewBuilder private func detail(_ d: TraceRow.Detail) -> some View {
        switch d.kind {
        case .call: Text(verbatim: d.text).font(.mono).foregroundStyle(Color.faint)
        case .code: CodeBlock(text: d.text)
        case .note, nil: Note(text: d.text, tone: d.tone)
        }
    }

    /// An event kind's symbol, as the server names it (`EventMark`).
    static func symbol(_ icon: EventMark.Icon?) -> String {
        switch icon {
        case .created: "sparkle"
        case .stop: "stop.fill"
        case .pause, .interrupt: "pause.fill"
        case .start: "play.fill"
        case .next: "chevron.right"
        case .assign, .route: "arrow.up.right"
        case .fail: "xmark"
        case .retry: "arrow.clockwise"
        case .reopen: "arrow.counterclockwise"
        case .submit: "arrow.up.to.line"
        case .done: "checkmark"
        case .output: "doc"
        case .handoff: "arrow.left.arrow.right"
        case .question: "questionmark"
        case .escalate: "arrow.up"
        case .write: "pencil"
        case .reply: "arrowshape.turn.up.left"
        case .flag: "flag"
        case .delivered: "shippingbox"
        case .blocked: "nosign"
        case .forward: "arrow.right"
        case .waiting: "circle.dotted"
        case .tool: "wrench"
        case .quote: "quote.opening"
        case .hand: "hand.raised"
        case .warning: "exclamationmark.triangle"
        case .stall: "hourglass"
        case .split: "scissors"
        case .dot, nil: "circle"
        }
    }
}

/// A member in the panel: who they are, how they stand, their session across everything they did
/// here, and what they were given. The lead's session is the conversation beside it.
struct MemberPane: View {
    enum Part: CaseIterable { case session, work }
    let run: RecordModel
    let st: Served.Record
    let id: String
    @Local private var part = Part.session

    var body: some View {
        let w = run.who(id)
        let line = st.members.first { $0.id == id }
        let work = st.orderedSubtasks.filter { $0.member == id }
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    Face(w.person, size: 30)
                    VStack(alignment: .leading, spacing: 0) {
                        HStack(spacing: 8) {
                            Text(w.name).font(.strong).lineLimit(1)
                            if w.lead { Tag(L.text("负责人")) }
                            if line?.left == true { Tag(L.text("已离开")) }
                        }
                        Text(verbatim: [w.setup.isEmpty ? w.agentName : w.setup, w.version].filter { !$0.isEmpty }.joined(separator: " · ")).font(.note).foregroundStyle(Color.faint).lineLimit(1)
                    }
                    Spacer(minLength: 8)
                    if let line { Text(verbatim: line.pill.0).font(.note).foregroundStyle(line.pill.1.needsPerson ? Color.you : .dim).fixedSize() }
                }
                if !w.duty.isEmpty { Text(verbatim: w.duty).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
                if !w.lead {
                    Segmented(Part.allCases, selection: $part, label: L.text("看这个人的什么")) { $0 == .session ? L.text("会话") : L.text("子任务 \(work.count)") }
                }
            }
            .padding(.horizontal, 16).padding(.top, 14).padding(.bottom, 10)
            if w.lead || part == .work {
                PanelScroll {
                    if let line {
                        Text(verbatim: [line.line, line.stats].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")).font(.note).foregroundStyle(Color.faint).padding(.bottom, 8)
                    }
                    if work.isEmpty { EmptyNote(w.lead ? L.text("负责人管规划和协调，和它的对话在左边。") : L.text("还没有分配子任务。")) }
                    ForEach(work, id: \.id) { SubtaskRow(run: run, st: st, id: $0.id) }
                }
            } else {
                SessionCard(run: run, st: st, title: w.name, info: st.session(.member(id)), target: .member(id), place: .panel)
            }
        }
    }
}
