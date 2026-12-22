import Foundation
@testable import JanusWire
import Testing

// Reviewing a delivery (docs/architecture/20261206-macos_run_page.md#review): where the run stands after
// one and what to look at are the server's (`backend/crates/janus-view/src/review.rs`), tested there. These
// tests read the served review and the app's own numbers for a delivery.

/// The served review reads back: each stage, and what to look at with who says so and where.
@Test func theServedReviewReadsBack() {
    for (served, conflict, stage) in [("delivered", false, ReviewStage.delivered), ("resolving", false, .resolving), ("blocked", true, .blocked(conflict: true)),
                                       ("blocked", false, .blocked(conflict: false)), ("lead_working", false, .leadWorking), ("project_working", false, .projectWorking),
                                       ("asking", false, .asking), ("held", false, .held), ("stopped", false, .stopped)] {
        #expect(ReviewStage(served: served, conflict: conflict) == stage, "\(served)")
    }
    // A stage this version does not know is kept as it came, not read as a stopped run.
    #expect(ReviewStage(served: "next_stage", conflict: false) == .unknown("next_stage"))
    let r = ServedReview(["stage": "delivered", "conflict": false, "full": true, "tone": "green", "mergeWaits": false, "asked": "依据你说的：「合并吧」", "mergeNote": ["结果已合并到分支 main（提交 0123abcd）。"], "critiqueNote": "挑错的和做的是同一种 Agent", "unresolved": "2 个问题没解决"])
    #expect(r.full && r.tone == .green && !r.mergeWaits && r.critiqueNote == "挑错的和做的是同一种 Agent")
    #expect(r.mergeNote == ["结果已合并到分支 main（提交 0123abcd）。"] && r.asked == "依据你说的：「合并吧」", "whose words it was merged by is the server's to say")
    #expect(MergeState(rawValue: "held") == .held)
    #expect(r.unresolved == "2 个问题没解决" && ServedReview(["stage": "delivered"]).unresolved.isEmpty)
}
