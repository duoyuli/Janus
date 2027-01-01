import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// A plan an agent wrote and waits to carry out: each way it offers to go on, leaving it, or what to change in it.
/// The conversation shows the plan where it was handed over; where it cannot be shown there, the card has it whole.
struct PlanAsk: View {
    let run: RecordModel
    let card: ServedCard
    let showAsked: (() -> Void)?
    @Local private var changeId = UUID()

    var body: some View {
        let note = Binding(get: { run.notes[card.key] ?? "" }, set: { run.notes[card.key] = $0 })
        let written = run.drafted(card)?.missing.isEmpty == true
        AskShell(run: run, card: card) {
            if showAsked == nil, !card.text.isEmpty { MarkdownText(text: card.text) }
        } controls: {
            FlowLayout(spacing: 8) {
                ForEach(card.actions.indices, id: \.self) { i in
                    let o = card.actions[i]
                    ApprovalChoice(option: o, enabled: card.answerable && !o.disabled, help: o.help) {
                        Task { await run.act(.served(o.body), to: card.of?.ref) }
                    }
                }
                if let showAsked {
                    Button(L.text("在对话里看"), action: showAsked).buttonStyle(.textLink).font(.note).foregroundStyle(Color.dim)
                        .help(L.text("滚到对话里的计划"))
                }
            }
            if card.reply != nil {
                HStack(alignment: .bottom, spacing: 8) {
                    TextField(L.text("要改什么"), text: note, axis: .vertical)
                        .lineLimit(1...6).padding(.vertical, 8).field().disabled(!card.answerable)
                        .onSubmit(change)
                    Button(L.text("让它改"), action: change).buttonStyle(.line).disabled(!card.answerable || !written)
                        .probedButton(L.text("让它改"), id: changeId, enabled: card.answerable && written, action: change)
                }
            }
            if !card.footnote.isEmpty { Text(verbatim: card.footnote).font(.note).foregroundStyle(Color.faint) }
        }
    }

    /// Sends what to change; nothing while nothing is written.
    private func change() {
        guard card.answerable else { return }
        Task { await run.answer(card) }
    }
}
