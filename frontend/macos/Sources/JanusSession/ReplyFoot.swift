import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Under a reply that ended its turn: when it was said and 「复制」, there while the pointer is over the reply, and always
/// for VoiceOver. Its line is kept free, so the conversation does not move as it comes and goes; a little of it is taken
/// from the space before what follows.
struct ReplyFoot: ViewModifier {
    let run: RecordModel
    /// When, as the server says it; nil while the turn runs, and for what is not a reply.
    let said: String?
    /// The pieces of the whole reply, also when the summary shows only its opening.
    let events: [Event]
    @Local private var over = false
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    static let height: CGFloat = 20
    /// How much of it lies in the space before what follows (at least `SessionRhythm.block`).
    static let within: CGFloat = 4

    func body(content: Content) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            content
            if let said {
                // Something is there all the time: an empty `Group` takes no room, whatever its frame.
                Color.clear.frame(height: Self.height).overlay(alignment: .leading) {
                    if over || voiceOver { ReplyActions(run: run, said: said, events: events) }
                }
            }
        }
        .contentShape(Rectangle())
        .onPointer { if over != $0 { over = $0 } }
        .padding(.bottom, said == nil ? 0 : -Self.within)
    }
}

private struct ReplyActions: View {
    let run: RecordModel
    let said: String
    let events: [Event]
    @Local private var id = UUID()
    @Environment(\.copy) private var copy

    var body: some View {
        HStack(spacing: 10) {
            Text(verbatim: said).foregroundStyle(Color.faint)
            Button { take() } label: {
                HStack(spacing: 4) { Image(systemName: "square.on.square").accessibilityHidden(true); Text(L.text("复制")) }
            }
            .buttonStyle(.bare).foregroundStyle(Color.dim)
            .help(L.text("复制这条回复的原文"))
            .probedButton(L.text("复制"), id: id) { take() }
        }
        .font(.fine)
    }

    private func take() {
        copy(events.map { $0.data["text"].str }.joined().trimmingCharacters(in: .whitespacesAndNewlines))
        run.store.show(L.text("已复制"))
    }
}
