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
    /// The waiting requests answered above the composer, by key: here each is one line.
    var docked: [String] = []

    var body: some View {
        let d = e.data
        switch st.lines[e.seq] {
        case nil:
            if e.type == .memberMessage { TextRow(events: [e] + more, reply: true) }
        // A task opens with what the person asked for, as they said it; anything else that opens a
        // conversation is a line across it.
        case .divider(let text, let sub, let git, let images)?:
            if e.type == .runCreated, st.run.kind == .goal {
                Said(run: run, st: st, text: st.run.goal, images: images, by: st.page.goalBy)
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
                ForEach(Array(items.enumerated()), id: \.offset) { _, b in Said(run: run, st: st, text: b.text, images: b.images, via: b.via, by: b.by) }
            }
        case .act(let act)?:
            ActLine(act: act, doors: run.doors)
        case .asked(let asked)?:
            AskedRow(run: run, st: st, asked: asked, docked: docked)
        case .submitted(let s)?:
            SubmittedCard(submitted: s, who: run.who(e.actor))
        case .found(let f)?:
            FoundCard(found: f, who: run.who(e.actor), doors: run.doors)
        case .merged(let b)?:
            BroughtCard(brought: b, doors: run.doors)
        case .tool?:
            ToolRow(run: run, st: st, e: e)
        case .subagent(let s)?:
            SubagentRow(run: run, line: s)
        case .thought(let label)?:
            ThoughtLine(text: d["text"].str, label: label)
        case .proposal(let p)?:
            ProposalCard(run: run, card: p)
        case .artifact(let a)?:
            ArtifactCard(run: run, card: a)
        case .dispatched(let id)?:
            if let item = st.page.dispatched?.item(id) { DispatchedCard(item: item, doors: run.doors) }
        case .handedBack(let back)?:
            if let asked = back.asked {
                AskedRow(run: run, st: st, asked: asked, person: back.people.first, docked: docked)
            } else {
                HandedBackRow(run: run, st: st, back: back)
            }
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
/// output a click away; one of Janus's own says only what it did. A running call shows its newest frame (`RecordModel.preview`); one that
/// failed says so in the color of what went wrong. Under the line, what it changed or the end of what its command
/// wrote (`ToolOutput`).
package struct ToolRow: View {
    let run: RecordModel
    let st: Served.Record
    let e: Event
    /// The person opened or folded it.
    @Local private var opened: Bool?

    /// A call still running shows its newest frame: a title the agent filled in later, its output so far.
    package static func live(_ run: RecordModel, _ t: ServedLine.Tool, _ e: Event) -> LivePreview.Tool? {
        t.preview.isEmpty ? nil : run.preview[t.preview]?.tools[e.data["callId"].str]
    }

    /// The call in a few words, as its newest frame or its record has it: `正在运行 git log`; a
    /// board call by what it did.
    static func words(_ run: RecordModel, _ t: ServedLine.Tool, _ e: Event) -> String {
        if t.board { return t.what }
        let (verb, what) = live(run, t, e).map { ($0.verb, $0.what) } ?? (t.verb, t.what)
        return [verb, what].filter { !$0.isEmpty }.joined(separator: " ")
    }

    package var body: some View {
        if case .tool(let t)? = st.lines[e.seq] { if t.board { board(t) } else { row(t) } }
    }

    /// One of Janus's own: what it was given and gave back is for the agent.
    private func board(_ t: ServedLine.Tool) -> some View {
        let color = t.state == .failed ? Color.you : Color.faint
        return HStack(spacing: 7) {
            Color.clear.frame(width: 10, height: 1).accessibilityHidden(true)
            if !t.icon.isEmpty { Image(systemName: t.icon).font(.icon(.small)).frame(width: 14).accessibilityHidden(true) }
            if t.state.running { Shimmer(text: t.what) } else { Text(verbatim: t.what).truncationMode(.tail) }
        }
        .font(.note).foregroundStyle(color).lineLimit(1)
        .help(t.what)
    }

    @ViewBuilder private func row(_ t: ServedLine.Tool) -> some View {
        let d = e.data
        let live = Self.live(run, t, e)
        let input = live.map { $0.input.isEmpty ? $0.title : $0.input } ?? (d["input"].truthy ? d["input"].str : e.text)
        let (verb, what, mono) = live.map { ($0.verb, $0.what, $0.mono) } ?? (t.verb, t.what, t.mono)
        let failed = t.state == .failed
        let diffs = st.diffs[e.seq] ?? []
        // What it changed is in view; what it was given and gave back, once the person asks.
        let open = opened ?? !diffs.isEmpty
        VStack(alignment: .leading, spacing: 6) {
            FoldLine(open: open) { opened = !open } label: {
                HStack(spacing: 6) {
                    if t.state.running {
                        Shimmer(text: Self.words(run, t, e))
                        if let since = t.since { RunningFor(since: since) }
                    } else {
                        if !verb.isEmpty { Text(verb).fixedSize() }
                        Text(verbatim: what).font(mono ? .mono : .note).foregroundStyle(failed ? Color.you : Color.dim).truncationMode(.tail)
                    }
                    if !diffs.isEmpty { Counts(added: diffs.reduce(0) { $0 + $1.added }, removed: diffs.reduce(0) { $0 + $1.removed }) }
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
            // The whole input and output only once opened: a call's output runs to many kilobytes,
            // and working it out for every call on every update of a busy run is the page's cost.
            Group {
                if open {
                    VStack(alignment: .leading, spacing: 8) {
                        if diffs.isEmpty {
                            ToolDetail(st: st, e: e, input: live == nil ? nil : input, output: live?.output, cut: t.cut, command: t.tail != nil || t.since != nil)
                        } else {
                            CallChanges(diffs: diffs, workdir: st.run.workdir)
                            // What it would have changed does not say why it did not.
                            if failed { ToolDetail(st: st, e: e, input: "", output: live?.output, cut: t.cut, command: false) }
                        }
                        if !t.open.isEmpty { CallFiles(files: t.open) }
                    }
                } else if let tail = live?.tail ?? t.tail {
                    CommandOutput(tail: tail) { opened = true }
                }
            }
            .padding(.leading, 17).padding(.bottom, 6)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// An opened tool call: its whole input, its whole output as far as it is kept, and what was left out.
struct ToolDetail: View {
    let st: Served.Record
    let e: Event
    /// The running call's input and output so far; the record's own otherwise.
    let input: String?
    let output: String?
    /// What the record left out, as the server words it.
    let cut: [String]
    /// What it was given is a command.
    let command: Bool

    var body: some View {
        let d = e.data
        let output = L.inTeam(output ?? d["full"]["output"].string ?? d["output"].str, st.run.workdir)
        let whole = input ?? d["full"]["input"].string ?? (d["input"].truthy ? d["input"].str : e.text)
        if !whole.isEmpty { part(command ? L.text("命令") : L.text("输入"), whole) }
        if !output.isEmpty { part(L.text("输出"), output) }
        ForEach(cut, id: \.self) { Text(verbatim: $0).font(.fine).foregroundStyle(Color.faint) }
    }

    private func part(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            PartTitle(title)
            CodeBlock(text: text, maxHeight: 300)
        }
    }
}

/// The files a call named, each opened in Janus or the app it belongs to (`DocLinks`).
struct CallFiles: View {
    let files: [ServedLine.CallFile]
    @Environment(\.openURL) private var openURL

    var body: some View {
        FlowLayout(spacing: 8) {
            ForEach(Array(files.enumerated()), id: \.offset) { _, f in
                Button(f.line.map { "\(f.name):\($0)" } ?? f.name) { openURL(URL(fileURLWithPath: f.path)) }
                    .buttonStyle(.textLink).font(.mono).help(L.tilde(f.path))
            }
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
