import AppKit
import JanusBase
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

// Reviewing a delivery: where the run stands after one and what to look at are the server's
// (`backend/crates/janus-view/src/review.rs`), tested there. These tests read the served review and
// the app's own numbers for a delivery.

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

/// Going to another line keeps what was typed on the one before, and its box opens with it again.
@Test @MainActor func anUnfinishedCommentStaysOnItsLine() {
    let review = DiffReview(run: RecordModel(id: "r", owner: .run, store: testStore), output: Output(["kind": "subtask_changes", "path": "/a.diff", "subtask": "T1"]))
    review.edit(10)
    review.type("写到一半", on: 10)
    review.edit(20)
    #expect(review.draft(10) == "写到一半" && review.draft(20).isEmpty && review.comments.isEmpty && review.unsent)
    review.addComment(10)
    #expect(review.comments == [10: "写到一半"] && review.typed.isEmpty && review.editing == nil)
    review.type("改改看", on: 10)
    review.stopEditing(10)
    #expect(review.draft(10) == "写到一半", "taken back, its comment is what it was")
    review.removeComment(10)
    #expect(!review.unsent)
}

/// Every file of a diff is drawn, whatever its number and those of the lines above it: the first
/// one's lines are numbered from the diff's start, as the files are, and the lazy list drew only one
/// of two rows with the same number.
@Test @MainActor func everyFileOfADiffIsDrawn() throws {
    func picture(linesFrom start: Int) throws -> Data {
        let review = DiffReview(run: RecordModel(id: "r", owner: .run, store: testStore), output: Output(["kind": "run_changes", "path": "/a.diff"]))
        let lines = JSON.array((0..<4).map { ["id": JSON(start + $0), "kind": "context", "text": "x", "old": JSON($0 + 1), "new": JSON($0 + 1)] })
        let files = JSON.array((0..<6).map { n in
            ["id": JSON(n), "path": JSON("lib/file\(n).py"), "added": 1, "removed": 0, "lines": 4,
             "hunks": .array([["id": 0, "header": "@@ -1,4 +1,4 @@", "lines": n == 0 ? lines : .array([])]])]
        })
        review.list = .loaded(DiffList(["files": files, "total": 6, "matched": 6]))
        let host = NSHostingView(rootView: DiffReviewView(run: review.run, review: review) { EmptyView() }.frame(width: 500, height: 500))
        host.frame = NSRect(x: 0, y: 0, width: 500, height: 500)
        host.layoutSubtreeIfNeeded()
        let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: rep)
        return try #require(rep.tiffRepresentation)
    }
    #expect(try picture(linesFrom: 0) == picture(linesFrom: 1000), "the same rows, the numbers aside")
}

/// The whole task's diff is another file each time the work changes: while a comment on it is not
/// sent the panel keeps to the one it is about, and then goes on to the newest.
@Test @MainActor func commentsKeepTheDiffTheyAreAbout() {
    let run = RecordModel(id: "r", owner: .run, store: testStore)
    let old = Output(["kind": "run_changes", "path": "/changes/a.diff", "seq": 3]), new = Output(["kind": "run_changes", "path": "/changes/b.diff", "seq": 9])
    let piece = Output(["kind": "subtask_changes", "path": "/T1.diff", "subtask": "T1"])
    #expect(run.reviewed([old, piece]) == old && run.reviewed([]) == nil)
    let review = run.review(old)
    #expect(run.reviewed([new, piece]) == new, "nothing written: the newest")
    review.edit(4)
    review.type("这里不对", on: 4)
    #expect(run.reviewed([new, piece]) == old)
    run.showChanges(of: piece)
    #expect(run.reviewed([new, piece]) == piece, "one piece's, when asked for")
    run.panel = nil
    run.showChanges()
    #expect(run.panel == .changes && run.reviewed([new, piece]) == old, "the whole task's again")
    review.removeComment(4)
    #expect(run.reviewed([new, piece]) == new)
}

/// A chat's changes are read in two parts, counted only when every file is listed.
@Test func aChatsChangesTellWhatWasBroughtIn() {
    let files: JSON = [["id": 0, "path": "a.ts", "carried": true], ["id": 1, "path": "b.ts"], ["id": 2, "path": "c.md", "carried": true]]
    let all = DiffList(["files": files, "total": 3, "matched": 3]).ofCopy(searching: false)
    #expect(all.map(\.title) == [L.text("它改的 \(1) 个"), L.text("你原来没提交、带进来的 \(2) 个")])
    #expect(all.map { $0.files.map(\.path) } == [["b.ts"], ["a.ts", "c.md"]])

    let some = DiffList(["files": files, "total": 900, "matched": 900])
    #expect(some.ofCopy(searching: false).map(\.title) == [L.text("它改的"), L.text("你原来没提交、带进来的")], "a list cut short does not say how many there are")
    #expect(some.ofCopy(searching: true).count == 2)

    let own = DiffList(["files": [["id": 0, "path": "b.ts"]], "total": 1, "matched": 1])
    #expect(own.ofCopy(searching: false).map(\.title) == [L.text("它改的 \(1) 个")], "nothing brought in has no heading")
}
