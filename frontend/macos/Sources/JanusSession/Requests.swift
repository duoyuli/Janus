import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Every request an agent puts in front of the person shares one card: who asks and where, what it
/// is about, then the agent's own options or a form, as the server words them (`ServedCard`).
// @project-doc docs/architecture/20261206-macos_run_page.md#request_cards
package struct RequestCard: View {
    let run: RecordModel
    let st: Served.Record
    let card: ServedCard
    /// Shown above the composer: an approval there is answered with ⌘↩ and ⌘⌫ too.
    var docked = false
    /// Brings the conversation's row it is about into view (「在对话里看」); none where there is
    /// no such row, or the card is in the conversation itself.
    var showAsked: (() -> Void)?

    package init(run: RecordModel, st: Served.Record, card: ServedCard, docked: Bool = false, showAsked: (() -> Void)? = nil) {
        self.run = run
        self.st = st
        self.card = card
        self.docked = docked
        self.showAsked = showAsked
    }

    package var body: some View {
        Group {
            switch card.kind {
            case .question, .decision: QuestionAsk(run: run, card: card)
            case .approval: ApprovalAsk(run: run, st: st, card: card, docked: docked, showAsked: showAsked)
            case .link, .form: InputAsk(run: run, card: card)
            case .session: SessionAsk(run: run, st: st, card: card)
            }
        }
        // Docked above the composer while the run waits: where the person answers it.
        .tourSpot(.question, run.store.tourStage, when: card.kind == .question || card.kind == .decision)
    }
}

struct AskShell<Body: View, Controls: View>: View {
    let run: RecordModel
    let card: ServedCard
    @ViewBuilder var content: Body
    @ViewBuilder var controls: Controls

    var body: some View {
        let w = run.who(card.member)
        let tone = card.pill.1
        Card(tint: tone.color) {
            HStack(spacing: 8) {
                Pill(card.pill.0, tone)
                Avatar(initials: w.initials, color: w.color, size: 20, employee: w.employee)
                Text(card.title).font(.headline).lineLimit(3)
                Spacer()
                Text(L.clock(card.ts)).font(.caption).foregroundStyle(.secondary)
                SeqButton(seq: card.seq, run: run)
            }
            content
            KV(rows: card.facts)
            controls
        }
    }
}

struct OptionButtons: View {
    let options: [String]
    var recommend: String = ""
    @Binding var picked: String?
    var disabled: Bool
    var body: some View {
        FlowLayout(spacing: 8) {
            ForEach(options, id: \.self) { o in
                Button {
                    picked = picked == o ? nil : o
                } label: {
                    ChoiceLabel(title: o, sub: o == recommend ? L.text("负责人建议") : "", subTint: true, on: picked == o)
                }
                .buttonStyle(.plain)
                .disabled(disabled)
                .accessibilityAddTraits(picked == o ? .isSelected : [])
            }
        }
    }
}

/// One option of a single or multiple choice: the selection shows as a checkmark and an outline
/// in the system accent color, not by tint alone. An option can carry its own glyph after the mark
/// (a permission mode's, red when it lets the agent do more) and a word beside its title
/// (「默认」); in a list of options one under another it spans the row (`fill`).
package struct ChoiceLabel: View {
    let title: String
    var sub = ""
    var subTint = false
    let on: Bool
    var multi = false
    var symbol = ""
    var risky = false
    var badge = ""
    var fill = false

    package init(title: String, sub: String = "", subTint: Bool = false, on: Bool, multi: Bool = false, symbol: String = "", risky: Bool = false, badge: String = "", fill: Bool = false) {
        self.title = title
        self.sub = sub
        self.subTint = subTint
        self.on = on
        self.multi = multi
        self.symbol = symbol
        self.risky = risky
        self.badge = badge
        self.fill = fill
    }
    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 7) {
            Image(systemName: multi ? (on ? "checkmark.square.fill" : "square") : (on ? "checkmark.circle.fill" : "circle"))
                .foregroundStyle(on ? Color.accentColor : .secondary)
                .accessibilityHidden(true)
            if !symbol.isEmpty {
                Image(systemName: symbol).foregroundStyle(risky ? Tone.red.color : .secondary).frame(width: 18).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(title).multilineTextAlignment(.leading)
                    if !badge.isEmpty { Text(badge).font(.caption2).foregroundStyle(.secondary) }
                }
                if !sub.isEmpty { Text(sub).font(subTint ? .caption2 : .caption).foregroundStyle(subTint ? Color.accent : .secondary) }
            }
        }
        .frame(maxWidth: fill ? .infinity : nil, alignment: .leading)
        .padding(.horizontal, 10).padding(.vertical, 7)
        .background(on ? Color.accentColor.opacity(0.12) : Color.secondary.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.control))
        .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(on ? Color.accentColor : Color.line))
        .contentShape(Rectangle())
        .hoverable(Radius.control)
    }
}

/// A collaborator's question to the person, or a decision the lead handed to them
/// (`janus.ask_user`): pick an option and add a note, or write the answer alone (the server's
/// reply says where the text goes either way).
struct QuestionAsk: View {
    let run: RecordModel
    let card: ServedCard

    var body: some View {
        let decision = card.kind == .decision
        let options = card.options
        let empty = !(run.drafted(card)?.missing.isEmpty ?? false)
        AskShell(run: run, card: card) {
            if !card.text.isEmpty { Text(card.text).font(.body).selectable() }
            if !card.reason.isEmpty { Text(verbatim: card.reason).font(.callout).foregroundStyle(.secondary) }
        } controls: {
            if !options.isEmpty {
                OptionButtons(options: options, recommend: card.recommend, picked: Binding(get: { run.picks[card.key] }, set: { run.picks[card.key] = $0 }), disabled: !card.answerable)
            }
            let placeholder = options.isEmpty ? L.text("你的回答") : L.text("补充说明（可选）；不选选项时，写的就是回答")
            TextField(placeholder, text: Binding(get: { run.notes[card.key] ?? "" }, set: { run.notes[card.key] = $0 }), axis: .vertical)
                .textFieldStyle(.roundedBorder).lineLimit(2...6).disabled(!card.answerable)
            Button(decision ? L.text("提交") : L.text("提交回答")) { Task { await run.answer(card) } }.buttonStyle(.primary).disabled(!card.answerable || empty)
                .help(empty ? (options.isEmpty ? L.text("先写下你的回答") : L.text("先选择一个选项，或写下你的回答")) : "")
            // Notes go under the buttons, so a narrow card does not squeeze them into a strip.
            if !card.footnote.isEmpty { Text(verbatim: card.footnote).font(.caption).foregroundStyle(.secondary) }
        }
    }
}

/// ACP permission request: the agent's own options in its order, each answered by its optionId.
/// The server marks the suggested one (`prominent`), the plain refusal (`deny`) and any that
/// cannot be picked (`disabled`), and words a warning when the request holds characters that do
/// not show.
struct ApprovalAsk: View {
    let run: RecordModel
    let st: Served.Record
    let card: ServedCard
    let docked: Bool
    let showAsked: (() -> Void)?

    var body: some View {
        let diffs = st.diffs[card.seq] ?? []
        AskShell(run: run, card: card) {
            if !card.text.isEmpty { Text(card.text).font(.callout).selectable() }
            if !card.warning.isEmpty { Note(text: card.warning, tone: .red) }
            if !card.command.isEmpty { CodeBlock(text: card.command) }
            ForEach(diffs.indices, id: \.self) { i in
                InlineDiff(path: L.inTeam(diffs[i].path, st.run.workdir), lines: diffs[i].lines)
            }
        } controls: {
            FlowLayout(spacing: 8) {
                ForEach(card.actions.indices, id: \.self) { i in
                    let o = card.actions[i]
                    let button = Button(o.label) {
                        Task { await run.act(.served(o.body)) }
                    }
                    .disabled(!card.answerable || o.disabled)
                    .help(help(o))
                    if o.prominent { button.buttonStyle(.primary) } else { button.buttonStyle(.bordered) }
                }
                if let showAsked {
                    Button(L.text("在对话里看"), action: showAsked).buttonStyle(.link).font(.callout)
                        .help(L.text("滚到对话里它要批准的那一步"))
                }
            }
            if !card.impact.isEmpty { Text(card.impact).font(.caption).foregroundStyle(.secondary) }
            if !card.always.isEmpty { Text(card.always).font(.caption).foregroundStyle(.secondary) }
        }
    }

    /// The option's help, with its key above the composer.
    private func help(_ o: QuickAction) -> String {
        let key = !docked ? "" : o.prominent ? L.text("输入框空着时按 ⌘↩") : o.deny ? L.text("输入框空着时按 ⌘⌫") : ""
        return [o.help, key].filter { !$0.isEmpty }.joined(separator: L.text("；"))
    }
}

extension RecordModel {
    /// ⌘↩ or ⌘⌫ from the 「任务」 menu: the approval above the composer answered with its
    /// suggested option or its plain refusal. A key pressed in another text field that holds text
    /// is that field's: ⌘⌫ deletes to the start of its line there, ⌘↩ does nothing.
    package func answerDocked(deny: Bool) {
        if let field = NSApp.keyWindow?.firstResponder as? NSTextView, !field.string.isEmpty {
            if deny { field.deleteToBeginningOfLine(nil) }
            return
        }
        guard canAct, let a = deny ? dock?.deny : dock?.primary else { return }
        Task { await act(.served(a.body)) }
    }
}

/// ACP elicitation: a form, or a link to finish elsewhere.
struct InputAsk: View {
    let run: RecordModel
    let card: ServedCard

    var body: some View {
        if card.kind == .link {
            AskShell(run: run, card: card) {
                Text(card.text)
                if !card.url.isEmpty { Link(card.url, destination: URL(string: card.url) ?? URL(string: "about:blank")!).font(.system(.callout, design: .monospaced)) }
            } controls: {
                HStack {
                    Button(L.text("拒绝")) { send(.decline) }.disabled(!card.answerable)
                    Button(L.text("我已完成")) { send(.accept) }.buttonStyle(.primary).disabled(!card.answerable)
                }
            }
        } else {
            AskShell(run: run, card: card) {
                Text(card.text)
                SchemaForm(run: run, key: card.key, fields: card.fields, enabled: card.answerable)
            } controls: {
                let missing = (run.drafted(card)?.missing ?? []).map(\.title)
                HStack {
                    Button(L.text("取消请求"), role: .destructive) { send(.cancel) }.disabled(!card.answerable).help(L.text("告诉 Agent 取消这次请求"))
                    Button(L.text("跳过")) { send(.decline) }.disabled(!card.answerable).help(L.text("跳过，让 Agent 接着干"))
                    Button(L.text("提交")) { send(.accept) }.buttonStyle(.primary).disabled(!card.answerable || !missing.isEmpty)
                }
                Text(missing.isEmpty ? card.footnote : L.text("还有必填项：\(missing.joined(separator: L.text("、")))"))
                    .font(.caption).foregroundStyle(missing.isEmpty ? Color.secondary : Tone.amber.color)
            }
        }
    }

    func send(_ action: InputAction) {
        Task { await run.answer(card, action: action) }
    }
}

/// A form's fields as the server read them from its JSON Schema (`ServedCard.Field`).
struct SchemaForm: View {
    let run: RecordModel
    let key: String
    let fields: [ServedCard.Field]
    let enabled: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            ForEach(fields, id: \.key) { f in
                VStack(alignment: .leading, spacing: 5) {
                    Text(f.title).font(.callout.weight(.semibold)) + Text(f.required ? " *" : "").foregroundStyle(.secondary)
                    if !f.description.isEmpty { Text(f.description).font(.caption).foregroundStyle(.secondary) }
                    field(f)
                    if let c = f.custom {
                        TextField(c.placeholder, text: textBinding(c.key)).textFieldStyle(.roundedBorder)
                    }
                }
            }
        }
        .disabled(!enabled)
    }

    @ViewBuilder private func field(_ f: ServedCard.Field) -> some View {
        let k = f.key
        let cur = run.forms[key]?[k] ?? .null
        switch f.kind {
        case .choice, .multi:
            let multi = f.kind == .multi
            FlowLayout(spacing: 8) {
                ForEach(f.choices, id: \.self) { o in
                    let on = multi ? cur.array.contains(o.value) : cur == o.value
                    Button {
                        var d = run.forms[key] ?? [:]
                        if multi {
                            var set = d[k].array
                            if let i = set.firstIndex(of: o.value) { set.remove(at: i) } else { set.append(o.value) }
                            d[k] = .array(set)
                        } else { d[k] = d[k] == o.value ? .null : o.value }
                        run.forms[key] = d
                    } label: {
                        ChoiceLabel(title: o.label, sub: o.desc, on: on, multi: multi)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(on ? .isSelected : [])
                }
            }
        case .bool:
            Toggle(f.title, isOn: Binding(get: { run.forms[key]?[k].bool ?? false }, set: { var d = run.forms[key] ?? [:]; d[k] = JSON($0); run.forms[key] = d })).labelsHidden().toggleStyle(.switch)
        case .number:
            TextField(f.title, text: Binding(get: { run.forms[key]?[k].str ?? "" }, set: { v in var d = run.forms[key] ?? [:]; d[k] = Double(v).map { .number($0) } ?? .null; run.forms[key] = d }))
                .textFieldStyle(.roundedBorder).labelsHidden().frame(maxWidth: 200)
        case .line:
            TextField(f.title, text: textBinding(k)).textFieldStyle(.roundedBorder).labelsHidden()
        case .text:
            TextField(f.title, text: textBinding(k), axis: .vertical).textFieldStyle(.roundedBorder).lineLimit(3...8).labelsHidden()
        }
    }

    private func textBinding(_ k: String) -> Binding<String> {
        Binding(get: { run.forms[key]?[k].str ?? "" }, set: { var d = run.forms[key] ?? [:]; d[k] = JSON($0); run.forms[key] = d })
    }
}

struct SessionAsk: View {
    let run: RecordModel
    let st: Served.Record
    let card: ServedCard

    var body: some View {
        let w = run.who(card.member)
        Card(tint: Tone.amber.color) {
            HStack(spacing: 8) {
                Pill(card.pill.0, .amber)
                Avatar(initials: w.initials, color: w.color, size: 20, employee: w.employee)
                Text(card.title).font(.headline)
                Spacer()
                Text(L.clock(card.ts)).font(.caption).foregroundStyle(.secondary)
            }
            if !card.text.isEmpty { Text(card.text).font(.callout).foregroundStyle(.secondary) }
            switch card.session {
            case .subtask(let t)?: Button(L.text("打开会话")) { run.show(.subtask(t)) }.buttonStyle(.primary)
            case .member(let a)?: Button(L.text("打开对话")) { run.show(.member(a)) }.buttonStyle(.primary)
            case nil: EmptyView()
            }
        }
    }
}

@MainActor
package func cancelRun(_ run: RecordModel) {
    if confirm(L.text("停止这个任务？"), L.text("所有会话都会结束，已有改动保留。停了就不能再继续。"), ok: L.text("停止")) { Task { await run.act(.cancel) } }
}

/// Wraps its children onto as many rows as needed, each centred in its row's height so a short
/// one (a line of caption text) lines up with the menus beside it.
package struct FlowLayout: Layout {
    var spacing: CGFloat = 8

    package init(spacing: CGFloat = 8) {
        self.spacing = spacing
    }

    /// The children by row, each with its size, and the row's height, for a width of `width`.
    private func rows(_ subviews: Subviews, width: CGFloat) -> [(items: [(LayoutSubview, CGSize)], height: CGFloat)] {
        var rows: [(items: [(LayoutSubview, CGSize)], height: CGFloat)] = []
        var x: CGFloat = 0
        for s in subviews {
            let size = s.sizeThatFits(ProposedViewSize(width: width, height: nil))
            if rows.isEmpty || (x > 0 && x + size.width > width) { rows.append(([], 0)); x = 0 }
            rows[rows.count - 1].items.append((s, size))
            rows[rows.count - 1].height = max(rows[rows.count - 1].height, size.height)
            x += size.width + spacing
        }
        return rows
    }

    package func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        let rows = rows(subviews, width: width)
        let maxX = rows.map { r in r.items.reduce(0) { $0 + $1.1.width } + spacing * CGFloat(max(r.items.count - 1, 0)) }.max() ?? 0
        let height = rows.reduce(0) { $0 + $1.height } + spacing * CGFloat(max(rows.count - 1, 0))
        return CGSize(width: width.isFinite ? width : maxX, height: height)
    }

    package func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in rows(subviews, width: bounds.width) {
            var x = bounds.minX
            for (s, size) in row.items {
                s.place(at: CGPoint(x: x, y: y + (row.height - size.height) / 2), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
            y += row.height + spacing
        }
    }
}
