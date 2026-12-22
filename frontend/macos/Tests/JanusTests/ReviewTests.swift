import Foundation
@testable import JanusWire
import Testing

// Reviewing a delivery (docs/architecture/20261206-macos_run_page.md#review): where the run stands after
// one and what to look at are the server's (`backend/crates/janus-view/src/review.rs`), tested there. These
// tests read the served review and the app's own numbers for a delivery.

/// The served review reads back: each stage, and what to look at with who says so and where.
@Test func theServedReviewReadsBack() {
    for (served, conflict, stage) in [("awaiting", false, ReviewStage.awaiting), ("resolving", false, .resolving), ("blocked", true, .blocked(conflict: true)),
                                       ("blocked", false, .blocked(conflict: false)), ("lead_working", false, .leadWorking), ("team_working", false, .teamWorking),
                                       ("accepted", false, .accepted), ("asking", false, .asking), ("held", false, .held), ("stopped", false, .stopped)] {
        #expect(ReviewStage(served: served, conflict: conflict) == stage, "\(served)")
    }
    // A stage this version does not know is kept as it came, not read as a stopped run.
    #expect(ReviewStage(served: "next_stage", conflict: false) == .unknown("next_stage"))
    let r = ServedReview(["stage": "awaiting", "conflict": false, "full": true, "tone": "green", "mergeWaits": false, "accept": ["label": "放进分支并验收", "help": "验收时放进你的分支"], "requests": [["seq": 3, "text": "顺便改一下文案"]], "signals": [
        ["source": "lead", "kind": "decision", "text": "被忽略的文件要带回吗？", "subtask": .null, "count": 0],
        ["source": "janus", "kind": "trace_gaps", "text": "T2 的结果和工作目录对不上 1 处", "detail": "改了 c.rs", "subtask": "T2", "count": 1],
    ]])
    #expect(r.full && r.tone == .green && !r.mergeWaits && r.requests.map(\.text) == ["顺便改一下文案"])
    #expect(r.accept.label == "放进分支并验收" && r.accept.help == "验收时放进你的分支", "the accept button is the server's words")
    #expect(MergeState(rawValue: "held") == .held)
    #expect(r.signals.first?.source == .lead && r.signals.first?.subtask == nil)
    #expect(r.signals[1].source == .janus && r.signals[1].detail == "改了 c.rs" && r.signals[1].subtask == "T2")
}

/// A result the merge left off the branch can go on a new one first; one that is on it cannot.
@Test func aResultOffTheBranchCanGoOnANewOne() {
    let r = ServedReview(["stage": "blocked", "conflict": false, "full": true, "mergeWaits": true, "newBranch": [
        "label": "先放到新分支", "help": "现在就把结果放到新分支", "body": ["type": "mergeTarget", "branch": "janus/r1", "now": true]]])
    #expect(r.mergeWaits && r.newBranch?.label == "先放到新分支")
    #expect(r.newBranch?.body == ["type": "mergeTarget", "branch": "janus/r1", "now": true], "sent as the server prepared it")
    #expect(ServedReview(["stage": "awaiting"]).newBranch == nil)
}
