import Foundation
@testable import JanusBase
@testable import JanusDriver
@testable import JanusState
@testable import JanusWire
import Testing

/// The demonstration plays back what `just tour` recorded.

@Test func aTapeAnswersFromTheFrameShownOrTheNearestOneThatReadThePath() throws {
    let j: JSON = ["version": 1, "followUp": "f1", "run": "r1",
                   "frames": [["name": "start", "at": 1.7e12, "paths": ["/a": 0]],
                              ["name": "later", "at": 1_700_000_001_000.0, "paths": ["/a": 1, "/b": 2]]],
                   "answers": [["n": 1], ["n": 2], ["n": 3]]]
    let tape = try #require(TourTape(j))
    #expect(tape.frame("later") == 1)
    #expect(tape.answer("/a", at: 0)?["n"].int == 1)
    #expect(tape.answer("/a", at: 1)?["n"].int == 2)
    #expect(tape.answer("/b", at: 0)?["n"].int == 3, "a path read only later answers as it was first read")
    #expect(tape.answer("/c", at: 1) == nil)

    var other = j
    other["version"] = 2
    #expect(TourTape(other) == nil, "a recording of another format is not played")
    var broken = j
    broken["answers"] = [["n": 1]]
    #expect(TourTape(broken) == nil, "a frame pointing past the answers is refused")
}

@Test func shiftingMovesOnlyTimes() {
    let answer: JSON = ["at": 1.7e12, "n": 42, "list": [["since": 1.8e12, "seq": 7]], "id": "1700000000000"]
    let moved = TourTape.shifted(answer, by: 5000)
    #expect(moved["at"].double == 1.7e12 + 5000)
    #expect(moved["list"].array.first?["since"].double == 1.8e12 + 5000)
    #expect(moved["n"].int == 42 && moved["list"].array.first?["seq"].int == 7, "small numbers are not times")
    #expect(moved["id"].str == "1700000000000", "text is left as it is")
}

@Test func theRecorderKeepsWhatIsReadBetweenAMarkAndItsSeal() throws {
    let r = TourRecorder()
    r.note("/a", ["n": 0])
    r.mark("start")
    r.note("/a", ["n": 1])
    r.note("/b", ["n": 1])
    r.seal()
    r.note("/a", ["n": 9])
    r.mark("later")
    r.note("/a", ["n": 1])
    r.seal()
    let tape = try #require(TourTape(r.tape(followUp: "f1", run: "r1")))
    #expect(tape.frames.map(\.name) == ["start", "later"])
    #expect(tape.answers.count == 1, "an answer read twice is kept once")
    #expect(tape.answer("/a", at: 1)?["n"].int == 1, "what is read after the seal is left out")
    #expect(tape.frames.allSatisfy { $0.at > 0 })
}

/// Each recording shipped with the app has the moments the steps show, in the shape this app reads.
@Test(arguments: ["zh", "en"])
func theBundledRecordingHoldsEveryStep(lang: String) throws {
    let tape = try #require(TourTape.bundled(lang), "Sources/JanusState/Tour/tour-\(lang).json: run `just tour`")
    let steps = TourStep.all
    for s in steps { #expect(tape.frame(s.frame) != nil, "step \(s.id) shows frame \(s.frame)") }
    #expect(Set(steps.map(\.id)) == Set(TourStepID.allCases))

    let start = try #require(tape.frame("start"))
    let row = tape.answer("/api/steward", at: start)?["followUps"]["open"].array.first { $0["id"].str == tape.followUp }
    #expect(row?["sendable"].bool == true, "the follow-up can be sent at the start")
    #expect(tape.doer == .preset("dev"), "its sheet opens with the team that did it, as the step says")
    #expect(tape.answer("/api/steward", at: start)?["projects"]["projectHub"]["who"].exists == true, "as the service answers now")

    func view(_ frame: String) throws -> Served.Record {
        let n = try #require(tape.frame(frame))
        return Served.Record(try #require(tape.answer("/api/runs/\(tape.run)/view?session=member:lead&events=1", at: n)))
    }
    #expect(try view("asking").cards.contains { $0.kind == .decision || $0.kind == .question }, "the lead asks the person")
    #expect(try view("delivered").latestDelivery != nil, "the task delivered")

    let delivered = try #require(tape.frame("delivered"))
    let inbox = try #require(tape.answer("/api/inbox", at: delivered))
    #expect(inbox["pending"].array.map(InboxEntry.init).contains { $0.run == tape.run }, "the delivery waits in the inbox")
    let seen = try #require(tape.frame("seen"))
    let after = try #require(tape.answer("/api/inbox", at: seen))
    #expect(!after["pending"].array.map(InboxEntry.init).contains { $0.run == tape.run }, "a delivery seen leaves it")
}
