import Foundation
import JanusBase

// Reviewing a delivery: where the run stands after one (`ReviewStage`), what the latest delivery
// says (`Delivery`) and what it leaves to settle (`ServedReview`). The stage and the words are the
// server's.

/// How a delivery's result reached the person's branch (`run.delivered` `merge.state`).
package enum MergeState: String {
    /// On the branch now.
    case merged
    /// Nothing new since the last merge-back.
    case nothing
    /// Something that takes judgement (a conflict, the person's uncommitted changes in the way);
    /// the lead is dealing with it.
    case resolving
    /// The same stop again after the lead's turn: the person tells the lead what to do.
    case conflict
    /// Nobody in the run can deal with it (the worktree or the repository gone).
    case blocked
    /// Not brought back: work since the last merge-back was left unfinished, so the result waits
    /// in the run's worktree until the person asks for it in the conversation.
    case held
    /// Not brought back yet: another run changes the person's folder itself, and it is merged once that is over.
    case waiting
    /// Not a Git repository: the run changed the person's folder directly.
    case inPlace = "in_place"
}

/// The latest delivery as the review reads it.
package struct Delivery {
    package let served: ServedDelivery
    package var d: JSON { served.d }
    package var n: Int { served.n }
    /// The lead's conclusion; empty when it left none (it is then the start of the report).
    package var headline: String { d["headline"].str }
    package var summary: String { d["summary"].str }
    package var merge: MergeState? { MergeState(rawValue: d["merge"]["state"].str) }
    /// The files this round changed.
    package var changed: [String] { d["changed"].strings }

    package init(_ served: ServedDelivery) { self.served = served }
}

/// Where a run stands after a delivery. Whether it is reviewed in full, and its colours, are the
/// server's (`ServedReview.full`, `tone`); the app reads the stage only for the actions it offers.
package enum ReviewStage: Equatable {
    /// S1: the run rests at its latest delivery.
    case delivered
    /// S2: the merge conflicted; the lead resolves it, then delivers again.
    case resolving
    /// S3: the result is not on the branch and the person decides: tell the lead how to
    /// resolve the conflict (`conflict`), or clear what is in the way on their side.
    case blocked(conflict: Bool)
    /// S4: the lead works on what the person asked after the delivery.
    case leadWorking
    /// S5: subtasks the lead handed out after the delivery are at work.
    case projectWorking
    /// S6: something waits for the person's answer (an approval, a form, a question).
    case asking
    /// S7: the person interrupted the lead and holds it: go on, or let the turn's work stand.
    case held
    /// The run stopped after its delivery (interrupted, failed).
    case stopped
    /// A stage this version does not know: drawn as the server's `full`, `tone` and line say.
    case unknown(String)
}

/// The latest delivery's review as the server works it out (`backend/crates/janus-view/src/review.rs`):
/// its stage, what is not resolved and whose words the result was merged by.
package struct ServedReview {
    package let stage: ReviewStage
    /// Shown in full; otherwise folded to the line that says who it waits on.
    package let full: Bool
    /// Its colour: the card's tint in full, the line's when folded.
    package let tone: Tone
    /// The merge left the result off the branch and the person decides: the note is a warning.
    package let mergeWaits: Bool
    /// Where the result is, a line each: for one on no branch, that it is not and why comes first.
    package let mergeNote: [String]
    /// The person's words the result was merged by, as the server says it (「依据你说的：…」); empty
    /// for one the delivery merged by itself.
    package let asked: String
    /// How much is not resolved, in one line; which, and the person's say on each, is on the page
    /// Janus publishes with the delivery (`ServedPage.issuesPage`). Empty when there is nothing.
    package let unresolved: String
    /// How the result was critiqued, when there is something to know of it. Empty otherwise.
    package let critiqueNote: String

    init(_ j: JSON) {
        stage = ReviewStage(served: j["stage"].str, conflict: j["conflict"].bool ?? false)
        full = j["full"].bool ?? false
        tone = j.tone()
        mergeWaits = j["mergeWaits"].bool ?? false
        mergeNote = j["mergeNote"].strings
        asked = j["asked"].str
        unresolved = j["unresolved"].str
        critiqueNote = j["critiqueNote"].str
    }
}

extension ReviewStage {
    init(served: String, conflict: Bool) {
        switch served {
        case "delivered": self = .delivered
        case "resolving": self = .resolving
        case "blocked": self = .blocked(conflict: conflict)
        case "lead_working": self = .leadWorking
        case "project_working": self = .projectWorking
        case "asking": self = .asking
        case "held": self = .held
        case "stopped": self = .stopped
        default: self = .unknown(served)
        }
    }
}
