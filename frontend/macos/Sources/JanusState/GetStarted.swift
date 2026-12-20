import Foundation
import JanusBase

/// One of the steps of 「开始使用 Janus」 (Get Started), as the server counts them (`getStarted` of
/// `GET /api/setup`, `GetStartedStep` in `backend/crates/janus-setup/src/readiness.rs`): an Agent that passed
/// its check, digital employees with a lead, a team.
package enum GetStartedStep: String, CaseIterable {
    case agent, employees, team
}

/// A Get Started step as the server words it, and whether it is done.
package struct GetStartedProgress: Equatable {
    package let step: GetStartedStep
    package let text: String
    package let done: Bool

    init?(_ j: JSON) {
        guard let step = GetStartedStep(rawValue: j["id"].str) else { return nil }
        self.step = step
        text = j["text"].str
        done = j["done"].bool == true
    }
}

extension AppStore {
    /// Take the person where `step` is done.
    package func take(_ step: GetStartedStep) {
        switch step {
        case .agent: openSettings(.agents)
        case .employees: openSettings(.employees)
        case .team: editingTeam = AppStore.blankTeam
        }
    }
}
