import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Under a reply that ended its turn: when it was said and 「复制」, there while the pointer is over the reply or the keyboard
/// at its foot, and always for VoiceOver. Its line is kept free, so the conversation does not move as it comes and goes; a
/// little of it is taken from the space before what follows.
struct ReplyFoot: ViewModifier {
    let run: RecordModel
    /// When, as the server says it; nil while the turn runs, and for what is not a reply.
    let said: String?
    /// The pieces of the whole reply, also when the summary shows only its opening.
    let events: [Event]
    @Local private var over = false

    static let height: CGFloat = 20
    /// How much of it lies in the space before what follows (at least `SessionRhythm.block`).
    static let within: CGFloat = 4

    func body(content: Content) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            content
            if let said { ReplyLine(run: run, said: said, events: events, over: over) }
        }
        .contentShape(Rectangle())
        .onPointer { if over != $0 { over = $0 } }
        .padding(.bottom, said == nil ? 0 : -Self.within)
    }
}

/// The line itself. Tab gets to it and not to its button, which is not there before: one under every reply would slow
/// opening a conversation and each step of a scroll. With VoiceOver the button is there, and is what the keyboard gets to.
private struct ReplyLine: View {
    let run: RecordModel
    let said: String
    let events: [Event]
    let over: Bool
    @FocusState private var picked: Bool
    @Environment(\.copy) private var copy
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    var body: some View {
        Group {
            if voiceOver {
                ReplyActions(said: said, take: take)
            } else {
                // Something is there all the time: what takes no room cannot be picked.
                ZStack(alignment: .leading) {
                    Color.clear.frame(width: 1)
                    if over || picked { ReplyActions(said: said, take: take).focusable(false) }
                }
                .focusRing()
                .focusable(interactions: .activate)
                .focused($picked)
                .onKeyPress(keys: [.return, .space]) { _ in take(); return .handled }
            }
        }
        .frame(height: ReplyFoot.height)
    }

    private func take() {
        copy(events.map { $0.data["text"].str }.joined().trimmingCharacters(in: .whitespacesAndNewlines))
        run.store.show(L.text("已复制"))
    }
}

private struct ReplyActions: View {
    let said: String
    let take: () -> Void
    @Local private var id = UUID()

    var body: some View {
        HStack(spacing: 10) {
            Text(verbatim: said).foregroundStyle(Color.faint)
            Button(action: take) {
                HStack(spacing: 4) { Image(systemName: "square.on.square").accessibilityHidden(true); Text(L.text("复制")) }
            }
            .buttonStyle(.bare).foregroundStyle(Color.dim)
            .help(L.text("复制这条回复的原文"))
            .probedButton(L.text("复制"), id: id, action: take)
        }
        .font(.fine)
    }
}
