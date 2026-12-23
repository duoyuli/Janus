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

// @project-doc docs/domains/20261209-artifacts.md#other_devices
extension AppStore {
    /// Read whether other devices may open the Artifact pages, and what Settings › 通用 says of it.
    /// Read again whenever it is looked at: the server then also tries a port once taken again.
    package func loadOtherDevices() async {
        await refresh(self, \.otherDevices, "/api/other-devices", context: L.text("读取设置失败")) { $0 }
    }

    /// Let other devices open the Artifact pages, or no longer.
    package func setOtherDevices(_ enabled: Bool) async {
        let said = await mutate(.put, "/api/other-devices", ["enabled": .bool(enabled)], failed: L.text("改这项设置失败"))
        if let said { otherDevices = said }
    }

    /// Shows an artifact's links for other devices under `card`, this Mac's addresses as they are now.
    package func showLinks(run: String, owner: Owner, artifact: String, card: String) async {
        do {
            artifactLinks = ArtifactLinks(card: card, try await api.get("\(owner.path(run))/artifacts/\(API.q(artifact))/devices"))
        } catch { fail(error, context: L.text("没能拿到链接")) }
    }

    /// One of them on the clipboard, for the person to pass on.
    package func copy(_ link: ArtifactLinks.Link) {
        services.effects.copy(link.url)
        artifactLinks = nil
        show(L.text("已复制链接"))
    }
}
