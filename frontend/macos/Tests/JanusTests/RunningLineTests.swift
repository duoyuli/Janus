import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// What a running turn's line, `width` points wide, shows when its call waits as `asks` says.
@MainActor private func picture(asks: String, width: CGFloat) throws -> Data {
    let run = RecordModel(id: "running", owner: .run, store: testStore)
    let events = [Event(["seq": 2, "ts": 2000, "type": "tool.started", "actor": "m1", "subtask": "T1", "text": "", "data": ["tool": "execute", "callId": "c"]])]
    // Started in an hour: the clock stands at 0 seconds in every picture.
    let head: JSON = ["kind": "head", "id": -9, "turn": 1, "member": "m1", "running": true, "open": false, "start": .number(L.nowMs() + 3_600_000), "end": 0,
                      "stats": "运行 1 条命令", "summary": "", "step": 2, "gap": "none"]
    let st = Served.Record(["run": ["status": "running", "goal": "x"],
                            "lines": ["2": ["kind": "tool", "verb": "要运行", "what": "python3 export.py --month 2026-12", "mono": true, "state": "waiting", "icon": "terminal", "asks": JSON(asks)]],
                            "sessions": ["subtask:T1": ["events": [2], "open": true, "busy": true, "rows": [head]]]], events: events)
    guard case .head(_, let turn, _, _)? = Served.Session.rows([head], events: { st.event($0) }, open: [:]).first else { throw CocoaError(.coderInvalidValue) }
    #expect(RunningLine(run: run, st: st, target: .subtask("T1"), turn: turn).said(now: 0).hasSuffix(" · \(asks)"))
    let host = NSHostingView(rootView: RunningLine(run: run, st: st, target: .subtask("T1"), turn: turn).frame(width: width, alignment: .leading).background(Color.pane))
    host.frame = CGRect(x: 0, y: 0, width: width, height: 20)
    host.layoutSubtreeIfNeeded()
    let shot = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
    host.cacheDisplay(in: host.bounds, to: shot)
    return try #require(shot.representation(using: .png, properties: [:]))
}

/// In a narrow panel the command is cut, not whom it waits for: two lines that differ in that alone look different.
/// The whole line used to be cut at its end, and read 「要运行 python3 export.py · 等…」.
@Test @MainActor func aNarrowLineKeepsWhomItWaitsFor() throws {
    for width in [300.0, 200] {
        let one = try picture(asks: "等林一审批", width: width)
        #expect(try one == picture(asks: "等林一审批", width: width), "\(width): the same line is drawn the same")
        #expect(try one != picture(asks: "等林二审批", width: width), "\(width): whom it waits for is in view")
    }
}
