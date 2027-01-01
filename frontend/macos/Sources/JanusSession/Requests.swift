import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Every request an agent puts in front of the person shares one card: who asks and where, what it
/// is about, then the agent's own options or a form, as the server words them (`ServedCard`).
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
            case .plan: PlanAsk(run: run, card: card, showAsked: showAsked)
            case .link, .form: InputAsk(run: run, card: card)
            case .session: SessionAsk(run: run, card: card)
            }
        }
        // Docked above the composer while the run waits: where the person answers it.
        .tourSpot(.question, run.store.tourStage, when: card.kind == .question || card.kind == .decision)
    }
}

/// Who asks and what about, on the ground of what waits on the person.
struct AskShell<Content: View, Controls: View>: View {
    let run: RecordModel
    let card: ServedCard
    @ViewBuilder var content: Content
    @ViewBuilder var controls: Controls

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Speaker(who: card.of?.by.map(RecordModel.Who.init(person:)) ?? run.who(card.member))
                Text(card.pill.0).font(.note).foregroundStyle(Color.you)
                if !card.code.isEmpty { Text(verbatim: card.code).font(.mono).foregroundStyle(Color.faint).fixedSize() }
                Spacer(minLength: 8)
                EventTime(run: run, ts: card.ts, seq: card.of == nil ? card.seq : nil)
            }
            if let of = card.of { Text(L.text("来自：\(of.ref.title)")).font(.note).foregroundStyle(Color.dim).lineLimit(2).selectable() }
            Text(card.title).font(.strong).fixedSize(horizontal: false, vertical: true).selectable()
            content
            ForEach(card.facts.indices, id: \.self) { i in
                Text(verbatim: L.text("\(card.facts[i].0)：\(card.facts[i].1)")).font(.note).foregroundStyle(Color.dim)
                    .fixedSize(horizontal: false, vertical: true).selectable()
            }
            VStack(alignment: .leading, spacing: 10) {
                controls
                // An approval has it at the end of its row of answers.
                if let of = card.of, card.kind != .approval { OpenWork(run: run, work: of.ref) }
            }
            .slabControls()
        }
        .slab(waits: true)
    }
}

/// One option of a single or multiple choice in a form, picked before it is sent: a mark says
/// which, not the ground alone. An option can carry its own glyph after the mark (a permission
/// mode's, in the color of what needs care when it lets the agent do more) and a word beside its
/// title (「默认」); in a list of options one under another it spans the row (`fill`).
package struct ChoiceLabel: View {
    let title: String
    var sub = ""
    let on: Bool
    var multi = false
    var symbol = ""
    var risky = false
    var badge = ""
    var fill = false

    package init(title: String, sub: String = "", on: Bool, multi: Bool = false, symbol: String = "", risky: Bool = false, badge: String = "", fill: Bool = false) {
        self.title = title
        self.sub = sub
        self.on = on
        self.multi = multi
        self.symbol = symbol
        self.risky = risky
        self.badge = badge
        self.fill = fill
    }

    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: multi ? (on ? "checkmark.square.fill" : "square") : (on ? "largecircle.fill.circle" : "circle"))
                .font(.icon(.regular)).foregroundStyle(on ? Color.ink : .faint)
                .accessibilityHidden(true)
            if !symbol.isEmpty {
                Image(systemName: symbol).font(.icon(.regular)).foregroundStyle(risky ? Color.you : .dim).frame(width: 18).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    Text(title).multilineTextAlignment(.leading)
                    if !badge.isEmpty { Tag(badge) }
                }
                if !sub.isEmpty { Text(sub).font(.note).foregroundStyle(Color.faint(on: on)).multilineTextAlignment(.leading) }
            }
        }
        .frame(maxWidth: fill ? .infinity : nil, alignment: .leading)
        .padding(.horizontal, 10).padding(.vertical, 6)
        .background(on ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
        .overlay { if !on { RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line2) } }
        .contentShape(Rectangle())
        .hoverable(Radius.control)
    }
}

/// A question for the person: asked of them with `ask`, or left undecided by whoever handed the work
/// out. A click on an option answers with it, and with what is written under it as a note; without an
/// option, what is written is the answer (the server's reply says where the text goes either way).
struct QuestionAsk: View {
    let run: RecordModel
    let card: ServedCard

    var body: some View {
        let note = Binding(get: { run.notes[card.key] ?? "" }, set: { run.notes[card.key] = $0 })
        let written = !note.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        AskShell(run: run, card: card) {
            if !card.text.isEmpty { Text(card.text).fixedSize(horizontal: false, vertical: true).selectable() }
            if !card.reason.isEmpty { Text(verbatim: card.reason).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
        } controls: {
            if !card.options.isEmpty {
                FlowLayout(spacing: 8) {
                    ForEach(card.options, id: \.self) { o in
                        Button { answer(o) } label: {
                            HStack(spacing: 7) {
                                Text(o)
                                if o == card.recommend { Text(L.text("建议")).font(.fine).foregroundStyle(Color.dim) }
                            }
                        }
                        .help(o)
                    }
                }
                .disabled(!card.answerable)
            }
            HStack(alignment: .bottom, spacing: 8) {
                TextField(card.options.isEmpty ? L.text("你的回答") : L.text("补充说明，或写别的回答"), text: note, axis: .vertical)
                    .lineLimit(1...6).padding(.vertical, 8).field().disabled(!card.answerable)
                    .onSubmit { if written { answer(nil) } }
                if written || card.options.isEmpty {
                    Button(L.text("回答")) { answer(nil) }.buttonStyle(.primary).disabled(!card.answerable || !written)
                }
            }
            // Notes go under the buttons, so a narrow card does not squeeze them into a strip.
            if !card.footnote.isEmpty { Text(verbatim: card.footnote).font(.note).foregroundStyle(Color.faint) }
        }
    }

    /// Answers with `option`, or with what is written; an answer that did not go leaves none picked.
    private func answer(_ option: String?) {
        guard card.answerable else { return }
        run.picks[card.key] = option
        Task {
            await run.answer(card)
            run.picks[card.key] = nil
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
        let diffs = card.of == nil ? st.diffs[card.seq] ?? [] : card.diffs
        AskShell(run: run, card: card) {
            if !card.text.isEmpty { Text(card.text).font(.note).fixedSize(horizontal: false, vertical: true).selectable() }
            if !card.reason.isEmpty { Text(verbatim: card.reason).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
            if !card.warning.isEmpty { Text(card.warning).font(.note).foregroundStyle(Color.you).fixedSize(horizontal: false, vertical: true) }
            if !card.command.isEmpty { CodeBlock(text: card.command).background(Color.pane, in: RoundedRectangle(cornerRadius: Radius.control)) }
            ForEach(diffs.indices, id: \.self) { i in
                // Over it: what is not there is to be known before the end of a long change is reached.
                if diffs[i].rest > 0 { Text(L.text("下面的改动还有 \(diffs[i].rest) 行没有显示")).font(.note).foregroundStyle(Color.you) }
                InlineDiff(file: diffs[i].path, path: L.inTeam(diffs[i].path, card.of?.folder ?? st.run.workdir), lines: diffs[i].lines).equatable()
            }
        } controls: {
            FlowLayout(spacing: 8) {
                ForEach(card.actions.indices, id: \.self) { i in
                    let o = card.actions[i]
                    ApprovalChoice(option: o, enabled: card.answerable && !o.disabled, help: help(o)) {
                        Task { await run.act(.served(o.body), to: card.of?.ref) }
                    }
                }
                if let showAsked {
                    Button(L.text("在对话里看"), action: showAsked).buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                        .help(L.text("滚到对话里它要批准的那一步"))
                }
                if let of = card.of { OpenWork(run: run, work: of.ref) }
            }
            let about = [card.impact, card.always].filter { !$0.isEmpty }.joined(separator: "\n")
            if !about.isEmpty { Text(about).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true) }
        }
    }

    /// The option's help, with its key above the composer.
    private func help(_ o: QuickAction) -> String {
        let key = !docked ? "" : o.prominent ? L.text("输入框空着时按 ⌘↩") : o.deny ? L.text("输入框空着时按 ⌘⌫") : ""
        return [o.help, key].filter { !$0.isEmpty }.joined(separator: L.text("；"))
    }
}

/// One of an approval's answers, which the driver can press by its words.
struct ApprovalChoice: View {
    let option: QuickAction
    let enabled: Bool
    let help: String
    let choose: () -> Void
    @Local private var id = UUID()

    var body: some View {
        let button = Button(option.label, action: choose).disabled(!enabled).help(help)
            .probedButton(option.label, id: id, enabled: enabled, action: choose)
        if option.prominent { button.buttonStyle(.primary) } else { button.buttonStyle(.line) }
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
        let of = dock?.of
        Task { await act(.served(a.body), to: of) }
    }
}

/// ACP elicitation: a form, or a link to finish elsewhere.
struct InputAsk: View {
    let run: RecordModel
    let card: ServedCard

    var body: some View {
        let missing = card.kind == .form ? (run.drafted(card)?.missing ?? []).map(\.title) : []
        AskShell(run: run, card: card) {
            if !card.text.isEmpty { Text(card.text).fixedSize(horizontal: false, vertical: true).selectable() }
            if card.kind == .link {
                if let url = URL(string: card.url) { Link(card.url, destination: url).font(.mono).tint(Color.ink).underline() }
            } else {
                SchemaForm(run: run, key: card.key, fields: card.fields, enabled: card.answerable)
            }
        } controls: {
            HStack(spacing: 8) {
                if card.kind == .link {
                    Button(L.text("我已完成")) { send(.accept) }.buttonStyle(.primary)
                    Button(L.text("拒绝")) { send(.decline) }.buttonStyle(.line)
                } else {
                    Button(L.text("提交")) { send(.accept) }.buttonStyle(.primary).disabled(!missing.isEmpty)
                    Button(L.text("跳过")) { send(.decline) }.buttonStyle(.line).help(L.text("跳过，让 Agent 接着干"))
                    Button(L.text("取消请求")) { send(.cancel) }.buttonStyle(.line).help(L.text("告诉 Agent 取消这次请求"))
                }
            }
            .disabled(!card.answerable)
            let foot = missing.isEmpty ? card.footnote : L.text("还有必填项：\(missing.joined(separator: L.text("、")))")
            if !foot.isEmpty { Text(foot).font(.note).foregroundStyle(missing.isEmpty ? Color.faint : .you) }
        }
    }

    private func send(_ action: InputAction) {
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
                    Text(f.title).font(.note.weight(.medium)) + Text(f.required ? " *" : "").foregroundStyle(Color.faint)
                    if !f.description.isEmpty { Text(f.description).font(.note).foregroundStyle(Color.faint) }
                    field(f)
                    if let c = f.custom {
                        TextField(c.placeholder, text: textBinding(c.key)).field()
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
            Toggle(f.title, isOn: Binding(get: { run.forms[key]?[k].bool ?? false }, set: { var d = run.forms[key] ?? [:]; d[k] = JSON($0); run.forms[key] = d })).labelsHidden()
        case .number:
            TextField(f.title, text: Binding(get: { run.forms[key]?[k].str ?? "" }, set: { v in var d = run.forms[key] ?? [:]; d[k] = Double(v).map { .number($0) } ?? .null; run.forms[key] = d }))
                .field().labelsHidden().frame(maxWidth: 200)
        case .line:
            TextField(f.title, text: textBinding(k)).field().labelsHidden()
        case .text:
            TextField(f.title, text: textBinding(k), axis: .vertical).lineLimit(3...8).padding(.vertical, 8).field().labelsHidden()
        }
    }

    private func textBinding(_ k: String) -> Binding<String> {
        Binding(get: { run.forms[key]?[k].str ?? "" }, set: { var d = run.forms[key] ?? [:]; d[k] = JSON($0); run.forms[key] = d })
    }
}

/// A conversation whose turn ended and that waits for a word from the person.
struct SessionAsk: View {
    let run: RecordModel
    let card: ServedCard

    var body: some View {
        AskShell(run: run, card: card) {
            if !card.text.isEmpty { Text(card.text).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
        } controls: {
            switch card.session {
            case .subtask(let t)?: Button(L.text("打开会话")) { run.showSubtask(t) }.buttonStyle(.primary)
            case .member("lead")?: Button(L.text("回复")) { run.leadFocus += 1 }.buttonStyle(.primary)
            case .member(let a)?: Button(L.text("打开会话")) { run.panel = .member(a) }.buttonStyle(.primary)
            case nil: EmptyView()
            }
        }
    }
}
