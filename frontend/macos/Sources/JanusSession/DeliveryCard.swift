import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

// The delivery in the conversation, reviewed one round at a time. While nothing goes on after
// it the card is the whole review: the lead's conclusion, what the round made, how much is not
// resolved and what the person has to decide, then where the result is. What the person wants of it
// they say in the conversation below. At any other stage it folds to one line that says who it waits
// on now.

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
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.box))
            .tourSpot(.delivery, run.store.tourStage)
        }
    }
}

/// The delivery folded to one line, at every stage but the two it is shown in full at.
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

/// The review of one delivery, from the conclusion down.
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
            conclusion
            result
            unresolved
            decisions
            merge
            if let note = st.review?.critiqueNote, !note.isEmpty { Text(verbatim: note).font(.note).foregroundStyle(Color.faint).selectable() }
            // The lead's whole report, folded.
            if !d.headline.isEmpty && !d.summary.isEmpty { Fold(L.text("负责人的完整报告")) { MarkdownText(text: d.summary) } }
            if !d.d["sharedContextSuggestions"].strings.isEmpty { SharedContextSuggestions(run: run, lines: d.d["sharedContextSuggestions"].strings) }
            keep
        }
    }

    /// The lead's conclusion; a lead that wrote none has its report here instead, previewed.
    @ViewBuilder private var conclusion: some View {
        if !d.headline.isEmpty {
            MarkdownLine(d.headline).font(.section).selectable().readingLines()
        } else if !d.summary.isEmpty {
            let long = d.summary.count > 360
            if long && !run.reportOpen {
                MarkdownLine(d.summary).lineLimit(8).selectable().readingLines()
            } else {
                MarkdownText(text: d.summary)
            }
            if long { WholeToggle(open: run.reportOpen) { run.reportOpen.toggle() } }
        }
    }

    /// What the round made: the pages the lead published, as their cards in the conversation, and the
    /// files changed.
    @ViewBuilder private var result: some View {
        let page = st.page
        if !page.reports.isEmpty || !page.changedFiles.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                PartTitle(page.headings.result)
                ForEach(page.reports, id: \.artifact) { ArtifactCard(run: run, card: $0, place: .delivery) }
                if !page.changedFiles.isEmpty {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(verbatim: page.changedFiles).selectable().fixedSize(horizontal: false, vertical: true)
                        Button(L.text("看改动")) { run.showChanges() }.buttonStyle(.textLink).help(d.changed.joined(separator: "\n"))
                    }
                }
            }
        }
    }

    /// Where the result is, and whose words it was merged by. One on no branch stands apart in the colour
    /// of what waits for the person: that it is not, why, and last what they can do.
    @ViewBuilder private var merge: some View {
        if let review = st.review, !review.mergeNote.isEmpty {
            let waits = review.mergeWaits
            VStack(alignment: .leading, spacing: 3) {
                ForEach(review.mergeNote.indices, id: \.self) { i in
                    let last = i == review.mergeNote.count - 1
                    Text(verbatim: review.mergeNote[i])
                        .font(waits && i == 0 ? .strong : .text)
                        .foregroundStyle(waits && i == 0 ? Color.you : waits && !last ? .ink : .dim)
                }
                if !review.asked.isEmpty { Text(verbatim: review.asked).font(.note).foregroundStyle(Color.dim) }
            }
            .selectable().fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, waits ? 14 : 0).padding(.vertical, waits ? 10 : 0)
            .frame(maxWidth: waits ? .infinity : nil, alignment: .leading)
            .background(waits ? Color.youGround : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
        }
    }

    /// How much is not resolved, and the page Janus lists it on, where the person answers each.
    @ViewBuilder private var unresolved: some View {
        if let left = st.review?.unresolved, !left.isEmpty {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: left).foregroundStyle(st.review?.tone.needsPerson == true ? Color.you : .dim).selectable().fixedSize(horizontal: false, vertical: true)
                if let page = st.page.issuesPage { ArtifactCard(run: run, card: page, place: .delivery) }
            }
        }
    }

    /// What only the person can decide: the lead's questions left with the delivery, on their cards.
    @ViewBuilder private var decisions: some View {
        let open = st.cards.filter(st.deliveryAsks)
        if !open.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                PartTitle(st.page.headings.decisions)
                ForEach(open, id: \.key) { RequestCard(run: run, st: st, card: $0) }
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

/// Something written, by its name and where it is; a click opens it.
struct DocRow: View {
    let name: String
    let detail: String
    var symbol = "doc.text"
    let open: () -> Void

    var body: some View {
        Line(action: open) {
            Image(systemName: symbol).font(.icon(.regular)).foregroundStyle(Color.dim).frame(width: 18).accessibilityHidden(true)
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
                Text(L.text("这个项目已经不在了")).font(.note).foregroundStyle(Color.faint)
            }
        }
    }
}
