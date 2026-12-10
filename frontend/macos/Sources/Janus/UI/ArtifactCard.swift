import SwiftUI

/// The card of a published version in the conversation, as the server words it (`ArtifactLine`):
/// what it is, its files and size, whether a newer version came since; 「打开」 opens it in the
/// browser, in the frame where the person comments on it and sends their notes.
// @project-doc docs/domains/20261209-artifacts.md#artifact_card
struct ArtifactCard: View {
    let run: RunModel
    let card: ArtifactLine

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: "macwindow").foregroundStyle(.secondary)
                Text(verbatim: card.title).font(.callout.weight(.semibold)).lineLimit(2)
                Spacer(minLength: 8)
                Button(L.text("打开")) { Task { await run.store.openArtifact(run: run.id, owner: run.owner, artifact: card.artifact, version: card.version) } }
                    .buttonStyle(.primary)
            }
            if !card.description.isEmpty {
                Text(verbatim: card.description).font(.callout).foregroundStyle(.secondary).lineLimit(3)
            }
            HStack(spacing: 8) {
                Text(verbatim: card.meta).font(.caption).foregroundStyle(.secondary)
                if !card.status.isEmpty { Text(verbatim: card.status).font(.caption).foregroundStyle(Tone.amber.color) }
            }
        }
        .padding(12)
        .frame(maxWidth: SessionRhythm.reading, alignment: .leading)
        .background(Color.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Color.line))
    }
}
