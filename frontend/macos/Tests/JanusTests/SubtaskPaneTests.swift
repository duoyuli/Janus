@testable import JanusBase
@testable import JanusRuns
@testable import JanusWire
import Testing

/// The result page says there is nothing yet whenever it would be blank: also in a first try still at work.
@Test func aSubtaskWithNothingToShowSaysSo() {
    let problem: JSON = ["title": "没做成"]
    func empty(_ more: JSON) -> Bool {
        SubtaskResult.isEmpty(SubtaskState(more), issues: [])
    }
    #expect(empty(["id": "T1"]))
    #expect(empty(["id": "T1", "attempts": [["n": 1]]]), "at work")
    #expect(!empty(["id": "T1", "attempts": [["n": 1], ["n": 2]]]))
    #expect(!empty(["id": "T1", "attempts": [["n": 1, "problem": problem]]]))
    #expect(!empty(["id": "T1", "attempts": [["n": 1]], "summary": "写好了"]))
    #expect(!empty(["id": "T1", "outputs": [["path": "/a"]]]))
    #expect(!SubtaskResult.isEmpty(SubtaskState(["id": "T1"]), issues: [IssueLine(["id": "I1", "text": "漏了"])]))
}
