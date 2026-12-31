import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// The goal whole, ready to change: a new one goes to the lead as its own goal command and is
/// taken up from its next turn; the title stays. Read-only while the lead cannot be written to.
package struct GoalSheet: View {
    let run: RecordModel
    /// What the person has written; `nil` until they change something.
    @Local private var draft: String?
    @Local private var sending = false
    @Environment(\.dismiss) private var dismiss

    package init(run: RecordModel) { self.run = run }

    package var body: some View {
        let r = run.shown.run
        let now = r.goalNow ?? r.goal
        let mode = run.shown.session(.member("lead")).mode
        let editable = mode.enabled && !run.isReplaying
        let text = draft ?? now
        let changed = text.trimmingCharacters(in: .whitespacesAndNewlines) != now.trimmingCharacters(in: .whitespacesAndNewlines)
        SheetLayout(title: L.text("目标"), subtitle: editable ? L.text("改完告诉负责人：它把这当作新的目标；正在忙的话，先打断这一轮再交给它。") : mode.placeholder) {
            VStack(alignment: .leading, spacing: 14) {
                if editable {
                    // The composer's field, not a TextEditor: the page redraws while the lead works,
                    // and a TextEditor then writes the old text back over an input method's composition.
                    ComposerField(text: Binding(get: { text }, set: { draft = $0 }), height: .constant(0), disabled: sending,
                                  sendKey: .commandReturn, focusOnAppear: true) { if changed { send(text) } }
                        .padding(8)
                        .frame(height: 260)
                        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
                        .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(Color.line2))
                } else {
                    Written(text: now, markdown: false)
                }
                if r.goalNow != nil { Fold(L.text("最初的目标")) { Written(text: r.goal, markdown: false) } }
            }
        } footer: {
            if editable {
                SheetActions(primary: L.text("告诉负责人"), dirty: changed, busy: sending,
                             disabled: !changed || text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) { send(text) }
            } else {
                Spacer()
                Button(L.text("关闭")) { dismiss() }.buttonStyle(.line).keyboardShortcut(.cancelAction)
            }
        }
        .frame(width: 620, height: 460)
    }

    private func send(_ text: String) {
        let goal = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !sending, !goal.isEmpty else { return }
        $sending.run { if await run.act(.goal(goal)) { dismiss() } }
    }
}
