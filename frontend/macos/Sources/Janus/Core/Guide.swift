import Foundation
import Observation

/// One of the first steps the server counts (`onboarding` of `GET /api/setup`, `StepId` in
/// `backend/src/agents/readiness.rs`): an Agent that passed its check, digital employees with a
/// lead, a workspace.
enum SetupStep: String, CaseIterable {
    case agent, team, workspace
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

/// The pages of the guide, in order: what Janus is, one page per first step, then how to use it.
enum GuidePage: String, CaseIterable {
    case welcome, agent, team, workspace, use

    /// The first step this page sets up, if any.
    var step: SetupStep? { SetupStep(rawValue: rawValue) }
    var next: GuidePage? { Self.allCases.firstIndex(of: self).flatMap { $0 + 1 < Self.allCases.count ? Self.allCases[$0 + 1] : nil } }
    var previous: GuidePage? { Self.allCases.firstIndex(of: self).flatMap { $0 > 0 ? Self.allCases[$0 - 1] : nil } }
}

/// The guide that walks a new person through setting Janus up (docs/architecture/20261031-frontend.md#guide).
/// It opens by itself once, on a Janus with first steps still to take; Settings › 通用 and the Help
/// menu open it again. A step's button closes it and takes the person where the step is done; once
/// they come back from there (the settings closed, the new workspace sheet gone), it opens again on
/// that page.
// @project-doc docs/architecture/20261031-frontend.md#guide
@Observable @MainActor
final class Guide {
    /// The page shown; nil while the guide is closed.
    var page: GuidePage?
    /// The page left to do its step: the guide comes back to it.
    private(set) var away: GuidePage?
    /// The step to go to once the guide's sheet is off the window.
    @ObservationIgnored private(set) var going: SetupStep?
    /// Opening by itself waits for the macOS permissions review shown at the same launch.
    @ObservationIgnored var pending = false

    static let seenKey = "janus.guideSeen"

    /// Whether the person has been through the guide (or skipped it) on this Mac.
    var seen: Bool {
        get { UserDefaults.janus.bool(forKey: Self.seenKey) }
        set { UserDefaults.janus.set(newValue, forKey: Self.seenKey) }
    }

    /// Whether the guide opens by itself: never seen, and a first step still to take. A Janus
    /// already set up (an update from a version without the guide) is not shown it.
    nonisolated static func opensByItself(seen: Bool, steps: [SetupProgress]) -> Bool {
        !seen && steps.contains { !$0.done }
    }

    func open(_ at: GuidePage = .welcome) {
        away = nil
        going = nil
        page = at
    }

    /// Closed by the person (skipped or finished): it does not open by itself again.
    func close() {
        page = nil
        away = nil
        seen = true
    }

    /// Leave the guide to take `page`'s step; `taken()` goes there once the sheet is gone.
    func leave(for page: GuidePage) {
        guard let step = page.step else { return }
        away = page
        going = step
        self.page = nil
    }

    /// The sheet is off the window: the step it was closed for, once.
    func taken() -> SetupStep? {
        defer { going = nil }
        return going
    }

    /// Back from a step: the page it was left on, once.
    func comeBack() {
        guard let p = away, going == nil else { return }
        away = nil
        page = p
    }
}

extension AppStore {
    /// Take the person where `step` is done.
    func take(_ step: SetupStep) {
        switch step {
        case .agent, .team: openSettings(.agents)
        case .workspace: editingWorkspace = AppStore.blankWorkspace
        }
    }

    /// The guide from its first page, as Settings › 通用 and the Help menu open it.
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

    /// The guide's sheet is gone: go to the step it was closed for.
    func guideDismissed() {
        if let step = guide.taken() { take(step) }
    }
}
