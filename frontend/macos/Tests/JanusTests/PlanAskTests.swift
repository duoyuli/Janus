import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

private let plan = (1...12).map { "\($0). 第 \($0) 步" }.joined(separator: "\n")

/// A chat whose agent hands over `plan`.
@MainActor private func handedOver() -> (RecordModel, Served.Record) {
    let run = RecordModel(id: "planned", owner: .solo, store: testStore)
    let actions: JSON = [["label": "同意", "prominent": true, "body": ["option": "yes"]], ["label": "不做", "deny": true, "body": ["option": "no"]]]
    let change: JSON = ["body": ["type": "approve", "option": "no", "allow": false, "note": ""], "text": "note", "needs": [["at": ["note"], "title": "要改什么"]]]
    let card: JSON = ["key": "p1", "seq": 3, "ts": 1000, "member": "lead", "kind": "plan", "title": "计划写好了，等你定", "text": JSON(plan), "answerable": true,
                      "actions": actions, "reply": change]
    return (run, Served.Record(["run": ["status": "running", "goal": "x"], "cards": [card]]))
}

/// What to change is sent back once it is written, never without a word of it.
@Test @MainActor func aPlanIsSentBackOnlyWithWhatToChange() throws {
    let (run, st) = handedOver()
    let card = try #require(st.cards.first)
    #expect(card.kind == .plan)
    for blank in ["", " \n"] {
        run.notes["p1"] = blank
        #expect(run.drafted(card)?.missing.map(\.title) == ["要改什么"])
    }
    run.notes["p1"] = "先写测试 "
    let drafted = try #require(run.drafted(card))
    #expect(drafted.missing.isEmpty && drafted.body == ["type": "approve", "option": "no", "allow": false, "note": "先写测试"])
}

/// The plan is read where it was handed over, whole, while it waits and after; the card over the composer does not
/// say it again, unless there is nowhere in the conversation to read it.
@Test @MainActor func aPlanIsReadWhereItWasHandedOver() throws {
    let (run, st) = handedOver()
    let card = try #require(st.cards.first)
    func height(_ view: some View) -> CGFloat { NSHostingView(rootView: view.frame(width: 600)).fittingSize.height }
    let (over, alone) = (height(RequestCard(run: run, st: st, card: card, showAsked: {})), height(RequestCard(run: run, st: st, card: card)))
    #expect(alone > over + 150, "\(alone), \(over)")

    func row(_ plan: String, you: Bool) -> CGFloat {
        let asked = Shown.Asked(["key": "p1", "by": "lead", "line": "Claude Code 写好了计划，等你定", "text": JSON(plan), "plan": true, "markdown": true, "you": .bool(you)])
        return height(AskedRow(run: run, st: st, asked: asked, docked: ["p1"]))
    }
    let (waiting, settled, said) = (row(plan, you: true), row(plan, you: false), row("", you: true))
    #expect(waiting > said + 150 && settled == waiting, "\(waiting), \(settled), \(said)")
}
