import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// How acceptance evidence is shown: each criterion with how it was checked and the evidence, then the
// independent verification, the trace gaps and the risks apart from it. Marks repeat what the text
// already says, so dark mode, VoiceOver and a black-and-white screenshot keep the meaning
// (docs/architecture/20261206-macos_run_page.md#evidence_methods).

/// One criterion with the check that answered it, as the server writes it: whether it holds, how it
/// was checked (「测试」「命令」「检查」「推理判断」「未核实」, 「未说明」 for a check recorded without
/// one), and the evidence (two lines until asked for the rest).
package struct CheckLine: View {
    let line: CheckView
    @Local private var whole = false

    package init(line: CheckView) { self.line = line }

    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: line.mark == .passed ? "checkmark" : line.mark == .failed ? "xmark" : "circle")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(line.mark == .passed ? Color.dim : line.mark == .failed ? .you : .faint)
                .frame(width: 14)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(line.criterion).selectable().fixedSize(horizontal: false, vertical: true)
                if !line.evidence.isEmpty {
                    (Text(verbatim: "\(line.method.text)  ").foregroundStyle(Color.faint) + Text(MD.inline(line.evidence)))
                        .font(.note).foregroundStyle(Color.dim)
                        .lineLimit(whole ? nil : 2)
                        .selectable()
                        .fixedSize(horizontal: false, vertical: true)
                    if line.folds {
                        Button(whole ? L.text("收起") : L.text("全文")) { whole.toggle() }
                            .buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                            .accessibilityLabel(whole ? L.text("收起证据") : L.text("展开证据全文"))
                    }
                } else {
                    (Text(verbatim: "\(line.method.text)  ").foregroundStyle(Color.faint) + Text(line.noEvidence ?? "").foregroundStyle(Color.you)).font(.note)
                }
            }
            .help(L.text("证据方法：\(line.method.text) · \(line.method.help)"))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(line.voice)
    }
}

/// A record's checks, each as a line.
package struct CheckLines: View {
    let lines: [CheckView]
    package init(lines: [CheckView]) { self.lines = lines }

    package var body: some View {
        ForEach(Array(lines.enumerated()), id: \.offset) { _, l in CheckLine(line: l) }
    }
}

/// Everything recorded about whether a piece of work holds: what it was checked against and how, what
/// disagrees with the working directory, those who verified it, and the risks its executor named.
package struct EvidenceBody: View {
    let checks: [CheckView]
    /// 「测试 1 条、命令 2 条」.
    let counts: String
    let reminders: [String]
    let verifications: [VerificationRecord]
    let gaps: [String]
    let notes: [String]
    let risks: [String]

    /// As the delivery recorded it.
    package init(_ record: DeliveryAcceptance) {
        checks = record.checks
        counts = record.counts
        reminders = record.reminders
        verifications = record.verifications
        gaps = record.traceGaps
        notes = record.traceNotes
        risks = record.risks
    }

    /// As it stands now.
    package init(_ evidence: SubtaskEvidence, of t: SubtaskState) {
        checks = evidence.rows.map(\.line)
        counts = t.checks.isEmpty ? "" : evidence.counts
        reminders = evidence.reminders
        verifications = evidence.verifications
        gaps = t.traceGaps
        notes = t.traceNotes
        risks = t.risks
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !gaps.isEmpty { Note(text: list(L.text("结果和工作目录对不上："), gaps), tone: .amber) }
            CheckLines(lines: checks)
            if !counts.isEmpty { Text(verbatim: L.text("证据：\(counts)")).font(.note).foregroundStyle(Color.faint).selectable() }
            if !reminders.isEmpty { Note(text: list(L.text("提醒（不影响是否通过）："), reminders)) }
            if !notes.isEmpty { Note(text: notes.joined(separator: "\n")) }
            if !verifications.isEmpty {
                PartTitle(L.text("独立验证"))
                VerificationList(records: verifications)
            }
            if !risks.isEmpty {
                PartTitle(L.text("做的人说的风险"))
                RiskList(risks: risks)
            }
        }
    }

    private func list(_ title: String, _ lines: [String]) -> String {
        ([title] + lines.map { "· \($0)" }).joined(separator: "\n")
    }
}

/// The name of a part inside a panel, over what it holds.
package struct PartTitle: View {
    let text: String
    package init(_ text: String) { self.text = text }

    package var body: some View {
        Text(text).font(.note).foregroundStyle(Color.faint).padding(.top, 6).accessibilityAddTraits(.isHeader)
    }
}

/// The subtasks that verified a subtask independently, each with its own conclusion, checks, evidence and
/// risks, kept apart from what the executor reported.
struct VerificationList: View {
    let records: [VerificationRecord]

    var body: some View {
        ForEach(records) { v in
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    SubtaskId(v.subtask)
                    Text(verbatim: [v.label, v.verdictPill?.0].compactMap { $0 }.joined(separator: " · ")).font(.note)
                        .foregroundStyle(v.passed ? Color.dim : .you)
                }
                if !v.summary.isEmpty { Text(MD.inline(v.summary)).selectable().fixedSize(horizontal: false, vertical: true) }
                CheckLines(lines: v.checks)
                ForEach(v.evidence.indices, id: \.self) { i in
                    Text(MD.inline(v.evidence[i])).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true)
                }
                RiskList(risks: v.risks)
            }
        }
    }
}

/// Risks, one per line with a warning mark; the mark is decoration, the text carries the meaning.
struct RiskList: View {
    let risks: [String]

    var body: some View {
        ForEach(risks.indices, id: \.self) { i in
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "exclamationmark.triangle").font(.system(size: 11)).foregroundStyle(Color.you).frame(width: 14).accessibilityHidden(true)
                Text(MD.inline(risks[i])).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// One subtask's acceptance in the panel: its title and numbers on a line, everything recorded about
/// it once opened. One that needs a look starts open.
package struct AcceptanceRow: View {
    let run: RecordModel
    let st: Served.Record
    let task: SubtaskState

    package init(run: RecordModel, st: Served.Record, task: SubtaskState) {
        self.run = run
        self.st = st
        self.task = task
    }

    package var body: some View {
        // What the delivery under review recorded; before one, how it stands now.
        let record = st.delivery?.subtasks.first { $0.subtask == task.id }
        let now = st.evidence[task.id] ?? SubtaskEvidence()
        // The person's switch wins for this opening of the run; otherwise the row's own default.
        let open = run.subtaskOpen[task.id] ?? record?.needsAttention ?? false
        let metrics = record?.metrics ?? (now.criteria > 0 ? L.text("\(now.criteria) 条 · 通过 \(now.passed) 条") : task.accept.isEmpty ? "" : L.text("\(task.accept.count) 条"))
        VStack(alignment: .leading, spacing: 8) {
            FoldLine(open: open) { run.subtaskOpen[task.id] = !open } label: {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 8) {
                        SubtaskId(task.id)
                        Text(task.title).font(.text).foregroundStyle(Color.ink).lineLimit(open ? nil : 1).multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                    }
                    HStack(spacing: 8) {
                        Text(verbatim: metrics)
                        if let record {
                            StrengthBar(strength: record.strength)
                            Text(verbatim: record.markers.joined(separator: " · ")).foregroundStyle(Color.you)
                        }
                    }
                    .lineLimit(1)
                }
            }
            .accessibilityLabel(record?.voice(open: open) ?? "\(task.id) \(task.title) \(metrics)")
            if open {
                Group {
                    if let record { EvidenceBody(record) } else { EvidenceBody(now, of: task) }
                }
                .padding(.leading, 17).padding(.bottom, 6)
            }
        }
        .padding(.vertical, 9)
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
    }
}

/// How a subtask's checks were verified, as one bar: run (tests, commands), read (inspection), only
/// said (reasoning, unverified, none). It repeats the method counts beside it; the help and
/// VoiceOver read them as words.
struct StrengthBar: View {
    let strength: EvidenceStrength

    var body: some View {
        if strength.total > 0 {
            let w: CGFloat = 56
            HStack(spacing: 0) {
                Color.accent.frame(width: w * CGFloat(strength.ran) / CGFloat(strength.total))
                Color.faint.frame(width: w * CGFloat(strength.read) / CGFloat(strength.total))
                Color.line2.frame(width: w * CGFloat(strength.said) / CGFloat(strength.total))
            }
            .frame(width: w, height: 4)
            .clipShape(Capsule())
            .help(L.text("证据：\(strength.text)"))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(L.text("证据：\(strength.text)"))
        }
    }
}
