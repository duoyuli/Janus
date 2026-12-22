import Foundation
import JanusBase

// Reviewing a delivery: where the run stands after one (`ReviewStage`), what the latest delivery
// says (`Delivery`), what in it needs the person (`ReviewSignal`) and how strong each subtask's
// evidence is (the run view's `delivery`). The stage and the signals are the server's
// (docs/architecture/20261206-macos_run_page.md#review).

/// How a delivery's result reached the person's branch (`run.delivered` `merge.state`).
package enum MergeState: String {
    /// On the branch now.
    case merged
    /// Nothing new since the last merge-back.
    case nothing
    /// Something that takes judgement (a conflict, the person's uncommitted changes in the way);
    /// the lead is dealing with it.
    case resolving
    /// The same stop again after the lead's turn: the person tells the lead what to do, or
    /// accepts to hand it back.
    case conflict
    /// Nobody in the run can deal with it (the worktree or the repository gone).
    case blocked
    /// Not brought back: work since the last merge-back was left unfinished, so the result waits
    /// in the run's worktree until the person accepts it.
    case held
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
    /// Questions the lead leaves for the person.
    package var decisions: [String] { d["decisions"].strings }
    package var merge: MergeState? { MergeState(rawValue: d["merge"]["state"].str) }
    package var mergeNote: String { d["merge"]["note"].str }
    /// The files this round changed.
    package var changed: [String] { d["changed"].strings }
    /// What Janus found: unfinished subtasks, independent verifications that did not confirm a subtask,
    /// library tools the lead called after delegating; each with the subtask it is about, if any.
    var risks: [(subtask: String?, text: String)] { d["risks"].array.map { ($0["subtask"].string, $0["text"].str) }.filter { !$0.text.isEmpty } }
    package var evidence: [JSON] { d["evidence"].array }

    package init(_ served: ServedDelivery) { self.served = served }
}

/// Where a run stands after a delivery. Whether it is reviewed in full, and its colours, are the
/// server's (`ServedReview.full`, `tone`); the app reads the stage only for the actions it offers.
// @project-doc docs/architecture/20261206-macos_run_page.md#review
package enum ReviewStage: Equatable {
    /// S1: the latest delivery waits for acceptance.
    case awaiting
    /// S2: the merge conflicted; the lead resolves it, then delivers again.
    case resolving
    /// S3: the result is not on the branch and the person decides: hand the conflict back to the
    /// lead (`conflict`), or clear what is in the way on their side.
    case blocked(conflict: Bool)
    /// S4: the lead works on what the person asked after the delivery.
    case leadWorking
    /// S5: subtasks the lead handed out after the delivery are at work.
    case teamWorking
    /// S6: accepted.
    case accepted
    /// S7: something waits for the person's answer (an approval, a form, a question).
    case asking
    /// S8: the person interrupted the lead and holds it: go on, or let the turn's work stand.
    case held
    /// The run stopped after its delivery (interrupted, failed).
    case stopped
    /// A stage this version does not know: drawn as the server's `full`, `tone` and line say.
    case unknown(String)
}

/// The latest delivery's review as the server works it out (`backend/crates/janus-view/src/review.rs`):
/// its stage, what the person should look at, and what they asked for in its round.
package struct ServedReview {
    package let stage: ReviewStage
    /// Reviewed in full with its actions; otherwise folded to the line that says who it waits on.
    package let full: Bool
    /// Its colour: the card's tint in full, the line's when folded.
    package let tone: Tone
    /// The merge left the result off the branch and the person decides: the note is a warning.
    package let mergeWaits: Bool
    /// The accept button as the server words it for this stage: what accepting does.
    package let accept: (label: String, help: String)
    /// Putting a result the merge left off the branch on a new one first; nil while it is not offered.
    package let newBranch: QuickAction?
    package let signals: [ReviewSignal]
    /// What the person asked the lead for in this round; nothing for the first delivery.
    package let requests: [(seq: Int, text: String)]

    init(_ j: JSON) {
        stage = ReviewStage(served: j["stage"].str, conflict: j["conflict"].bool ?? false)
        full = j["full"].bool ?? false
        tone = j.tone()
        mergeWaits = j["mergeWaits"].bool ?? false
        accept = (j["accept"]["label"].str, j["accept"]["help"].str)
        newBranch = j["newBranch"].isNull ? nil : QuickAction(j["newBranch"])
        signals = j["signals"].array.map(ReviewSignal.init)
        requests = j["requests"].array.map { (seq: $0["seq"].int ?? 0, text: $0["text"].str) }
    }
}

extension ReviewStage {
    init(served: String, conflict: Bool) {
        switch served {
        case "awaiting": self = .awaiting
        case "resolving": self = .resolving
        case "blocked": self = .blocked(conflict: conflict)
        case "lead_working": self = .leadWorking
        case "team_working": self = .teamWorking
        case "accepted": self = .accepted
        case "asking": self = .asking
        case "held": self = .held
        case "stopped": self = .stopped
        default: self = .unknown(served)
        }
    }
}

/// One thing in a delivery the person should look at before accepting, and who says so.
package struct ReviewSignal: Equatable, Identifiable {
    /// Who says so (`Signal.source` in `backend/crates/janus-view/src/review.rs`): the lead's own
    /// question, or what Janus found.
    package enum Source: String, CaseIterable { case lead, janus }
    package let source: Source
    package let text: String
    /// Where to look, or what the lead says about it.
    package var detail = ""
    /// The subtask it is about, to open.
    package var subtask: String?
    /// About work the delivery left unfinished (the server's `Signal.serious`): drawn as a warning.
    /// The rest are listed plainly.
    package var serious = false
    package var id: String { "\(source)-\(text)" }

    init(_ j: JSON) {
        source = Source(rawValue: j["source"].str) ?? .janus
        text = j["text"].str
        detail = j["detail"].str
        subtask = j["subtask"].string
        serious = j["serious"].bool ?? false
    }
}
