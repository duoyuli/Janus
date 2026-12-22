import Foundation
@testable import JanusBase
@testable import JanusPlatform
@testable import JanusSolos
@testable import JanusState
@testable import JanusWire
import Testing

// What waits on the person is the server's (`GET /api/inbox`, `backend/crates/janus-view/src/inbox.rs`),
// in the app's language, with what they put off or ignored; it is tested there. These tests read
// the served entries and the app's own grouping.

/// An entry reads back as the server words it: its kind, whether it can wait, when it comes back,
/// and its one-click answers with the request body to send.
@Test func anEntryReadsBackAsServed() {
    let e = InboxEntry([
        "key": "r1/o5question", "run": "r1", "runKind": "goal", "goal": "上线支付页", "team": "w1", "teamName": "商城",
        "kind": "question", "label": "等你拍板", "title": "负责人等你拍板：先上哪个地区？", "text": "", "sub": "", "ts": 1_005_000,
        "canWait": true, "snoozedUntil": 2_000_000,
        "actions": [["label": "海外", "help": "负责人建议", "prominent": true, "body": ["type": "answer", "key": "q-lead-1", "subtask": "", "answer": "海外", "note": ""]]],
    ])
    #expect(e.teamName == "商城" && e.kind == .question && e.canWait && e.ts == 1_005_000 && e.snoozedUntil == 2_000_000)
    #expect(e.actions.first?.prominent == true && e.actions.first?.body["key"] == "q-lead-1")
    #expect(e.actions.first?.disabled == false && e.actions.first?.deny == false, "an answer is pickable and no refusal unless the server says")
}

/// An approval's answers read back with what the server marked: the suggested one (⌘↩), the plain
/// refusal (⌘⌫) and one that cannot be picked; its card with the warning it carries.
@Test func anApprovalsAnswersReadBackAsMarked() {
    let actions: JSON = [["label": "始终允许", "help": "请求里有看不见的字符", "prominent": false, "disabled": true, "body": ["option": "always"]],
                         ["label": "拒绝", "help": "", "prominent": true, "deny": true, "body": ["option": "no"]]]
    let a = actions.array.map(QuickAction.init)
    #expect(a.map(\.disabled) == [true, false] && a.map(\.deny) == [false, true] && a.map(\.prominent) == [false, true])
    let card = ServedCard(["kind": "approval", "key": "a-1", "title": "删除构建目录", "text": "会删掉 build/", "warning": "有看不见的字符", "actions": actions])
    #expect(card.kind == .approval && card.text == "会删掉 build/" && card.warning == "有看不见的字符" && card.actions == a)
}


/// A team's 「待处理」 row draws what it waits on: a glyph for the one thing's kind or a stack
/// for several, in the colour the server gives the row.
@Test func aWaitingRowShowsWhatItWaitsOn() {
    func e(_ key: String, _ kind: String, wait: Bool = true) -> InboxEntry {
        InboxEntry(["key": JSON(key), "run": "g", "title": JSON(key), "ts": 0, "canWait": JSON(wait), "kind": JSON(kind)])
    }
    func row(_ entries: [InboxEntry], tone: Tone = .amber) -> WaitingRow {
        WaitingRow(id: "g", owner: .run, run: .null, loop: nil, title: "上线", label: "", tone: tone, entries: entries)
    }
    #expect(row([e("q", "question")]).symbol == "questionmark.bubble.fill")
    #expect(row([e("d", "delivered")]).symbol == "checkmark.seal.fill")
    #expect(row([e("i", "interrupted")]).symbol == "pause.circle.fill")
    let two = row([e("a", "approval", wait: false), e("q", "question")], tone: .red)
    #expect(two.symbol == "tray.full.fill" && two.tone == .red)
}

/// Where a memory came from: who and in which piece of work as the server says it, then when.
@Test func aMemorySaysWhoWroteItWhere() {
    let byLead: JSON = ["source": "PMO · 修复导出", "updatedAt": 0]
    #expect(MemoryText.source(byLead).hasPrefix("PMO · 修复导出 · "))
}

/// Only what is new since the last look is announced, nothing on the first look, nothing about
/// the run shown in front; what is gone since is taken back.
@Test func notificationsAreForWhatIsNew() {
    func a(_ k: String, _ run: String = "r") -> InboxAlert { InboxAlert(["key": JSON(k), "run": JSON(run), "title": JSON(k), "body": ""]) }
    #expect(Notifier.plan([a("a"), a("b")], seen: nil, shown: nil).post.isEmpty)
    let next = Notifier.plan([a("a"), a("b"), a("c", "c1")], seen: ["a", "x"], shown: nil)
    #expect(next.post.map(\.key) == ["b", "c"])
    #expect(next.gone == ["x"])
    // The chat the window shows in front: its reply is read there.
    #expect(Notifier.plan([a("b"), a("c", "c1")], seen: [], shown: "c1").post.map(\.key) == ["b"])
}
