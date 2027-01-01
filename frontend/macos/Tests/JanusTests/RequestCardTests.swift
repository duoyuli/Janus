import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// The page beside the sidebar in the main window at its smallest, without its bar and a timeline.
private let lowPage = CGSize(width: 730, height: 460)

/// Text of `lines` lines, for a card taller than its place.
private func long(_ lines: Int) -> JSON { JSON((1...lines).map { "第 \($0) 行" }.joined(separator: "\n")) }

/// A conversation that waits on the person: out of quota, or on one request of an agent.
@MainActor private func waiting(quota: Bool = false, other: String = "Codex 工作号", card: JSON? = nil) -> (RecordModel, Served.Record) {
    let run = RecordModel(id: "low", owner: .run, store: testStore)
    run.load = .loaded(live: true)
    let wait: JSON = ["decision": "quota:cx", "kind": "quota", "title": "Codex 的额度用完了", "members": ["lead", "dev"], "quota": [
        "agent": ["id": "cx", "name": "Codex"], "line": long(4), "resets": "今天 15:00 重置", "note": long(2), "goOn": "还用 Codex 接着做", "suggested": "cx2",
        "choices": [["agent": "cx2", "name": JSON(other), "sameKind": true, "line": long(2), "goOn": JSON("换成 \(other) 接着做")],
                    ["agent": "cl", "name": "Claude Code", "line": "换成它的模型", "goOn": "换成 Claude Code 接着做"]]]]
    var request = card?.object ?? [:]
    request.merge(["key": "a1", "seq": 1, "ts": 1000, "member": "lead", "title": "等你", "answerable": true]) { mine, _ in mine }
    let st = Served.Record(["run": ["status": "running", "goal": "x"], "board": ["pending": quota ? [wait] : []], "cards": card == nil ? [] : [.object(request)],
                            "sessions": ["member:lead": ["events": [], "open": true, "requests": card == nil ? [] : [["key": "a1"]],
                                                         "mode": ["placeholder": "发消息", "state": "", "enabled": true]]]])
    return (run, st)
}

/// Where the fill of a main button shows in `view` at `size`, from its top, or from that of the card it is in (`above`); empty when none does.
@MainActor private func mainButton(_ view: some View, _ size: CGSize, above: Bool = false) async throws -> CGRect {
    let host = NSHostingView(rootView: view.frame(width: size.width, height: size.height).background(Color.pane))
    let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = NSAppearance(named: .aqua)
    window.contentView = host
    for _ in 0..<8 { host.layoutSubtreeIfNeeded(); try await Task.sleep(for: .milliseconds(15)) }
    let shot = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
    host.cacheDisplay(in: host.bounds, to: shot)
    let scale = CGFloat(shot.pixelsWide) / size.width
    var found = CGRect.null
    for y in stride(from: 0, to: shot.pixelsHigh, by: 2) {
        for x in stride(from: 0, to: shot.pixelsWide, by: 2) {
            guard let c = shot.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
            // Its blue (`Color.accent`), as nothing else there has.
            if c.blueComponent > 0.6, c.redComponent < 0.4 { found = found.union(CGRect(x: CGFloat(x) / scale, y: CGFloat(y) / scale, width: 1, height: 1)) }
        }
    }
    guard above, !found.isNull else { return found.isNull ? .zero : found }
    // The card's ground goes up from the button without a break, at its left edge.
    let x = Int((found.minX - 6) * scale), ground = shot.colorAt(x: x, y: Int(found.midY * scale))?.usingColorSpace(.sRGB)
    var top = Int(found.midY * scale)
    while top > 0, let c = shot.colorAt(x: x, y: top - 1)?.usingColorSpace(.sRGB), let ground, abs(c.greenComponent - ground.greenComponent) < 0.02 || c.greenComponent < ground.greenComponent { top -= 1 }
    return found.offsetBy(dx: 0, dy: -CGFloat(top) / scale)
}

/// In the smallest window a card taller than its place above the composer keeps what it is answered with in
/// view: the whole main button shows before anything is scrolled, for an Agent out of quota as for each
/// request. It was out of view under a long card.
@Test @MainActor func aLongCardKeepsItsButtonsInView() async throws {
    let actions: JSON = [["label": "允许", "prominent": true, "body": [:]], ["label": "拒绝", "deny": true, "body": [:]]]
    let change: JSON = ["body": ["type": "approve", "note": ""], "text": "note", "needs": [["at": ["note"], "title": "要改什么"]]]
    let fields: JSON = .array((1...6).map { ["key": JSON("f\($0)"), "title": JSON("第 \($0) 题"), "kind": "line"] })
    let cards: [(String, (RecordModel, Served.Record))] = [
        ("quota", waiting(quota: true)),
        ("approval", waiting(card: ["kind": "approval", "text": long(20), "impact": "只这一次", "actions": actions])),
        ("plan", waiting(card: ["kind": "plan", "text": long(20), "footnote": "同意之前，它不会动手。", "actions": actions, "reply": change])),
        ("form", waiting(card: ["kind": "form", "text": long(3), "fields": fields])),
        ("session", waiting(card: ["kind": "session", "text": long(20), "session": "member:lead"])),
    ]
    for (kind, (run, st)) in cards {
        let page = SessionCard(run: run, st: st, title: "lead", info: st.session(.member("lead")), target: .member("lead"), place: .page)
        let button = try await mainButton(page, lowPage)
        #expect(button.height >= 24 && button.width > 40, "\(kind): \(button)")
    }
}

/// A change too long to be sent whole says so over it, before the person approves it.
@Test @MainActor func anApprovalSaysWhatItLeavesOut() throws {
    func height(rest: Int) throws -> CGFloat {
        let (run, _) = waiting()
        let st = Served.Record(["run": ["status": "running", "goal": "x"], "diffs": ["1": [["path": "/w/a.py", "added": 700, "removed": 0, "rest": JSON(rest), "lines": [["mark": "+", "text": "x", "line": 1]]]]],
                                "cards": [["key": "a1", "seq": 1, "ts": 1000, "member": "lead", "title": "等你", "kind": "approval", "answerable": true, "actions": [["label": "允许", "prominent": true, "body": [:]]]]]])
        let card = try #require(st.cards.first)
        return NSHostingView(rootView: ApprovalAsk(run: run, st: st, card: card, docked: false, showAsked: nil).frame(width: 500)).fittingSize.height
    }
    #expect(try height(rest: 100) > height(rest: 0) + 10)
}

/// With a plan, commands in the background and messages that wait beside it, an approval over the composer is still seen
/// whole, from who asks to the buttons: what it asks for was squeezed out between them.
@Test @MainActor func anApprovalIsSeenWholeAmongAllElse() async throws {
    let approval = { (n: Int) -> JSON in
        ["key": JSON("a\(n)"), "seq": JSON(n), "ts": 1000, "member": "lead", "kind": "approval", "title": "要运行这条命令", "command": "git push origin main", "answerable": true,
         "actions": [["label": "允许一次", "prominent": true, "body": [:]], ["label": "拒绝", "deny": true, "body": [:]]]]
    }
    func seen(_ size: CGSize, crowded: Bool) async throws -> CGFloat {
        let (run, _) = waiting()
        let wait = { (n: Int) -> JSON in ["id": JSON("m\(n)"), "text": "再把测试跑一遍", "delivery": "queued", "label": "排队 · 这一轮结束后发送", "tone": "gray", "images": []] }
        let session: JSON = ["events": [], "open": true, "requests": [["key": "a1"], ["key": "a2"]], "mode": ["placeholder": "发消息", "state": "", "enabled": true],
                             "plan": crowded ? [["content": "核对账本", "status": "in_progress"]] : [], "planLeft": .bool(crowded), "pending": crowded ? [wait(1), wait(2), wait(3)] : [],
                             "background": crowded ? ["title": "2 个命令在后台运行", "commands": [["id": "b1", "command": "npm run dev", "since": 0, "canStop": true], ["id": "b2", "command": "make", "since": 0, "canStop": true]]] : .null]
        let st = Served.Record(["run": ["status": "running", "goal": "x"], "cards": [approval(1), approval(2)], "sessions": ["member:lead": session]])
        #expect(st.session(.member("lead")).pending.count == (crowded ? 3 : 0) && (st.session(.member("lead")).background != nil) == crowded)
        let page = SessionCard(run: run, st: st, title: "lead", info: st.session(.member("lead")), target: .member("lead"), place: .page)
        let button = try await mainButton(page, size, above: true)
        #expect(button.height >= 24, "\(size): \(button)")
        return button.minY
    }
    let whole = try await seen(CGSize(width: 730, height: 1400), crowded: false)
    #expect(whole > 80)
    for size in [CGSize(width: 730, height: 590), CGSize(width: 1000, height: 800)] {
        let now = try await seen(size, crowded: true)
        #expect(abs(now - whole) < 3, "\(size): \(now) of \(whole) over the button")
    }
}

/// An approval that whoever handed the work out left to the person says so on its card, as a question does.
@Test @MainActor func aCardSaysWhyItCameToThePerson() {
    func height(_ kind: String, _ reason: String) -> CGFloat {
        let (run, st) = waiting(card: ["kind": JSON(kind), "text": "要删掉构建目录", "reason": JSON(reason)])
        return NSHostingView(rootView: RequestCard(run: run, st: st, card: st.cards[0]).frame(width: 600)).fittingSize.height
    }
    for kind in ["approval", "question"] {
        #expect(height(kind, "项目主控看过了，留给你决定") > height(kind, "") + 10, "\(kind)")
    }
}

/// The button of an Agent out of quota says who goes on, so that shows in the smallest window before anything
/// is scrolled. A long name is cut short: the button stays one line, with room beside it.
@Test @MainActor func theQuotaButtonSaysWhoGoesOn() async throws {
    func button(_ other: String) async throws -> CGRect {
        let (run, st) = waiting(quota: true, other: other)
        return try await mainButton(SessionCard(run: run, st: st, title: "lead", info: st.session(.member("lead")), target: .member("lead"), place: .page), lowPage)
    }
    let (short, named, long) = (try await button("A"), try await button("Codex 工作号"), try await button(String(repeating: "很长的名字", count: 20)))
    #expect(named.width > short.width + 40, "it holds the name: \(short), \(named)")
    #expect(long.width > named.width && long.maxX < lowPage.width * 0.65 && abs(long.height - named.height) < 3, "\(long)")
}

/// How far the buttons are drawn up from their place at the card's end. Here `room` is what is in view, `at`
/// how far the card is scrolled, and the buttons start `top` down the card.
@Test func aCardsButtonsStayAtTheEndOfWhatIsInView() {
    func lift(row: CGFloat = 30, top: CGFloat = 300, room: CGFloat = 160, at: CGFloat = 0) -> CGFloat {
        SlabControls.lift(row: row, top: top, seen: CGRect(x: 0, y: at - top, width: 400, height: room))
    }
    // The card is 344 high: its buttons, and the 14 under them, end where the view does.
    #expect(300 + lift() + 30 + 14 == 160)
    #expect(300 + lift(at: 100) + 30 + 14 == 260, "they stay as it scrolls")
    #expect(lift(at: 184) == 0 && lift(room: 400) == 0, "in their place at the end, and in a card all in view")
    #expect(abs(300 + lift(row: 200) - (160 - 80)) < 0.01, "more of them than fits begins in view, and leaves room to read")
    #expect(300 + lift(row: 200, at: 354) == 300, "and is scrolled to its end")
    #expect(300 + lift(room: 40) >= 42, "never over the card's first line")
    #expect(SlabControls.lift(row: 30, top: 300, seen: nil) == 0)
}

extension RealWindow {
    /// The buttons kept in view take the clicks where they are drawn, not what scrolled under them, and
    /// the rest of the card can still be scrolled to and clicked.
    @Test @MainActor func aLongCardsButtonsAreClickedWhereTheyShow() async throws {
        var (sent, under): (Int, [Int]) = (0, [])
        let card = Yielding {
            VStack(alignment: .leading, spacing: 10) {
                Text(verbatim: "等你")
                ForEach(0..<20, id: \.self) { i in
                    Button { under.append(i) } label: { Text(verbatim: "第 \(i) 行").frame(maxWidth: .infinity, minHeight: 20, alignment: .leading).contentShape(Rectangle()) }
                        .buttonStyle(.plain)
                }
                Button { sent += 1 } label: { Text(verbatim: "接着做") }.buttonStyle(.primary).slabControls()
            }
            .slab(waits: true)
        }
        let size = CGSize(width: 400, height: 160)
        let host = NSHostingView(rootView: card.frame(width: size.width, height: size.height))
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        window.makeKeyAndOrderFront(nil)
        defer { window.close() }
        func settle() async { for _ in 0..<10 { host.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(30)) } }
        func click(_ x: CGFloat, fromTop y: CGFloat) async throws {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                window.sendEvent(try #require(NSEvent.mouseEvent(with: type, location: NSPoint(x: x, y: size.height - y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                                 windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
            }
            await settle()
        }
        await settle()
        try await click(40, fromTop: 131)
        #expect(sent == 1 && under.isEmpty, "\(sent), \(under)")
        try await click(300, fromTop: 131)
        #expect(sent == 1 && under.isEmpty, "beside the button is still the buttons' row: \(under)")
        try await click(40, fromTop: 50)
        #expect(sent == 1 && under == [0], "the first line, in view over them: \(under)")

        func scrollViews(_ v: NSView) -> [NSScrollView] { (v as? NSScrollView).map { [$0] } ?? [] + v.subviews.flatMap(scrollViews) }
        let scroll = try #require(scrollViews(host).first)
        scroll.contentView.scroll(to: NSPoint(x: 0, y: (scroll.documentView?.frame.height ?? 0) - size.height))
        scroll.reflectScrolledClipView(scroll.contentView)
        await settle()
        try await click(40, fromTop: 131)
        #expect(sent == 2, "at its end the button is in its place")
        try await click(40, fromTop: 95)
        #expect(under.last == 19, "the last line, over the button: \(under)")
    }
}

/// A chat out of quota has failed and closed its session: the card says so alone, with how it goes on. An
/// earlier moment asks nothing.
@Test @MainActor func aClosedChatOutOfQuotaAsksWhoGoesOn() {
    let failed: JSON = ["status": "failed", "goal": "x", "problem": ["title": "额度用完了", "fix": "换一个"]]
    let wait: JSON = ["decision": "quota:cx", "kind": "quota", "title": "Codex 的额度用完了", "members": ["lead"],
                      "quota": ["agent": ["id": "cx", "name": "Codex"], "goOn": "还用 Codex 接着做"]]
    let run = RecordModel(id: "spent", owner: .solo, store: testStore)
    run.load = .loaded(live: false)
    let spent = Served.Record(["run": failed, "resumeNote": "中断了", "board": ["pending": [wait]]])
    #expect(run.outOfQuota(spent).map(\.key) == ["quota:cx"])
    #expect(Notices.any(run, spent) && Notices.failure(run, spent) == nil && Notices.resumeNote(run, spent) == nil)
    let broken = Served.Record(["run": failed, "resumeNote": "中断了"])
    #expect(Notices.failure(run, broken) != nil && Notices.resumeNote(run, broken) == "中断了")
    // Opened again, it is the server that says whether its last turn still failed.
    let again = Served.Record(["run": ["status": "running", "goal": "x", "problem": ["title": "凭据失效", "fix": "重新登录"]]])
    #expect(Notices.failure(run, again)?.title == "凭据失效")
    #expect(Notices.failure(run, Served.Record(["run": ["status": "running", "goal": "x"]])) == nil)
    run.replay = 1
    #expect(run.outOfQuota(spent).isEmpty)
}
