import Foundation
import Observation

/// The guide for a new Janus (docs/architecture/20261217-macos_onboarding.md#guide): one page that hands
/// the setting up to an agent on this Mac, with the line to give it. It opens by itself once, on a
/// Janus with first steps still to take; Settings › 关于 and the Help menu open it again.
// @project-doc docs/architecture/20261217-macos_onboarding.md#guide
@Observable @MainActor
package final class Guide {
    static let seenKey = "janus.guideSeen"

    /// Whether the person has been through the guide on this Mac.
    package var seen: Bool {
        get { UserDefaults.janus.bool(forKey: Self.seenKey) }
        set { UserDefaults.janus.set(newValue, forKey: Self.seenKey) }
    }

    /// Whether the guide opens by itself: never seen, and a first step still to take. A Janus
    /// already set up (an update from a version without the guide) is not shown it.
    nonisolated static func opensByItself(seen: Bool, steps: [GetStartedProgress]) -> Bool {
        !seen && steps.contains { !$0.done }
    }

}

extension AppStore {
    /// The guide, as Settings › 关于 and the Help menu open it.
    package func replayGuide() {
        showingSettings = false
        show(.guide)
    }

    /// Closed by the person: it does not open by itself again.
    package func closeGuide() {
        if guideShown { closeSheet() }
    }

    /// At launch, once the setup is read: the guide for a Janus not set up yet, after the macOS
    /// permissions review when that is showing (`show` waits for it). A Janus already set up never
    /// shows it by itself.
    package func openGuideIfNew() {
        guard !guide.seen else { return }
        guard Guide.opensByItself(seen: false, steps: getStarted) else {
            if !servedGetStarted.isEmpty { guide.seen = true }
            return
        }
        show(.guide)
    }
}
