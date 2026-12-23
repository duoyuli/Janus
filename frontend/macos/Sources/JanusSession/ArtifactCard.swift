import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The card of a published version in the conversation, as the server words it (`ArtifactLine`):
/// what it is, its files and size, whether a newer version came since; 「打开」 opens the artifact's
/// newest version in the browser, in the frame where the person comments on it, sends their notes
/// and goes to the other versions. Beside it are the links that open it on other devices.
// @project-doc docs/domains/20261209-artifacts.md#artifact_card
package struct ArtifactCard: View {
    let run: RecordModel
    let card: ArtifactLine
    /// Where on the page the card is: the same version may have one in the conversation, one on the
    /// delivery and one among the files.
    var place = Place.talk

    package enum Place: String { case talk, delivery, files }

    /// Its name among the cards on screen (`ArtifactLinks.card`).
    package static func name(_ card: ArtifactLine, _ place: Place = .talk) -> String { "\(place.rawValue):\(card.artifact):\(card.version)" }

    package var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                Text(verbatim: card.title).font(.strong).lineLimit(2)
                Spacer(minLength: 8)
                IconButton(symbol: "iphone", label: L.text("在别的设备上打开"), size: 12) {
                    Task { await run.store.showLinks(run: run.id, owner: run.owner, artifact: card.artifact, card: Self.name(card, place)) }
                }
                .popover(isPresented: linksShown, width: Popover.wide) {
                    if let links = run.store.artifactLinks { LinksForDevices(store: run.store, links: links) }
                }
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
        .onDisappear { run.store.hideLinks(card: Self.name(card, place)) }
    }

    private var linksShown: Binding<Bool> {
        let store = run.store, name = Self.name(card, place)
        return Binding(get: { store.artifactLinks?.card == name }, set: { if !$0 { store.hideLinks(card: name) } })
    }
}

/// An artifact's links for other devices: which network each is for, and 「复制链接」. The browser on
/// this Mac needs none of them: 「打开」 is for it.
// @project-doc docs/domains/20261209-artifacts.md#other_devices
struct LinksForDevices: View {
    let store: AppStore
    let links: ArtifactLinks

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(L.text("在别的设备上打开")).font(.strong)
            Text(verbatim: links.about).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            ForEach(links.list) { link in
                Divider()
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: link.network)
                        Text(verbatim: link.host).foregroundStyle(Color.dim).lineLimit(1).truncationMode(.middle).help(link.url)
                    }
                    Spacer(minLength: 8)
                    Button(L.text("复制链接")) { store.copy(link) }
                        .controlSize(.small)
                        .accessibilityLabel(L.text("复制链接，\(link.network)，\(link.host)"))
                }
            }
        }
        .font(.note)
    }
}
