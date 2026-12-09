import Foundation
import Observation

/// One of the first steps the server counts (`onboarding` of `GET /api/setup`, `StepId` in
/// `backend/src/agents/readiness.rs`): an Agent that passed its check, digital employees with a
/// lead, a workspace.
enum SetupStep: String, CaseIterable {
    case agent, employees, workspace
}

/// A first step as the server words it, and whether it is done.
struct SetupProgress: Equatable {
    let step: SetupStep
    let text: String
    let done: Bool

    init?(_ j: JSON) {
        guard let step = SetupStep(rawValue: j["id"].str) else { return nil }
        self.step = step
        text = j["text"].str
        done = j["done"].bool == true
    }
}

/// The guide for a new Janus (docs/architecture/20261206-macos_screens.md#guide): one page that hands
/// the setting up to an agent on this Mac, with the line to give it. It opens by itself once, on a
/// Janus with first steps still to take; Settings › 关于 and the Help menu open it again.
// @project-doc docs/architecture/20261206-macos_screens.md#guide
@Observable @MainActor
final class Guide {
    /// The guide is showing.
    var shown = false
    /// Opening by itself waits for the macOS permissions review shown at the same launch.
    @ObservationIgnored var pending = false

    static let seenKey = "janus.guideSeen"

    /// Whether the person has been through the guide on this Mac.
    var seen: Bool {
        get { UserDefaults.janus.bool(forKey: Self.seenKey) }
        set { UserDefaults.janus.set(newValue, forKey: Self.seenKey) }
    }

    /// Whether the guide opens by itself: never seen, and a first step still to take. A Janus
    /// already set up (an update from a version without the guide) is not shown it.
    nonisolated static func opensByItself(seen: Bool, steps: [SetupProgress]) -> Bool {
        !seen && steps.contains { !$0.done }
    }

    func open() { shown = true }

    /// Closed by the person: it does not open by itself again.
    func close() {
        shown = false
        seen = true
    }
}

extension AppStore {
    /// Take the person where `step` is done.
    func take(_ step: SetupStep) {
        switch step {
        case .agent: openSettings(.agents)
        case .employees: openSettings(.employees)
        case .workspace: editingWorkspace = AppStore.blankWorkspace
        }
    }

    /// The guide, as Settings › 关于 and the Help menu open it.
    func replayGuide() {
        showingSettings = false
        guide.open()
    }

    /// At launch, once the setup is read: the guide for a Janus not set up yet, after the macOS
    /// permissions review when that is showing. A Janus already set up never shows it by itself.
    func openGuideIfNew() {
        guard !guide.seen else { return }
        guard Guide.opensByItself(seen: false, steps: onboarding) else {
            if !setupSteps.isEmpty { guide.seen = true }
            return
        }
        if permissions.reviewPresented { guide.pending = true } else { guide.open() }
    }

    /// The permissions review is closed: the guide that waited for it.
    func openPendingGuide() {
        guard guide.pending else { return }
        guide.pending = false
        guide.open()
    }
}
