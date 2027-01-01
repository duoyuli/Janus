import Foundation
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

private func diff(_ lines: Int, path: String = "/w/a.py", long: Bool = false, rest: Int = 0) -> ServedDiff {
    ServedDiff(["path": JSON(path), "added": JSON(lines), "removed": 0, "rest": JSON(rest),
                "lines": .array((1...lines).map { ["mark": "+", "text": JSON(long ? String(repeating: "x", count: 900) : "line \($0)"), "line": JSON($0 + 40)] })])
}

/// The beginning of a change is in view, over all the files of the call; the button is there when that leaves anything out.
@Test @MainActor func aChangeShowsItsBeginning() {
    let all = [diff(10), diff(10, path: "/w/b.py"), diff(3, path: "/w/c.py")]
    #expect(CallChanges.beginning(all).map(\.lines.count) == [10, 6])
    #expect(CallChanges.beginning(all)[1].lines.last?.line == 46, "each keeps its number")
    #expect(CallChanges.cuts(all) && !CallChanges.cuts([diff(16)]))
    #expect(CallChanges.cuts([diff(1, long: true)]), "a long line takes three rows at first")
    #expect(diff(2, rest: 90).rest == 90)
}

/// An edit that failed says why under what it would have changed; one that went through has nothing to add.
@Test @MainActor func aFailedEditSaysWhy() {
    func height(_ state: String, _ output: String) -> CGFloat {
        let e = Event(["seq": 2, "ts": 2000, "type": "tool.call", "actor": "lead", "text": "", "data": ["tool": "edit", "callId": "c", "input": "a.py", "output": JSON(output)]])
        let st = Served.Record(["run": ["status": "running", "goal": "x"], "diffs": ["2": [["path": "/w/a.py", "added": 1, "removed": 0, "lines": [["mark": "+", "text": "x", "line": 1]]]]],
                                "lines": ["2": ["kind": "tool", "verb": "编辑", "what": "a.py", "mono": true, "state": JSON(state), "icon": "pencil"]]], events: [e])
        return NSHostingView(rootView: ToolRow(run: RecordModel(id: "failed-edit", owner: .run, store: testStore), st: st, e: e).frame(width: 500)).fittingSize.height
    }
    #expect(height("failed", "old text not found") > height("failed", "") + 20)
    #expect(height("done", "ok") == height("done", ""))
}

/// The newest of what a command wrote is what is in view: one row a line, and the end of the last line is no line.
@Test @MainActor func theNewestOutputIsTheOneInView() {
    let (lines, cut) = LiveOutput.last(2, of: "one\n\(String(repeating: "x", count: 900))\nthree\n")
    #expect(lines.map(\.count) == [900, 5] && cut)
    #expect(LiveOutput.last(8, of: "one\n\ntwo").lines == ["one", "", "two"] && !LiveOutput.last(3, of: "a\nb\nc\n").cut)
    #expect(LiveOutput.last(8, of: "a\r\nb\r\n").lines.count == 2)
}

/// What the color and the sign say to the eye is said to VoiceOver.
@Test @MainActor func aChangedLineIsSaidWithWhatWasDoneToIt() {
    let said = { (mark: String, line: JSON) in InlineDiff.said(ServedDiff(["path": "a", "lines": [["mark": JSON(mark), "text": "return 0", "line": line]]]).lines[0]) }
    #expect(said("+", 18) == "\(L.text("新增")) \(L.text("第 \(18) 行")) return 0")
    #expect(said("-", .null) == "\(L.text("删去")) return 0", "no number where nobody knows it")
    #expect(said(" ", 3) == "\(L.text("第 \(3) 行")) return 0")
}

/// A running turn's line: what the agent calls its thinking where its steps are under it, its step where they are folded, and
/// a call that waits for the person whatever it thought.
@Test @MainActor func aRunningTurnSaysWhatItThinksAbout() throws {
    func said(open: Bool, heading: JSON = .null, step: Bool = true, asks: String = "", live: JSON = .null) throws -> String {
        let run = RecordModel(id: "heading", owner: .run, store: testStore)
        let events = [Event(["seq": 2, "ts": 2000, "type": "tool.started", "actor": "lead", "text": "", "data": ["tool": "execute", "callId": "c"]])]
        let head: JSON = ["kind": "head", "id": -9, "turn": 1, "member": "lead", "running": true, "open": .bool(open), "start": 0, "end": 0,
                          "stats": "运行 1 条命令", "summary": "", "step": step ? 2 : .null, "heading": heading, "gap": "none"]
        let st = Served.Record(["run": ["status": "running", "goal": "x"],
                                "lines": ["2": ["kind": "tool", "verb": "正在运行", "what": "git log", "mono": true, "state": "running", "icon": "terminal", "asks": JSON(asks)]],
                                "sessions": ["member:lead": ["events": [2], "open": true, "busy": true, "rows": [head]]]], events: events)
        if !live.isNull { run.received(live: ["seq": 0, "previews": ["member:lead": live]]) }
        guard case .head(_, let turn, _, _)? = Served.Session.rows([head], events: { st.event($0) }, open: [:]).first else { throw CocoaError(.coderInvalidValue) }
        return RunningLine(run: run, st: st, target: .member("lead"), turn: turn, open: open).said(now: 12_000)
    }
    let working = L.text("正在工作 · \(L.dur(12_000))")
    #expect(try said(open: true, heading: "核对排序") == "\(working) · 核对排序")
    #expect(try said(open: true) == "\(working) · 运行 1 条命令 · 正在运行 git log", "none is made up")
    #expect(try said(open: false, heading: "核对排序") == "\(working) · 运行 1 条命令 · 正在运行 git log")
    #expect(try said(open: false, heading: "核对排序", step: false) == "\(working) · 运行 1 条命令 · 核对排序")
    #expect(try said(open: true, heading: "核对排序", asks: "等你审批") == "\(working) · 运行 1 条命令 · 正在运行 git log · 等你审批")
    #expect(try said(open: true, heading: "核对排序", live: ["heading": "写测试"]) == "\(working) · 写测试", "the newest")
}

/// A long first line of code runs neither under what it is written in nor under the button that copies it.
@Test @MainActor func aLongFirstLineOfCodeRunsUnderNothing() throws {
    Typeface.register()
    func code(_ language: String) throws -> (frame: NSRect, whole: NSRect) {
        let host = NSHostingView(rootView: MarkdownCode(language: language, text: String(repeating: "let long = 1; ", count: 40) + "\nend") {}.frame(width: 300))
        host.frame = NSRect(origin: .zero, size: host.fittingSize)
        host.layoutSubtreeIfNeeded()
        func find(_ view: NSView) -> NSScrollView? { view as? NSScrollView ?? view.subviews.lazy.compactMap(find).first }
        let scroll = try #require(find(host))
        return (scroll.convert(scroll.bounds, to: host), host.bounds)
    }
    let named = try code("swift")
    #expect(named.frame.width == named.whole.width && named.frame.minY >= 20, "the language and the button are over it: \(named)")
    let plain = try code("")
    #expect(plain.frame.maxX <= plain.whole.width - 20, "the button is beside it: \(plain)")
}
