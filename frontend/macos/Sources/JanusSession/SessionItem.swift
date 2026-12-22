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
        case .divider(let text, let sub, let git, let images)?:
            divider(text)
            if let sub { Text(verbatim: sub).font(.fine).foregroundStyle(.secondary).selectable() }
            if let git { Text(verbatim: git).font(.fine).foregroundStyle(.secondary).selectable() }
            StoredImages(run: run, paths: images, size: 56)
        case .attempt(let title, let git, let promptLabel)?:
            VStack(alignment: .leading, spacing: 4) {
                Divider()
                Text(verbatim: title).font(.fine.weight(.semibold)).foregroundStyle(.secondary)
                if let git { Text(verbatim: git).font(.fine).foregroundStyle(.secondary).selectable() }
                DisclosureGroup(promptLabel) { CodeBlock(text: d["prompt"].str, maxHeight: 360) }.font(.fine)
            }
        case .note(let text, let tone)?:
            note(text, tone)
        case .prompt(let label, let hint)?:
            // One line in the flow, as the rest of Janus's own notes: what it sent, a click from its text.
            DisclosureGroup {
                CodeBlock(text: d["prompt"].str, maxHeight: 360).padding(.top, 4)
            } label: {
                HStack(spacing: 6) {
                    Text(verbatim: "→ \(label)").font(.note.weight(.medium)).foregroundStyle(.secondary)
                    Text(verbatim: hint).font(.fine).foregroundStyle(.secondary).lineLimit(1)
                }
                .help(hint)
            }
        case .bubbles(let items)?:
            ForEach(Array(items.enumerated()), id: \.offset) { _, b in userBubble(b) }
        // One line in the conversation; each criterion is a click away (and on the subtask page).
        case .result(let title, let pills, let evidence, let risks)?:
            DisclosureGroup {
                VStack(alignment: .leading, spacing: 6) {
                    // The method is shown as text here too; the conversation only shows it, the subtask
                    // page groups it and the delivery repeats it per subtask.
                    CheckLines(lines: st.checks[e.seq] ?? [], dense: true)
                    if let evidence { Text(verbatim: evidence).font(.fine).foregroundStyle(.secondary) }
                    if let risks { Text(verbatim: risks).font(.fine).foregroundStyle(Color.you) }
                }
                .padding(.top, 4)
            } label: {
                HStack(spacing: 6) {
                    Text(verbatim: title).font(.note.weight(.semibold)).lineLimit(2)
                    ForEach(Array(pills.enumerated()), id: \.offset) { _, p in Pill(p.0, p.1) }
                }
            }
            .padding(8)
            .background(Color.add.opacity(0.07), in: RoundedRectangle(cornerRadius: Radius.control))
        // A request still waiting is answered right here, with the same card as the inbox.
        case .request(_, let open, let text, let tone, let docked)?:
            if open, let card = st.cards.first(where: { $0.seq == e.seq }) {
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
        }
    }

    private func divider(_ t: String) -> some View {
        HStack { VStack { Divider() }; Text(t).font(.fine).foregroundStyle(.secondary).lineLimit(1); VStack { Divider() } }
    }

    private func note(_ t: String, _ tone: Tone?) -> some View {
        Text(t).font(.note).foregroundStyle(tone?.color ?? .secondary).selectable()
            .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
    }

    private func userBubble(_ b: ServedLine.Bubble) -> some View {
        HStack {
            Spacer(minLength: 60)
            VStack(alignment: .trailing, spacing: 4) {
                if b.insert { Text("↪ " + b.via).font(.fine.weight(.semibold)).foregroundStyle(Color.ink) }
                StoredImages(run: run, paths: b.images)
                if !b.text.isEmpty { Text(b.text).selectable() }
                if !b.insert && !b.via.isEmpty { Text(b.via).font(.fine).foregroundStyle(.secondary) }
            }
            .padding(10)
            .background(b.insert ? Color.ink.opacity(0.06) : Color.ink.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.pane))
            .overlay(RoundedRectangle(cornerRadius: Radius.pane).strokeBorder(b.insert ? Color.ink.opacity(0.4) : .clear, style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
        }
    }
}

/// One row per tool call, readable at a glance as the server words it, with the full input and
/// output a click away. A running call shows its newest frame (`RecordModel.preview`); a failed one
/// sits in a card outlined in red.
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
        guard case .tool(let t)? = st.lines[e.seq] else { return AnyView(EmptyView()) }
        if t.state == .failed {
            return AnyView(Card(padding: 8, spacing: 4, tint: Color.del) { rows(t) }.frame(maxWidth: SessionRhythm.reading, alignment: .leading))
        }
        return AnyView(VStack(alignment: .leading, spacing: 4) { rows(t) })
    }

    @ViewBuilder private func rows(_ t: ServedLine.Tool) -> some View {
        let d = e.data
        let live = Self.live(run, t, e)
        let input = live.map { $0.input.isEmpty ? $0.title : $0.input } ?? (d["input"].truthy ? d["input"].str : e.text)
        let (verb, what, mono) = live.map { ($0.verb, $0.what, $0.mono) } ?? (t.verb, t.what, t.mono)
        let failed = t.state == .failed
        // The whole input and output only once opened: a call's output runs to many kilobytes,
        // and working it out for every call on every update of a busy run is the page's cost.
        DisclosureGroup {
            ToolDetail(st: st, e: e, board: t.board, input: live == nil ? nil : input, output: live?.output, cut: t.cut, files: t.open)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    if !t.icon.isEmpty {
                        Image(systemName: t.icon).font(.fine).foregroundStyle(failed ? Color.del : .secondary).frame(width: 14)
                    }
                    if t.board {
                        Text(t.tag).font(.mono(12)).chip()
                        Text(t.what).font(.note).lineLimit(1).truncationMode(.tail)
                    } else if t.state.running {
                        Shimmer(text: Self.words(run, t, e))
                    } else {
                        if !verb.isEmpty { Text(verb).font(.note).foregroundStyle(failed ? Color.del : .secondary) }
                        Text(verbatim: what).font(mono ? .mono : .note)
                            .foregroundStyle(failed ? Color.del : .primary).lineLimit(1).truncationMode(.tail)
                    }
                    // Waiting for the person to approve it says so, not that its result is on the way.
                    if !t.asks.isEmpty { Pill(t.asks, .amber) } else if let badge = t.badge { Pill(badge.text, badge.tone) }
                    if !t.files.isEmpty { Text(verbatim: t.files).font(.fine).foregroundStyle(.secondary) }
                    if !t.took.isEmpty { Text(verbatim: t.took).font(.fine).foregroundStyle(.secondary) }
                }
                .help(input)
                if !t.about.isEmpty { Text(verbatim: t.about).font(.fine).foregroundStyle(.secondary).lineLimit(1) }
                if !t.summary.isEmpty { Text(t.summary).font(.fine).foregroundStyle(failed ? Color.del : .secondary).lineLimit(1) }
            }
        }
        // A running command's output so far: its last lines, as its own terminal ends.
        if t.state.running, case let output = L.inTeam(live?.output ?? d["output"].str, st.run.workdir), !output.isEmpty {
            let (tail, cut) = Self.tail(output)
            VStack(alignment: .leading, spacing: 2) {
                if cut { Text(L.text("更早的输出没有显示")).font(.fine).foregroundStyle(.secondary) }
                Text(verbatim: tail).font(.mono(12)).foregroundStyle(.secondary).lineLimit(16)
            }
            .padding(8)
            .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
            .background(Color.up2, in: RoundedRectangle(cornerRadius: Radius.control))
            .selectable()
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
        ForEach(cut, id: \.self) { Text(verbatim: $0).font(.fine).foregroundStyle(.secondary) }
        if !files.isEmpty {
            FlowLayout(spacing: 8) {
                ForEach(Array(files.enumerated()), id: \.offset) { _, f in
                    Button(f.line.map { "\(f.name):\($0)" } ?? f.name) { openURL(URL(fileURLWithPath: f.path)) }
                        .buttonStyle(.link).font(.fine.monospaced()).help(L.tilde(f.path))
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
                Image(systemName: "person.crop.rectangle.stack").foregroundStyle(.secondary)
                Text(verbatim: card.title).font(.note.weight(.semibold))
                if !card.status.isEmpty {
                    Text(verbatim: card.status).font(.fine).foregroundStyle(card.state == .created ? Color.add : .secondary)
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                ForEach(card.employees) { proposed in
                    Button { Task { await run.store.openProposal(run, card.proposal, edit: proposed.n) } } label: { employee(proposed, open: open) }
                        .buttonStyle(.plain)
                        .hoverable()
                        .disabled(!open)
                        .help(open ? L.text("点开修改 \(proposed.name)") : "")
                }
            }
            if open {
                HStack(spacing: 10) {
                    Spacer()
                    Button(L.text("不用了")) { Task { await run.store.declineProposal(run, proposal: card.proposal) } }
                    Button(card.employees.contains(where: \.change) ? L.text("查看并保存…") : L.text("查看并创建…")) {
                        Task { await run.store.openProposal(run, card.proposal) }
                    }
                    .buttonStyle(.primary)
                }
            } else if !(card.created + card.updated).isEmpty {
                HStack(spacing: 10) {
                    Text(L.text("在设置里打开")).font(.fine).foregroundStyle(.secondary)
                    ForEach(card.created + card.updated, id: \.id) { employee in
                        Button(employee.name) { Task { await run.store.editEmployee(id: employee.id) } }
                            .buttonStyle(.link).font(.fine)
                    }
                }
            }
        }
        .padding(12)
        .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
        .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(open ? Color.ink.opacity(0.35) : Color.line))
    }

    private func employee(_ proposed: ProposalLine.Employee, open: Bool) -> some View {
        HStack(spacing: 10) {
            Face(proposed.person, size: 24)
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text(verbatim: proposed.name).fontWeight(.medium)
                    if proposed.lead { Pill(L.text("负责人"), .violet) }
                    if proposed.change { Pill(L.text("修改已有"), .green) }
                }
                if !proposed.duty.isEmpty { Text(verbatim: proposed.duty).font(.fine).foregroundStyle(.secondary).lineLimit(1) }
            }
            Spacer(minLength: 8)
            if open { Image(systemName: "pencil").font(.fine).foregroundStyle(.tertiary) }
        }
        .padding(.vertical, 4)
        .padding(.horizontal, 6)
        .contentShape(Rectangle())
        .opacity(open ? 1 : 0.7)
    }
}
