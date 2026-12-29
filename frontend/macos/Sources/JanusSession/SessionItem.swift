import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// One row of a conversation: a message, a note from Janus, a request or a tool call, as the
/// server words it (`Served.Record.lines`).
struct SessionItem: View {
    let run: RecordModel
    let st: Served.Record
    let e: Event
    /// Further pieces of the same agent message, streamed after `e`.
    var more: [Event] = []
    /// A waiting request is answered above the composer: here it is one line.
    var docked = false

    var body: some View {
        let d = e.data
        switch st.lines[e.seq] {
        case nil:
            if e.type == .memberMessage { TextRow(events: [e] + more, reply: true) }
        // A task opens with what the person asked for, as they said it; anything else that opens a
        // conversation is a line across it.
        case .divider(let text, let sub, let git, let images)?:
            if e.type == .runCreated, st.run.kind == .goal {
                Asked(run: run, st: st, text: st.run.goal, images: images, by: st.page.from?.by)
                    .help([text, sub, git].compactMap { $0 }.joined(separator: "\n"))
            } else {
                VStack(spacing: 4) {
                    Divide(text: text)
                    ForEach([sub, git].compactMap { $0 }, id: \.self) { quiet($0).multilineTextAlignment(.center) }
                    StoredImages(run: run, paths: images, size: 56)
                }
                .frame(maxWidth: .infinity)
            }
        case .attempt(let title, let git, let promptLabel)?:
            VStack(alignment: .leading, spacing: 6) {
                Divide(text: title)
                if let git { quiet(git) }
                Fold(promptLabel) { CodeBlock(text: d["prompt"].str, maxHeight: 360) }
            }
        case .note(let text, let tone)?:
            note(text, tone)
        case .prompt(let label, let hint)?:
            // One line in the flow, as the rest of Janus's own notes: what it sent, a click from its text.
            Fold {
                CodeBlock(text: d["prompt"].str, maxHeight: 360)
            } label: {
                Text(verbatim: "\(label) · \(hint)").lineLimit(1)
            }
            .help(hint)
        case .bubbles(let items)?:
            VStack(alignment: .trailing, spacing: 8) {
                ForEach(Array(items.enumerated()), id: \.offset) { _, b in Asked(run: run, st: st, text: b.text, images: b.images, via: b.via, by: b.by) }
            }
        // What was handed in, folded to a line; what it says is missing is said beside it.
        case .result(let title, let unresolved)?:
            VStack(alignment: .leading, spacing: 6) {
                Fold { MarkdownText(text: d["summary"].str) } label: { Text(verbatim: title).lineLimit(2).multilineTextAlignment(.leading) }
                ForEach(Array(unresolved.enumerated()), id: \.offset) { _, u in note(u, nil) }
            }
        // A request still waiting is answered right here, with the same card as the inbox.
        case .request(_, let open, let text, let tone, let docked)?:
            if open, let card = st.cards.first(where: { $0.seq == e.seq && $0.of == nil }) {
                if self.docked { note(docked, .amber) } else { RequestCard(run: run, st: st, card: card) }
            } else {
                note(text, tone)
            }
        case .tool?:
            ToolRow(run: run, st: st, e: e)
        case .thought(let label)?:
            ThoughtLine(text: d["text"].str, label: label)
        case .proposal(let p)?:
            ProposalCard(run: run, card: p)
        case .artifact(let a)?:
            ArtifactCard(run: run, card: a)
        case .dispatched(let id)?:
            if let item = st.page.dispatched?.item(id) { DispatchedCard(run: run, item: item) }
        case .handedBack(let back)?:
            HandedBackRow(run: run, st: st, back: back)
        }
    }

    /// Something that happened, in a line: louder only when it went wrong.
    private func note(_ t: String, _ tone: Tone?) -> some View {
        Text(t).font(.note).foregroundStyle(tone == .red ? Color.you : Color.faint).selectable()
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func quiet(_ t: String) -> some View {
        Text(verbatim: t).font(.fine).foregroundStyle(Color.faint).selectable().fixedSize(horizontal: false, vertical: true)
    }
}

/// One row per tool call, readable at a glance as the server words it, with the full input and
/// output a click away. A running call shows its newest frame (`RecordModel.preview`); one that
/// failed says so in the color of what went wrong.
struct ToolRow: View {
    let run: RecordModel
    let st: Served.Record
    let e: Event

    /// A call still running shows its newest frame: a title the agent filled in later, its output so far.
    static func live(_ run: RecordModel, _ t: ServedLine.Tool, _ e: Event) -> LivePreview.Tool? {
        t.preview.isEmpty ? nil : run.preview[t.preview]?.tools[e.data["callId"].str]
    }

    /// The call in a few words, as its newest frame or its record has it: `正在运行 git log`; a
    /// board call by what it did.
    static func words(_ run: RecordModel, _ t: ServedLine.Tool, _ e: Event) -> String {
        if t.board { return t.what }
        let (verb, what) = live(run, t, e).map { ($0.verb, $0.what) } ?? (t.verb, t.what)
        return [verb, what].filter { !$0.isEmpty }.joined(separator: " ")
    }

    var body: some View {
        if case .tool(let t)? = st.lines[e.seq] { row(t) }
    }

    @ViewBuilder private func row(_ t: ServedLine.Tool) -> some View {
        let d = e.data
        let live = Self.live(run, t, e)
        let input = live.map { $0.input.isEmpty ? $0.title : $0.input } ?? (d["input"].truthy ? d["input"].str : e.text)
        let (verb, what, mono) = live.map { ($0.verb, $0.what, $0.mono) } ?? (t.verb, t.what, t.mono)
        let failed = t.state == .failed
        VStack(alignment: .leading, spacing: 4) {
            // The whole input and output only once opened: a call's output runs to many kilobytes,
            // and working it out for every call on every update of a busy run is the page's cost.
            Fold {
                ToolDetail(st: st, e: e, board: t.board, input: live == nil ? nil : input, output: live?.output, cut: t.cut, files: t.open)
            } label: {
                HStack(spacing: 6) {
                    if t.board {
                        Text(t.what).truncationMode(.tail)
                    } else if t.state.running {
                        Shimmer(text: Self.words(run, t, e))
                    } else {
                        if !verb.isEmpty { Text(verb).fixedSize() }
                        Text(verbatim: what).font(mono ? .mono : .note).foregroundStyle(failed ? Color.you : Color.dim).truncationMode(.tail)
                    }
                    // Waiting for the person to approve it says so, not that its result is on the way.
                    if !t.asks.isEmpty {
                        Text(t.asks).foregroundStyle(Color.you).fixedSize()
                    } else if let badge = t.badge {
                        Text(badge.text).foregroundStyle(badge.tone == .red ? Color.you : Color.faint).fixedSize()
                    }
                    let more = [t.files, t.took, t.about, t.summary].filter { !$0.isEmpty }.joined(separator: " · ")
                    if !more.isEmpty { Text(verbatim: more).truncationMode(.tail).layoutPriority(-1) }
                }
                .foregroundStyle(failed ? Color.you : Color.faint)
                .lineLimit(1)
                .help(input)
            }
            // A running command's output so far: its last lines, as its own terminal ends.
            if t.state.running, case let output = L.inTeam(live?.output ?? d["output"].str, st.run.workdir), !output.isEmpty {
                let (tail, cut) = Self.tail(output)
                VStack(alignment: .leading, spacing: 2) {
                    if cut { Text(L.text("更早的输出没有显示")).font(.fine).foregroundStyle(Color.faint) }
                    Text(verbatim: tail).font(.mono).foregroundStyle(Color.dim).lineLimit(16)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
                .padding(.leading, 17)
                .selectable()
            }
        }
    }

    /// The last `lines` lines of a tool's output, and whether earlier ones were left out.
    static func tail(_ output: String, lines: Int = 16) -> (String, Bool) {
        let all = output.components(separatedBy: "\n")
        guard all.count > lines else { return (output, false) }
        return (all.suffix(lines).joined(separator: "\n"), true)
    }
}

/// An opened tool call: its whole input (a board call's arguments as JSON), its whole output as
/// far as it is kept, what was left out, and the changes it made.
struct ToolDetail: View {
    let st: Served.Record
    let e: Event
    let board: Bool
    /// The running call's input and output so far; the record's own otherwise.
    let input: String?
    let output: String?
    /// What the record left out, as the server words it.
    let cut: [String]
    /// The files the call named, each opened in Janus or the app it belongs to (`DocLinks`).
    let files: [ServedLine.CallFile]
    @Environment(\.openURL) private var openURL

    var body: some View {
        let d = e.data
        let output = L.inTeam(output ?? d["full"]["output"].string ?? d["output"].str, st.run.workdir)
        let whole = board ? d["args"].or(d["input"]).pretty() : input ?? d["full"]["input"].string ?? (d["input"].truthy ? d["input"].str : e.text)
        CodeBlock(text: whole + (output.isEmpty ? "" : "\n\n→ \(output)"), maxHeight: 300)
        ForEach(cut, id: \.self) { Text(verbatim: $0).font(.fine).foregroundStyle(Color.faint) }
        if !files.isEmpty {
            FlowLayout(spacing: 8) {
                ForEach(Array(files.enumerated()), id: \.offset) { _, f in
                    Button(f.line.map { "\(f.name):\($0)" } ?? f.name) { openURL(URL(fileURLWithPath: f.path)) }
                        .buttonStyle(.textLink).font(.mono).help(L.tilde(f.path))
                }
            }
        }
        ForEach(Array((st.diffs[e.seq] ?? []).enumerated()), id: \.offset) { _, x in
            InlineDiff(path: L.tilde(x.path), lines: x.lines)
        }
    }
}

/// The digital employees a chat proposed, as a card in the conversation where they were proposed
/// (`Line::Proposal`): each one a click from being changed in the sheet, a change to a saved one
/// marked, and the buttons to save or decline them while the person has not acted; afterwards what
/// became of them, those created or changed a click from their editor.
struct ProposalCard: View {
    let run: RecordModel
    let card: ProposalLine

    var body: some View {
        let open = card.state == .open
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text(verbatim: card.title).font(.strong)
                if !card.status.isEmpty { Text(verbatim: card.status).font(.note).foregroundStyle(Color.faint) }
            }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(card.employees) { proposed in
                    Button { Task { await run.store.openProposal(run, card.proposal, edit: proposed.n) } } label: { employee(proposed, open: open) }
                        .buttonStyle(.plain)
                        .hoverable(0)
                        .disabled(!open)
                        .help(open ? L.text("点开修改 \(proposed.name)") : "")
                }
            }
            if open {
                HStack(spacing: 8) {
                    Button(card.employees.contains(where: \.change) ? L.text("查看并保存…") : L.text("查看并创建…")) {
                        Task { await run.store.openProposal(run, card.proposal) }
                    }
                    .buttonStyle(.primary)
                    Button(L.text("不用了")) { Task { await run.store.declineProposal(run, proposal: card.proposal) } }.buttonStyle(.line)
                }
            } else if !(card.created + card.updated).isEmpty {
                HStack(spacing: 10) {
                    Text(L.text("在设置里打开")).foregroundStyle(Color.faint)
                    ForEach(card.created + card.updated, id: \.id) { employee in
                        Button(employee.name) { Task { await run.store.editEmployee(id: employee.id) } }.buttonStyle(.textLink)
                    }
                }
                .font(.note)
                // They were missing from what was about to start: on with that, with them in it.
                if !card.created.isEmpty, let start = run.store.startsWork, start.recruits(run.id) {
                    Button(L.text("加进刚才的队伍，接着开始")) { start.join(card.created.map(\.id)) }.buttonStyle(.primary)
                }
            }
        }
        .slab(waits: open)
    }

    private func employee(_ proposed: ProposalLine.Employee, open: Bool) -> some View {
        HStack(spacing: 10) {
            Face(proposed.person, size: 24)
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text(verbatim: proposed.name)
                    if proposed.lead { Tag(L.text("负责人")) }
                    if proposed.change { Tag(L.text("修改已有")) }
                }
                if !proposed.duty.isEmpty { Text(verbatim: proposed.duty).font(.note).foregroundStyle(Color.faint).lineLimit(1) }
            }
            Spacer(minLength: 8)
            if open { Image(systemName: "pencil").font(.icon(.small)).foregroundStyle(Color.faint).accessibilityHidden(true) }
        }
        .padding(.vertical, 8)
        .contentShape(Rectangle())
        .overlay(alignment: .top) { Color.line.frame(height: 1) }
        .opacity(open ? 1 : 0.7)
    }
}
