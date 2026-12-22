import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// The delivery in the run's group, reviewed one round at a time. While it waits for the person the
// card is the whole review: the lead's conclusion (the report it published, when that is all there is), what needs looking at, what changed, the action,
// then the subtasks and the rest folded. At any other stage it folds to one line that says who it
// waits on now (docs/architecture/20261206-macos_run_page.md#review).

struct DeliveryCard: View {
    let run: RecordModel
    let st: Served.Record
    /// The content width; under 838 the acceptance rows wrap their numbers (W1 F9).
    var width: CGFloat

    var body: some View {
        if let r = st.latestDelivery, let review = st.review {
            let d = Delivery(r)
            let stage = review.stage
            if review.full {
                Card(padding: 18, tint: review.tone.color) {
                    ReviewBody(run: run, st: st, d: d, width: width)
                }
            } else {
                Card(padding: 14) {
                    ReviewLine(run: run, st: st, d: d, stage: stage)
                    if run.reviewOpen { Divider(); ReviewBody(run: run, st: st, d: d, width: width) }
                }
            }
        }
    }
}

/// The delivery folded to one line, at every stage but the two that wait for the person's review.
struct ReviewLine: View {
    let run: RecordModel
    let st: Served.Record
    let d: Delivery
    let stage: ReviewStage

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                RoundTag(n: d.n)
                Text(text).font(.callout).foregroundStyle(st.review?.tone == .amber ? Tone.amber.color : Color.primary)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 8)
                Button(run.reviewOpen ? L.text("收起") : L.text("看这次交付")) { run.reviewOpen.toggle() }.buttonStyle(.link)
            }
            if stage == .held && run.canAct {
                HStack(spacing: 8) {
                    Button(L.text("让它接着做")) { Task { await run.act(.handBack(.member("lead"))) } }
                        .buttonStyle(.primary)
                        .help(L.text("交还负责人，它接着做你交代的事"))
                    Button(L.text("按现在的样子交付")) { Task { await run.act(.finish(.member("lead"))) } }
                        .help(L.text("这一轮做到哪里就交付到哪里，交付时合并"))
                }
            }
        }
    }

    /// Who it waits on now, as the server words the stage.
    private var text: String { st.page.reviewLine ?? "" }
}

/// 「第 2 次交付」, shown once there has been more than one.
struct RoundTag: View {
    let n: Int
    var body: some View {
        Text(verbatim: L.text("第 \(n) 次交付")).font(.caption.weight(.medium))
            .chip()
            .fixedSize()
    }
}

/// The review of one delivery, from the conclusion down; the actions only while it waits for the
/// person.
struct ReviewBody: View {
    let run: RecordModel
    let st: Served.Record
    let d: Delivery
    var width: CGFloat

    var body: some View {
        let evidence = st.delivery ?? DeliveryEvidence()
        let acceptance = evidence.subtasks
        let signals = st.review?.signals ?? []
        VStack(alignment: .leading, spacing: 14) {
            header
            requests
            // A round that delivered a report and nothing else has it as the result: it stands where
            // the conclusion would, and what has nothing to say is left out. Beside other work a page
            // may be anything (a prototype, a collaborator's page), so the conclusion stays above it.
            if st.page.showsConclusion { conclusion }
            reports
            if !st.page.reportOnly { facts(evidence) }
            if !(st.page.reportOnly && signals.isEmpty) { attention(signals) }
            if !st.page.reportOnly { changes }
            if run.offersReview(st.review) { actions }
            if !acceptance.isEmpty { subtasks(acceptance) }
            folds
            if !d.d["sharedContextSuggestions"].strings.isEmpty { SharedContextSuggestions(run: run, lines: d.d["sharedContextSuggestions"].strings) }
            Button(L.text("在审计日志中逐条核对")) { run.show(.audit) }.buttonStyle(.link)
        }
    }

    /// The round and the event; the stage itself is the run card's status, right above.
    private var header: some View {
        HStack(spacing: 8) {
            if st.deliveries.count > 1 { RoundTag(n: d.n) }
            SeqButton(seq: d.served.seq, run: run)
            Spacer()
        }
    }

    /// What the person asked for this round, quoted: the delivery answers it.
    @ViewBuilder private var requests: some View {
        let asked = st.review?.requests ?? []
        if !asked.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(L.text("你在交付后的要求")).font(.caption).foregroundStyle(.secondary)
                ForEach(asked, id: \.seq) { m in
                    Text(m.text).font(.callout).lineLimit(4).selectable().fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.leading, 10)
            .overlay(alignment: .leading) { Rectangle().fill(Color.accent).frame(width: 3) }
        }
    }

    /// The lead's conclusion; a lead that wrote none has its report here instead, previewed.
    @ViewBuilder private var conclusion: some View {
        if !d.headline.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Tag(text: L.text("负责人"))
                Text(MD.inline(d.headline)).font(.title3).selectable().fixedSize(horizontal: false, vertical: true)
            }
        } else if !d.summary.isEmpty {
            let long = d.summary.count > 360
            if long && !run.reportOpen {
                Text(MD.inline(d.summary)).lineLimit(8).selectable()
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button(L.text("展开全文")) { run.reportOpen.toggle() }.buttonStyle(.link)
            } else {
                MarkdownText(text: d.summary)
                if long { Button(L.text("收起")) { run.reportOpen.toggle() }.buttonStyle(.link) }
            }
        }
    }

    /// The pages the lead published this round as Artifacts, each opening in the browser.
    // @project-doc docs/domains/20261031-goal_mode.md#delivery_in_goal_mode
    @ViewBuilder private var reports: some View {
        ForEach(st.page.reports, id: \.artifact) { r in
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Tag(text: L.text("报告"))
                Text(verbatim: r.title).font(.title3).selectable().fixedSize(horizontal: false, vertical: true)
                Text(verbatim: "v\(r.version)").font(.caption).foregroundStyle(.secondary)
                Spacer(minLength: 8)
                Button(L.text("打开")) { Task { await run.store.openArtifact(run: run.id, owner: run.owner, artifact: r.artifact, version: r.version) } }
            }
        }
    }

    /// One line of numbers for the round, as the server writes it: subtasks done, criteria met, how
    /// the evidence was got, files changed.
    @ViewBuilder private func facts(_ evidence: DeliveryEvidence) -> some View {
        Text(verbatim: evidence.facts).font(.callout).foregroundStyle(.secondary).selectable()
            .fixedSize(horizontal: false, vertical: true)
    }

    /// What the person should look at before accepting; says so when there is nothing.
    @ViewBuilder private func attention(_ signals: [ReviewSignal]) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(L.text("需要你看的")).font(.callout.weight(.semibold))
                if !signals.isEmpty {
                    Text(verbatim: "\(signals.count)").font(.callout.weight(.semibold))
                        .foregroundStyle(signals.contains { $0.serious } ? Tone.amber.color : Color.secondary)
                }
            }
            if signals.isEmpty {
                Text(L.text("没有。负责人没留下要你决定的事，Janus 也没查出问题。")).font(.callout).foregroundStyle(.secondary)
            }
            ForEach(signals) { s in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(s.source == .lead ? "?" : s.serious ? "⚠" : "·")
                        .foregroundStyle(s.source == .lead ? Color.accent : s.serious ? Tone.amber.color : Color.secondary)
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(MD.inline(s.text)).font(.callout).selectable().fixedSize(horizontal: false, vertical: true)
                        if !s.detail.isEmpty {
                            Text(s.detail).font(.caption).foregroundStyle(.secondary).selectable().fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: 4)
                    Text(s.source == .lead ? L.text("负责人") : "Janus").font(.caption2)
                        .chip(s.source == .lead ? Color.accent : Tone.violet.color)
                        .help(s.source == .lead ? L.text("负责人留给你的问题") : L.text("Janus 从记录里查出来的"))
                    if let t = s.subtask, st.subtasks[t] != nil {
                        Button(L.text("查看")) { run.show(.subtask(t)) }.buttonStyle(.link).font(.caption)
                    }
                }
                .accessibilityElement(children: .combine)
            }
        }
    }

    /// Where the result is, and what changed: the files, the diff to review, the other deliverables.
    @ViewBuilder private var changes: some View {
        let diff = st.page.diff
        let others = st.page.others
        VStack(alignment: .leading, spacing: 6) {
            Text(verbatim: st.page.headings.changes).font(.callout.weight(.semibold))
            if !d.mergeNote.isEmpty {
                Text(d.mergeNote).font(.callout)
                    .foregroundStyle(st.review?.mergeWaits == true ? Tone.amber.color : Color.secondary)
                    .selectable().fixedSize(horizontal: false, vertical: true)
            }
            if !d.changed.isEmpty {
                HStack(spacing: 6) {
                    ForEach(d.changed.prefix(5), id: \.self) { f in
                        Text(f).font(.system(.caption, design: .monospaced)).lineLimit(1).truncationMode(.middle)
                            .chip(text: .primary)
                    }
                    if d.changed.count > 5 { Text(verbatim: L.text("还有 \(d.changed.count - 5) 个")).font(.caption).foregroundStyle(.secondary) }
                    if let diff { Button(L.text("审阅改动")) { DiffWindow.open(run: run, output: diff) }.buttonStyle(.link).font(.caption) }
                }
                .help(d.changed.joined(separator: "\n"))
            }
            ForEach(others.indices, id: \.self) { i in
                let a = others[i]
                HStack(spacing: 6) {
                    Text(a["name"].str).font(.callout.weight(.medium))
                    if a["desc"].truthy { Text(a["desc"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                    Button(L.text("查看")) { DocumentWindow.open(run: run, path: a["path"].str, title: a["name"].str) }.buttonStyle(.link)
                    SeqButton(seq: a["seq"].int, run: run)
                }
            }
        }
    }

    /// Accept, or tell the lead what to change. The accept button says what accepting really does
    /// at this stage (merging, handing a conflict back, putting a held result on the branch), as
    /// the server words it.
    @ViewBuilder private var actions: some View {
        HStack(spacing: 10) {
            if let a = st.review?.accept { accept(a.label, help: a.help) }
            Button(L.text("让负责人改…")) { run.leadFocus += 1 }
                .help(L.text("在下面负责人的对话里写下要改什么；它改完会再交付一次"))
            Spacer()
            Text(L.text("下面是细节，不用看完也能验收")).font(.caption).foregroundStyle(.secondary)
        }
        .padding(.vertical, 6)
    }

    /// The accept button, as the server answers whether accepting can be done now (`allowed`):
    /// the stage comes from the events, the answer from the run the service holds.
    private func accept(_ title: String, help: String) -> some View {
        let ok = st.allowed.ok("accept")
        return Button(title) { Task { await run.act(.accept) } }.buttonStyle(.primary)
            .disabled(!ok).help(ok ? help : st.allowed.why("accept"))
            .tourSpot(.accept, run.store.tourStage)
    }

    private func subtasks(_ acceptance: [DeliveryAcceptance]) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(verbatim: st.page.headings.subtasks).font(.callout.weight(.semibold))
            ForEach(acceptance) { record in DeliverySubtaskView(run: run, record: record, width: width) }
        }
    }

    /// The lead's whole report (its reply, when a report it published stands for it), the other
    /// evidence and the deliveries before this one, folded.
    @ViewBuilder private var folds: some View {
        if !st.page.showsConclusion {
            let reply = [d.headline, d.summary].filter { !$0.isEmpty }.joined(separator: "\n\n")
            if !reply.isEmpty {
                DisclosureGroup(L.text("负责人的回复")) { MarkdownText(text: reply).padding(.top, 4) }
            }
        } else if !d.headline.isEmpty && !d.summary.isEmpty {
            DisclosureGroup(L.text("负责人的完整报告")) { MarkdownText(text: d.summary).padding(.top, 4) }
        }
        if !d.evidence.isEmpty {
            DisclosureGroup(L.text("其他证据 \(d.evidence.count) 条")) {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(d.evidence.indices, id: \.self) { i in
                        HStack(alignment: .firstTextBaseline) { tagged(d.evidence[i]); SeqButton(seq: d.evidence[i]["seq"].int, run: run) }
                    }
                }
                .padding(.top, 4)
            }
        }
        let earlier = st.page.earlier
        if !earlier.isEmpty {
            DisclosureGroup(L.text("之前的交付 \(earlier.count) 次")) {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(earlier, id: \.seq) { e in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            RoundTag(n: e.n)
                            Text(MD.inline(e.line)).font(.callout).lineLimit(2)
                            Spacer(minLength: 4)
                            if e.accepted { Text(L.text("已验收")).font(.caption).foregroundStyle(Tone.green.color) }
                            SeqButton(seq: e.seq, run: run)
                        }
                    }
                }
                .padding(.top, 4)
            }
        }
    }

    /// A piece of evidence, its subtask (the view gives it apart) as a tag.
    private func tagged(_ e: JSON) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            if let subtask = e["subtask"].string { SubtaskTag(id: subtask) }
            Text(MD.inline(e["text"].str)).font(.callout).selectable()
        }
    }
}

/// What the lead suggests keeping in the team's shared context. Nothing is written until the
/// person opens the shared context with the lines added and saves there.
// @project-doc docs/domains/20261031-agents_and_employees.md#team_shared_context
struct SharedContextSuggestions: View {
    let run: RecordModel
    let lines: [String]

    var body: some View {
        Note(text: L.text("负责人建议写入共享资料"), tone: .blue) {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(lines.indices, id: \.self) { i in Text("· \(lines[i])").font(.callout).selectable() }
                Text(L.text("采纳后，这个团队之后的任务都能看到。")).font(.caption).foregroundStyle(.secondary)
            }
        } actions: {
            if let team = run.store.team(run.teamId) {
                Button(L.text("加入共享资料…")) { Task { await run.store.editSharedContext(team.json, adding: lines) } }
                    .disabled(run.isReplaying)
                    .help(L.text("打开共享资料，把这些内容加到末尾，确认后保存"))
            } else {
                Text(L.text("这个团队已经删除")).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}
