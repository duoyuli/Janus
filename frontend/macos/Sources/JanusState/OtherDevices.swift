import Foundation
import JanusBase
import JanusWire

/// An artifact's links for other devices, shown under the card they were asked for from: the
/// networks this Mac is on, each with the link that opens the artifact's newest version there, and
/// what they give or why there are none, as the server words it.
package struct ArtifactLinks: Equatable {
    package struct Link: Equatable, Identifiable {
        package let network: String
        package let host: String
        package let url: String
        package var id: String { url }
    }

    /// The card, as `ArtifactCard` names itself.
    package let card: String
    package let about: String
    package let list: [Link]

    init(card: String, _ j: JSON) {
        self.card = card
        about = j["about"].str
        list = j["list"].array.map { Link(network: $0["network"].str, host: $0["host"].str, url: $0["url"].str) }
    }
}

extension AppStore {
    /// Whether the service lets other devices in on this system (`system.features` of `GET /api/meta`):
    /// where it does not, nothing of it shows.
    package var hasOtherDevices: Bool { meta["system"]["features"]["otherDevices"].bool != false }

    /// Shows an artifact's links for other devices under `card`, this Mac's addresses as they are now.
    /// Finding them takes a moment: asked for from another card meanwhile, or the card gone
    /// (`hideLinks`), these do not show.
    package func showLinks(run: String, owner: Owner, artifact: String, card: String) async {
        linksAskedFor = card
        do {
            let links = ArtifactLinks(card: card, try await api.get("\(owner.path(run))/artifacts/\(API.q(artifact))/devices"))
            if linksAskedFor == card { artifactLinks = links }
        } catch { if linksAskedFor == card { fail(error, context: L.text("没能拿到链接")) } }
    }

    /// The links under `card` closed, or the card gone from the screen: those still on their way do
    /// not show either.
    package func hideLinks(card: String) {
        if linksAskedFor == card { linksAskedFor = nil }
        if artifactLinks?.card == card { artifactLinks = nil }
    }

    /// One of them on the clipboard, for the person to pass on.
    package func copy(_ link: ArtifactLinks.Link) {
        services.effects.copy(link.url)
        artifactLinks = nil
        show(L.text("已复制链接"))
    }
}
