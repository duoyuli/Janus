import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// The delivery in the conversation, reviewed one round at a time. While it waits for the person the
// card is the whole review: the lead's conclusion (the report it published, when that is all there
// is), what needs looking at, what changed and where it went, then the action; the evidence of each
// subtask is in the panel. At any other stage it folds to one line that says who it waits on now
// (docs/architecture/20261206-macos_run_page.md#review).

struct DeliveryCard: View {
    let run: RecordModel
    let st: Served.Record

    var body: some View {
        if let r = st.latestDelivery, let review = st.review {
            let d = Delivery(r)
            VStack(alignment: .leading, spacing: 12) {
                if review.full {
                    ReviewBody(run: run, st: st, d: d)
                } else {
                    ReviewLine(run: run, st: st, d: d, stage: review.stage)
                    if run.reviewOpen { ReviewBody(run: run, st: st, d: d) }
                }
            }
            .padding(.horizontal, 18).padding(.vertical, 16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(review.full && review.mergeWaits ? Color.youGround : Color.up, in: RoundedRectangle(cornerRadius: Radius.box))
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
        FoldLine(open: run.reviewOpen) { run.reviewOpen.toggle() } label: {
            Text(verbatim: L.text("第 \(d.n) 次交付")).fixedSize()
            // Who it waits on now, as the server words the stage.
            Text(st.page.reviewLine ?? "").foregroundStyle(st.review?.tone.needsPerson == true ? Color.you : .dim)
                .lineLimit(2).multilineTextAlignment(.leading)
        }
        if stage == .held && run.canAct {
            HStack(spacing: 8) {
                Button(L.text("让它接着做")) { Task { await run.act(.handBack(.member("lead"))) } }
                    .buttonStyle(.primary)
                    .help(L.text("交还负责人，它接着做你交代的事"))
                Button(L.text("按现在的样子交付")) { Task { await run.act(.finish(.member("lead"))) } }
                    .buttonStyle(.line)
                    .help(L.text("这一轮做到哪里就交付到哪里，交付时合并"))
            }
        }
    }
}

/// The review of one delivery, from the conclusion down; the actions only while it waits for the
/// person.
struct ReviewBody: View {
    let run: RecordModel
    let st: Served.Record
    let d: Delivery

    var body: some View {
        let lead = run.who("lead")
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Face(lead.person, size: 20)
                Text(verbatim: st.deliveries.count > 1 ? L.text("\(lead.name) 第 \(d.n) 次交付") : L.text("\(lead.name) 交付")).font(.note).foregroundStyle(Color.dim)
                Spacer(minLength: 8)
                EventTime(run: run, ts: st.event(d.served.seq)?.ts ?? 0, seq: d.served.seq).opacity(st.event(d.served.seq) == nil ? 0 : 1)
            }
            requests
            // A round that delivered a report and nothing else has it as the result: it stands where
            // the conclusion would, and what has nothing to say is left out. Beside other work a page
            // may be anything (a prototype, a collaborator's page), so the conclusion stays above it.
            if st.page.showsConclusion { conclusion }
            if !st.page.reports.isEmpty {
                VStack(spacing: 0) { ForEach(st.page.reports, id: \.artifact) { ReportRow(run: run, report: $0) } }
            }
            attention
            if !st.page.reportOnly { facts }
            others
            if !d.mergeNote.isEmpty {
                Text(d.mergeNote).foregroundStyle(st.review?.mergeWaits == true ? Color.you : .dim)
                    .selectable().fixedSize(horizontal: false, vertical: true)
            }
            if run.offersReview(st.review) { actions }
            folds
            if !d.d["sharedContextSuggestions"].strings.isEmpty { SharedContextSuggestions(run: run, lines: d.d["sharedContextSuggestions"].strings) }
            keep
        }
    }

    /// What the person asked for this round, quoted: the delivery answers it.
    @ViewBuilder private var requests: some View {
        let asked = st.review?.requests ?? []
        if !asked.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(L.text("你在交付后的要求")).font(.note).foregroundStyle(Color.faint)
                ForEach(asked, id: \.seq) { m in
                    Text(m.text).font(.note).foregroundStyle(Color.dim).lineLimit(4).selectable().fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.leading, 12)
            .overlay(alignment: .leading) { Color.line2.frame(width: 2) }
        }
    }

    /// The lead's conclusion; a lead that wrote none has its report here instead, previewed.
    @ViewBuilder private var conclusion: some View {
        if !d.headline.isEmpty {
            Text(MD.inline(d.headline)).font(.section).selectable().fixedSize(horizontal: false, vertical: true)
        } else if !d.summary.isEmpty {
            let long = d.summary.count > 360
            if long && !run.reportOpen {
                Text(MD.inline(d.summary)).lineLimit(8).selectable()
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                MarkdownText(text: d.summary)
            }
            if long { WholeToggle(open: run.reportOpen) { run.reportOpen.toggle() } }
        }
    }

    /// What the person should look at before accepting, each with who says so.
    @ViewBuilder private var attention: some View {
        let signals = st.review?.signals ?? []
        if !signals.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(signals) { s in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(s.source == .lead ? L.text("负责人") : "Janus").font(.fine).foregroundStyle(Color.faint).frame(width: 40, alignment: .leading)
                            .help(s.source == .lead ? L.text("负责人留给你的问题") : L.text("Janus 从记录里查出来的"))
                        VStack(alignment: .leading, spacing: 2) {
                            Text(MD.inline(s.text)).foregroundStyle(s.serious ? Color.you : .ink).selectable().fixedSize(horizontal: false, vertical: true)
                            if !s.detail.isEmpty {
                                Text(s.detail).font(.note).foregroundStyle(Color.dim).selectable().fixedSize(horizontal: false, vertical: true)
                            }
                        }
                        Spacer(minLength: 4)
                        if let t = s.subtask, st.subtasks[t] != nil {
                            Button(L.text("打开 \(t)")) { run.showSubtask(t) }.buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }

    /// One line of numbers for the round, as the server writes it: subtasks done, criteria met, how
    /// the evidence was got, files changed; and the way to each in the panel.
    private var facts: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: (st.delivery ?? DeliveryEvidence()).facts).foregroundStyle(Color.dim).selectable()
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 14) {
                if st.delivery?.subtasks.isEmpty == false { Button(L.text("看每条的依据")) { run.panel = .plan } }
                if !d.changed.isEmpty { Button(L.text("看改动")) { run.panel = .changes }.help(d.changed.joined(separator: "\n")) }
            }
            .buttonStyle(.textLink)
        }
    }

    /// What else the round delivered: files that are no change and no report.
    @ViewBuilder private var others: some View {
        ForEach(st.page.others.indices, id: \.self) { i in
            let a = st.page.others[i]
            DocRow(name: a["name"].str, detail: a["desc"].str) { DocumentWindow.open(run: run, path: a["path"].str, title: a["name"].str) }
        }
    }

    /// Accept, or tell the lead what to change. The accept button says what accepting really does
    /// at this stage (merging, handing a conflict back, putting a held result on the branch), as
    /// the server words it, and whether it can be done now (`allowed`): the stage comes from the
    /// events, the answer from the run the service holds.
    private var actions: some View {
        HStack(spacing: 8) {
            if let a = st.review?.accept {
                let ok = st.allowed.ok("accept")
                Button(a.label) { Task { await run.act(.accept) } }.buttonStyle(.primary)
                    .disabled(!ok).help(ok ? a.help : st.allowed.why("accept"))
                    .tourSpot(.accept, run.store.tourStage)
            }
            if let b = st.review?.newBranch {
                Button(b.label) { Task { await run.act(.served(b.body)) } }.buttonStyle(.line).disabled(b.disabled).help(b.help)
            }
            Button(L.text("还要改")) { run.leadFocus += 1 }.buttonStyle(.line)
                .help(L.text("在下面负责人的对话里写下要改什么；它改完会再交付一次"))
        }
        .padding(.top, 2)
    }

    /// The lead's whole report (its reply, when a report it published stands for it), the other
    /// evidence and the deliveries before this one, folded.
    @ViewBuilder private var folds: some View {
        if !st.page.showsConclusion {
            let reply = [d.headline, d.summary].filter { !$0.isEmpty }.joined(separator: "\n\n")
            if !reply.isEmpty { Fold(L.text("负责人的回复")) { MarkdownText(text: reply) } }
        } else if !d.headline.isEmpty && !d.summary.isEmpty {
            Fold(L.text("负责人的完整报告")) { MarkdownText(text: d.summary) }
        }
        if !d.evidence.isEmpty {
            Fold(L.text("其他证据 \(d.evidence.count) 条")) {
                ForEach(d.evidence.indices, id: \.self) { i in
                    let e = d.evidence[i]
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        if let subtask = e["subtask"].string { SubtaskId(subtask) }
                        Text(MD.inline(e["text"].str)).font(.note).selectable().fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
        let earlier = st.page.earlier
        if !earlier.isEmpty {
            Fold(L.text("之前的交付 \(earlier.count) 次")) {
                ForEach(earlier, id: \.seq) { e in
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(verbatim: L.text("第 \(e.n) 次")).foregroundStyle(Color.faint)
                        Text(MD.inline(e.line)).lineLimit(2)
                        if e.accepted { Text(L.text("已验收")).foregroundStyle(Color.faint) }
                    }
                    .font(.note)
                }
            }
        }
    }

    /// A team put together for this once, now that it proved itself: kept as a preset for the next.
    @ViewBuilder private var keep: some View {
        let store = run.store
        if let crew = run.crewNow, crew.sessions > 1, !run.isReplaying, !store.presets.contains(where: { $0.crew.same(crew) }) {
            HStack(spacing: 6) {
                Text(L.text("这支临时队伍以后还用？")).foregroundStyle(Color.faint)
                Button(L.text("存为预设")) { store.show(.preset(PresetDraft(crew: Crew(lead: crew.lead, seats: crew.seats), from: run.id))) }.buttonStyle(.textLink)
            }
            .font(.note)
        }
    }
}

/// A page someone published as an Artifact, opened in the browser where the person comments on it.
// @project-doc docs/domains/20261031-goal_mode.md#delivery_in_goal_mode
struct ReportRow: View {
    let run: RecordModel
    let report: ServedPage.ReportLink

    var body: some View {
        DocRow(name: report.title, detail: L.text("第 \(report.version) 版，在浏览器里打开"), symbol: "globe") {
            Task { await run.store.openArtifact(run: run.id, owner: run.owner, artifact: report.artifact, version: report.version) }
        }
    }
}

/// Something written, by its name and where it is; a click opens it.
struct DocRow: View {
    let name: String
    let detail: String
    var symbol = "doc.text"
    let open: () -> Void

    var body: some View {
        Line(action: open) {
            Image(systemName: symbol).font(.system(size: 13)).foregroundStyle(Color.dim).frame(width: 18).accessibilityHidden(true)
        } content: {
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: name).lineLimit(1).truncationMode(.middle)
                if !detail.isEmpty { Text(verbatim: detail).font(.note).foregroundStyle(Color.faint).lineLimit(1).truncationMode(.head) }
            }
        }
    }
}

/// What the lead suggests keeping in the project's shared context. Nothing is written until the
/// person opens the shared context with the lines added and saves there.
// @project-doc docs/domains/20261031-agents_and_employees.md#shared_context
struct SharedContextSuggestions: View {
    let run: RecordModel
    let lines: [String]

    var body: some View {
        Note(text: L.text("负责人建议写入共享资料")) {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(lines.indices, id: \.self) { i in Text("· \(lines[i])").font(.note).selectable() }
                Text(L.text("采纳后，之后在这个项目里做事的每个人都能看到。")).font(.note).foregroundStyle(Color.faint)
            }
        } actions: {
            if run.store.project(run.projectId) != nil {
                Button(L.text("加入共享资料…")) { Task { await run.store.editSharedContext(of: run.projectId, adding: lines) } }
                    .disabled(run.isReplaying)
                    .help(L.text("打开共享资料，把这些内容加到末尾，确认后保存"))
            } else {
                Text(L.text("这个项目已经移除")).font(.note).foregroundStyle(Color.faint)
            }
        }
    }
}
