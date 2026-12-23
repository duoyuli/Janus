import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The card of a published version in the conversation, as the server words it (`ArtifactLine`):
/// what it is, its files and size, whether a newer version came since; 「打开」 opens the artifact's
/// newest version in the browser, in the frame where the person comments on it, sends their notes
/// and goes to the other versions.
// @project-doc docs/domains/20261209-artifacts.md#artifact_card
struct ArtifactCard: View {
    let run: RecordModel
    let card: ArtifactLine

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                Text(verbatim: card.title).font(.strong).lineLimit(2)
                Spacer(minLength: 8)
                Button(L.text("打开")) { Task { await run.store.openArtifact(run: run.id, owner: run.owner, artifact: card.artifact) } }
                    .controlSize(.small)
            }
            if !card.description.isEmpty {
                Text(verbatim: card.description).font(.note).foregroundStyle(Color.dim).lineLimit(3)
            }
            HStack(spacing: 8) {
                Text(verbatim: card.meta).foregroundStyle(Color.faint)
                if !card.status.isEmpty { Text(verbatim: card.status).foregroundStyle(Color.dim) }
            }
            .font(.note)
        }
        .slab(waits: false)
    }
}
