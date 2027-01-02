import Foundation
import JanusWire
import Observation

/// The guide for a new Janus: one page that hands the setting up to an agent on this Mac, with the
/// line to give it. It opens by itself once, on a Janus with first steps still to take; Settings › 通用
/// and the Help menu open it again.
@Observable @MainActor
package final class Guide {
    static let seenKey = "janus.guideSeen"

    /// Whether the person has been through the guide on this Mac.
    package var seen: Bool {
        get { UserDefaults.janus.bool(forKey: Self.seenKey) }
        set { UserDefaults.janus.set(newValue, forKey: Self.seenKey) }
    }

    /// Whether the guide opens by itself: never seen, and the list of first steps shows
    /// with one still to take. Whoever had started before an update has no such list.
    nonisolated static func opensByItself(seen: Bool, list: GetStarted?) -> Bool {
        !seen && list?.steps.contains { !$0.done } == true
    }
}

extension AppStore {
    /// The guide, as Settings › 通用 and the Help menu open it.
    package func replayGuide() {
        showingSettings = false
        show(.guide)
    }

    /// Closed by the person: it does not open by itself again.
    package func closeGuide() {
        if guideShown { closeSheet() }
    }

    /// At launch, once the lists are read: the guide for a Janus not set up yet, after the macOS
    /// permissions review when that is showing (`show` waits for it). A Janus already set up never
    /// shows it by itself.
    package func openGuideIfNew() {
        if Guide.opensByItself(seen: guide.seen, list: sidebar.getStarted) { show(.guide) }
    }
}
