import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// One subtask: its session, acceptance criteria, trace, prompt, assignment, dependencies, attempts,
/// environment and outputs.
struct SubtaskView: View {
    let run: RecordModel
    let subtaskId: String

    var body: some View {
        let st = run.shown
        if let t = st.subtasks[subtaskId] {
            content(st, t)
        } else {
            VStack(spacing: 10) {
                Text(run.isReplaying ? L.text("在当前回放位置，这个子任务还不存在。") : L.text("这个任务里没有 \(subtaskId)。")).foregroundStyle(.secondary)
                Button(L.text("返回工作台")) { run.show(.workbench) }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func content(_ st: Served.Record, _ t: SubtaskState) -> some View {
        let (label, tone) = t.pill
        let page = st.page.subtasks[t.id] ?? ServedPage.SubtaskPage()
        let trace = page.trace
        let w = run.who(t.member)
        // The evidence summary is a display grouping of what the events recorded; whether the subtask
        // passed stays with `subtask.succeeded` / `verification.*`.
        let summary = st.evidence[t.id] ?? SubtaskEvidence()
        let verifiers = summary.verifications
        let session = st.session(.subtask(t.id))
        return ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .top) {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 6) {
                            SubtaskTag(id: t.id)
                            Pill(label, tone)
                            AttemptPill(subtask: t)
                        }
                        Text(t.title).font(.display(.title2)).selectable()
                        if !t.description.isEmpty { Text(t.description).foregroundStyle(.secondary).selectable() }
                        if !page.structure.isEmpty { Text(verbatim: page.structure).font(.caption).foregroundStyle(.secondary).selectable() }
                        if let git = session.git { Text(verbatim: git).font(.caption).foregroundStyle(.secondary).selectable() }
                    }
                    Spacer()
                    Button(L.text("在审计日志中查看")) { run.auditCat = "all"; run.auditSubtask = t.id; run.auditActor = ""; run.highlight = nil; run.show(.audit) }
                }
                AdaptiveColumns(side: 330) {
                    VStack(alignment: .leading, spacing: 14) {
                        SessionCard(run: run, st: st, title: L.text("会话"), info: session, target: .subtask(t.id))
                            .frame(height: 560)
                        // The full trace is long and repeats the audit log; it stays folded until asked for.
                        if !trace.isEmpty {
                            Card {
                                DisclosureGroup {
                                    // Lazy: a long subtask has hundreds of events, built only as they scroll into view.
                                    LazyVStack(alignment: .leading, spacing: 8) { ForEach(trace) { r in TimelineRow(run: run, row: r, checks: st.checks[r.seq] ?? []) } }.padding(.top, 6)
                                } label: {
                                    HStack { Text(L.text("执行轨迹")).font(.headline); Text(verbatim: L.text("\(trace.count) 条事件")).font(.caption).foregroundStyle(.secondary) }
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity)
                    VStack(alignment: .leading, spacing: 14) {
                        // What the subtask came back with, first: where it disagrees with the working directory,
                        // then each criterion with its evidence method and the whole evidence. What the
                        // executor added, the independent verification, the risks and the reminders stay
                        // apart from each other.
                        if !t.accept.isEmpty || !t.checks.isEmpty || !t.summary.isEmpty {
                            Card {
                                HStack(spacing: 8) {
                                    Text(L.text("验收标准")).font(.headline)
                                    Spacer()
                                    if summary.criteria > 0 {
                                        Text(verbatim: L.text("\(summary.criteria) 条 · 通过 \(summary.passed) 条")).font(.caption).foregroundStyle(.secondary)
                                    }
                                }
                                if !t.traceGaps.isEmpty {
                                    Note(text: L.text("和工作目录对不上：\n\(t.traceGaps.map { "· \($0)" }.joined(separator: "\n"))"), tone: .amber)
                                }
                                if !t.traceNotes.isEmpty {
                                    Note(text: t.traceNotes.joined(separator: "\n"))
                                }
                                // One row per criterion, and every check is kept even when it names no criterion.
                                ForEach(summary.rows) { row in
                                    CheckLine(line: row.line)
                                }
                                if !t.checks.isEmpty {
                                    Text(verbatim: L.text("证据：\(summary.counts)")).font(.caption).foregroundStyle(.secondary).selectable()
                                }
                                EvidenceReminders(reminders: summary.reminders)
                                if !t.verificationFailures.isEmpty {
                                    Note(text: L.text("最近一次核对没有通过：\n\(t.verificationFailures.map { "· \($0)" }.joined(separator: "\n"))"), tone: .red)
                                }
                                if !t.evidence.isEmpty {
                                    Divider()
                                    Text(L.text("协作者提交的其他证据")).font(.callout).foregroundStyle(.secondary)
                                    VStack(alignment: .leading, spacing: 3) {
                                        ForEach(t.evidence.indices, id: \.self) { i in
                                            Text(MD.inline(t.evidence[i])).font(.callout).selectable().fixedSize(horizontal: false, vertical: true)
                                        }
                                    }
                                }
                                if !verifiers.isEmpty {
                                    Divider()
                                    Text(L.text("独立验证")).font(.callout).foregroundStyle(.secondary)
                                    VerificationList(records: verifiers)
                                }
                                if !t.risks.isEmpty {
                                    Divider()
                                    Text(L.text("风险（协作者自报）")).font(.callout).foregroundStyle(.secondary)
                                    VStack(alignment: .leading, spacing: 3) { RiskList(risks: t.risks) }
                                }
                                if !t.summary.isEmpty {
                                    Divider()
                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(L.text("结果")).font(.callout).foregroundStyle(.secondary)
                                        Text(MD.inline(t.summary)).font(.callout).selectable().fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }
                        }
                        Card {
                            KV(rows: [(L.text("协作者"), w.name)])
                            depRow(L.text("上游"), t.deps, st)
                            depRow(L.text("下游"), page.downstream, st)
                            if !t.attempts.isEmpty {
                                Divider()
                                Text(L.text("尝试")).font(.callout).foregroundStyle(.secondary)
                                ForEach(t.attempts.indices, id: \.self) { i in
                                    let a = t.attempts[i]
                                    let (al, at) = a.pill
                                    VStack(alignment: .leading, spacing: 4) {
                                        HStack {
                                            Text(verbatim: "#\(a.n)").fontWeight(.semibold)
                                            Pill(al, at)
                                            Spacer()
                                            Text(L.clock(a.start)).font(.caption).foregroundStyle(.secondary)
                                        }
                                        .help(a.session)
                                        if let p = a.problem { ProblemNote(problem: p, store: run.store) }
                                    }
                                }
                            }
                            Divider()
                            DisclosureGroup(L.text("运行环境")) {
                                KV(rows: page.env)
                                    .padding(.top, 6)
                            }
                            .font(.callout)
                        }
                        if !t.outputs.isEmpty {
                            Card {
                                HStack { Text(L.text("输出")).font(.headline); Text(verbatim: "\(t.outputs.count)").font(.caption).foregroundStyle(.secondary) }
                                ForEach(t.outputs, id: \.seq) { a in
                                    VStack(alignment: .leading, spacing: 2) {
                                        HStack { Text(a.name).fontWeight(.semibold); Spacer(); Button(a.isDiff ? L.text("审阅") : L.text("查看")) { if a.isDiff { DiffWindow.open(run: run, output: a) } else { DocumentWindow.open(run: run, path: a.path, title: a.name) } }.buttonStyle(.link) }
                                        if !a.desc.isEmpty { Text(a.desc).font(.caption).foregroundStyle(.secondary) }
                                    }
                                    .help(L.text("\(L.tilde(a.path)) · 尝试 \(a.attempt) · sha256 \(a.hash)…"))
                                }
                            }
                        }
                    }
                }
            }
            .padding(20)
        }
    }

    private func depRow(_ label: String, _ ids: [String], _ st: Served.Record) -> some View {
        HStack(alignment: .top) {
            Text(label).foregroundStyle(.secondary).frame(width: 72, alignment: .leading)
            VStack(alignment: .leading, spacing: 3) {
                if ids.isEmpty { Text(L.text("无")).foregroundStyle(.secondary) }
                ForEach(ids, id: \.self) { d in Button(String("\(d) \(st.subtasks[d]?.title ?? "")")) { run.page = .subtask(d) }.buttonStyle(.link) }
            }
        }
        .font(.callout)
    }
}

/// Which attempt a subtask is on, once it has been tried more than once, as the server says.
struct AttemptPill: View {
    let subtask: SubtaskState
    var body: some View {
        if let label = subtask.attemptLabel { Pill(label) }
    }
}

/// One row of a subtask's trace, as the server writes it.
struct TimelineRow: View {
    let run: RecordModel
    let row: TraceRow
    /// The checks of the row's event (the view's `checks` at its seq), shown under a result.
    let checks: [CheckView]

    var body: some View {
        if let a = row.attempt {
            HStack(spacing: 10) {
                Text(verbatim: a.title).fontWeight(.semibold)
                Text(verbatim: a.agentName).foregroundStyle(.secondary)
                Text(a.session).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                Text(verbatim: a.place).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle).help(a.place)
                Spacer()
                SeqButton(seq: row.seq, run: run)
            }
            .font(.callout)
            .padding(.vertical, 4)
            .padding(.horizontal, 8)
            .background(Color.secondary.opacity(0.07), in: RoundedRectangle(cornerRadius: Radius.control))
        } else {
            HStack(alignment: .top, spacing: 10) {
                EventIcon(mark: row.mark)
                VStack(alignment: .leading, spacing: 4) {
                    (Text(row.who).fontWeight(.semibold) + Text("　" + row.text)).font(.callout).selectable()
                    if let d = row.detail { detail(d) }
                }
                Spacer()
                Text(L.clock(row.ts)).font(.caption).foregroundStyle(.secondary)
                SeqButton(seq: row.seq, run: run)
            }
        }
    }

    @ViewBuilder private func detail(_ d: TraceRow.Detail) -> some View {
        switch d.kind {
        case .call: Text(verbatim: d.text).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
        case .code: CodeBlock(text: d.text)
        case .checks:
            CheckLines(lines: checks, dense: true)
            if !d.text.isEmpty { Note(text: d.text, tone: .amber) }
        case .note, nil: Note(text: d.text, tone: d.tone)
        }
    }
}

/// An event kind's symbol, as the server names it (`EventMark`), drawn as the app's glyph.
struct EventIcon: View {
    let mark: EventMark

    static func glyph(_ icon: EventMark.Icon?) -> String {
        switch icon {
        case .created: "✦"
        case .stop: "■"
        case .pause: "Ⅱ"
        case .start: "▶"
        case .next: "▸"
        case .assign: "↗"
        case .fail: "✕"
        case .retry: "↻"
        case .reopen: "↺"
        case .submit: "⇪"
        case .done: "✓"
        case .output: "▤"
        case .handoff: "⇄"
        case .question: "?"
        case .escalate: "⇡"
        case .reply: "↩"
        case .flag: "⚑"
        case .delivered: "★"
        case .blocked: "⊘"
        case .forward: "→"
        case .waiting: "◌"
        case .tool: "⌘"
        case .route: "↪"
        case .quote: "❝"
        case .hand: "✋"
        case .interrupt: "‖"
        case .warning: "⚠"
        case .stall: "⏳"
        case .split: "✂"
        case .dot, nil: "·"
        }
    }

    var body: some View {
        let tone = mark.tone
        Text(Self.glyph(mark.icon))
            .font(.system(size: 12, weight: .semibold))
            .frame(width: 22, height: 22)
            .foregroundStyle(tone?.color ?? .secondary)
            .background((tone?.color ?? .secondary).opacity(0.12), in: Circle())
    }
}
