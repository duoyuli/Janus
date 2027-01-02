import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusDriver
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// Whether the login session's screen is locked, or the display asleep (it sleeps before an idle
/// screen locks): the window server then gives windows no display cycles, and scrolling a real
/// window cannot be checked. A skip in the virtual machine fails the run.
var screenLocked: Bool {
    (CGSessionCopyCurrentDictionary() as? [String: Any])?["CGSSessionScreenIsLocked"] as? Bool ?? false
        || CGDisplayIsAsleep(CGMainDisplayID()) != 0
}

extension RealWindow {
    /// The lead's conversation in a real window: the person's messages and its replies, some much longer than others, so
    /// that rows differ in height as a real session's do.
    @MainActor private final class SessionPage {
        let run = RecordModel(id: "scroll", owner: .run, store: testStore)
        let host = NSHostingView(rootView: AnyView(EmptyView()))
        let probes = DriverProbes()
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 600), styleMask: [.titled], backing: .buffered, defer: false)
        private var events = [Event(["seq": 1, "ts": 1000, "type": "run.created", "actor": "user", "text": "", "data": ["goal": "长对话"]])]
        /// The lead is writing (`write`); a replay shows none of that.
        let live: Bool
        /// No reply is long: it takes many to fill the view.
        let short: Bool
        /// The reply that is a diagram, and what draws it.
        let diagram: Int?
        let painter: DiagramPainter?
        private var written = 0

        /// How long after one another the messages came, in milliseconds.
        let apart: Int

        /// Opened by going to row `to`, when there is one.
        init(_ last: Int, live: Bool = false, short: Bool = false, apart: Int = 1000, to: Int? = nil, diagram: Int? = nil, painter: DiagramPainter? = nil) {
            (self.live, self.short, self.apart, self.diagram, self.painter) = (live, short, apart, diagram, painter)
            run.jump = to.map { RecordModel.Jump(target: .member("lead"), row: $0, n: 1) }
            window.contentView = host
            // Deliver display cycles as well as layout passes while other main-actor tests run.
            // Synthetic swipes go straight to the scroll view; real pointer input must not enter.
            window.isReleasedWhenClosed = false
            window.ignoresMouseEvents = true
            window.alphaValue = 0
            window.orderFrontRegardless()
            events += (2...last).map(reply)
            show()
            host.layoutSubtreeIfNeeded()
        }

        /// Messages to the lead alternate with its replies, so each is its own row.
        private func reply(_ n: Int) -> Event {
            if n == diagram {
                return Event(["seq": JSON(n), "ts": JSON(n * 1000), "type": "member.message", "actor": "lead", "text": "", "data": ["text": "```mermaid\ngraph TD\n```"]])
            }
            return n % 2 == 0
                ? Event(["seq": JSON(n), "ts": JSON(n * apart), "type": "user.message", "actor": "user", "to": "lead", "text": "", "data": ["text": JSON("第 \(n) 条消息"), "delivery": "prompt"]])
                : Event(["seq": JSON(n), "ts": JSON(n * apart), "type": "member.message", "actor": "lead", "text": "", "data": ["text": JSON("第 \(n) 条回复\n\n" + Array(repeating: "- 一行", count: n % 7 == 1 && !short ? 40 : 2).joined(separator: "\n"))]])
        }

        func arrives(_ n: Int = 1) {
            for _ in 0..<n { events.append(reply(events.count + 1)) }
            show()
        }

        /// One more line of what the lead is writing.
        func write() {
            written += 1
            run.received(live: ["seq": 0, "previews": ["member:lead": ["text": JSON((1...written).map { "正在写的第 \($0) 行" }.joined(separator: "\n\n"))]]])
        }

        /// The end is in view, as the person is told.
        var follows: Bool { probes.conversation["following"].bool ?? false }
        /// How far down the button back to the newest is.
        var backAt: CGFloat { host.bounds.height - chat.convert(NSPoint(x: 0, y: chat.isFlipped ? chat.bounds.height - 22 : 22), to: nil).y }

        func click(_ x: CGFloat, _ y: CGFloat) throws {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                window.sendEvent(try #require(NSEvent.mouseEvent(with: type, location: NSPoint(x: x, y: host.bounds.height - y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                                 windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
            }
        }

        /// What the conversation's rows are known by.
        private(set) var rowIds: [Int] = []

        /// The turn after all of these, as a chat's summary has it (`unfold`): open while it runs, its line and its reply once over.
        /// Or one that is all reply (`long`), while it runs, over, and with the next one under it, which has said something.
        enum Work { case none, running, over, replying, replied, next }
        static let turn = -90_001, long = 9101
        private var work = Work.none

        func works(_ now: Work) {
            work = now
            show()
        }

        private func show() {
            run.replay = live ? nil : events.count
            // The view the server serves at that position: everything is the lead's conversation.
            // The server words each message in a bubble (`lines`); a reply is the agent's own text.
            let lines = JSON.object(Dictionary(uniqueKeysWithValues: events.filter { $0.type == .userMessage }.map { e in
                (String(e.seq), ["kind": "bubbles", "items": [["text": e.data["text"], "images": [], "via": "作为新一轮发送", "insert": false]]] as JSON)
            }))
            // The rows the server lays the conversation out in (`run_view::turns`): the run's start as
            // a section, then each message opening its turn, the turn's line, and the reply.
            var rows: [JSON] = [["kind": "section", "id": 1, "seq": 1, "injected": [], "gap": "none"]]
            for e in events where e.type == .userMessage {
                let n = e.seq
                rows.append(["kind": "item", "id": JSON(n), "seq": JSON(n), "turn": JSON(n), "fold": false, "gap": "round"])
                guard events.contains(where: { $0.seq == n + 1 }) else { continue }
                rows.append(["kind": "head", "id": JSON(-(n * 8 + 1)), "turn": JSON(n), "member": "lead", "running": false, "open": .null,
                             "start": JSON(n * 1000), "end": JSON((n + 1) * 1000), "stats": "", "summary": "工作了 1 秒", "gap": "block"])
                rows.append(["kind": "text", "id": JSON(n + 1), "events": [JSON(n + 1)], "reply": true, "turn": JSON(n), "fold": false, "gap": "block"])
            }
            // Said along the way, then the reply.
            let steps = work == .running || work == .over, replies = !steps && work != .none
            var said = !steps ? [] : (9001...9031).map { n in Event(["seq": JSON(n), "ts": JSON(n), "type": "member.message", "actor": "lead", "text": "", "data": ["text": JSON("干活时的第 \(n - 9000) 句")]]) }
            if replies {
                let after = work == .next
                let head = { (n: Int, running: Bool) -> JSON in
                    ["kind": "head", "id": JSON(-n * 10), "turn": JSON(n), "member": "lead", "running": .bool(running), "open": .null,
                     "start": JSON(n), "end": JSON(n + 1), "stats": "", "summary": "工作了 9 秒", "gap": "block"]
                }
                said = [Event(["seq": JSON(Self.long), "ts": 9101, "type": "member.message", "actor": "lead", "text": "", "data": ["text": JSON((1...60).map { "长回复的第 \($0) 段" }.joined(separator: "\n\n"))]])]
                rows.append(head(9100, work == .replying))
                rows.append(["kind": "text", "id": JSON(Self.long), "events": [JSON(Self.long)], "reply": true, "turn": 9100, "fold": false, "gap": "block",
                             "open": after ? false : .null, "summary": after ? "长回复的第 1 段" : .null])
                if after {
                    said.append(Event(["seq": 9201, "ts": 9201, "type": "member.message", "actor": "lead", "text": "", "data": ["text": "接着做"]]))
                    rows += [head(9200, true), ["kind": "text", "id": 9201, "events": [9201], "reply": true, "turn": 9200, "fold": false, "gap": "block"]]
                }
            }
            if steps {
                let running = work == .running
                rows.append(["kind": "head", "id": JSON(Self.turn), "turn": 9000, "member": "lead", "running": .bool(running), "open": .bool(running),
                             "start": 9000, "end": 9031, "stats": "", "summary": "工作了 9 秒", "gap": "block"])
                rows += said.dropLast().map { ["kind": "text", "id": JSON($0.seq), "events": [JSON($0.seq)], "reply": false, "turn": 9000, "fold": true, "gap": "loose"] }
                if !running { rows.append(["kind": "text", "id": 9031, "events": [9031], "reply": true, "turn": 9000, "fold": false, "gap": "block"]) }
            }
            let events = self.events + said
            rowIds = rows.map { $0["id"].int! } + [SessionScroll.liveId]
            let st = Served.Record(["run": ["status": "running", "goal": "长对话"], "lines": lines,
                               "sessions": ["member:lead": ["events": .array(events.map { JSON($0.seq) }), "open": true, "composer": "replay",
                                                           "rows": .array(rows)]]], events: events)
            host.rootView = AnyView(SessionCard(run: run, st: st, title: "负责人", info: st.session(.member("lead")), target: .member("lead")).frame(minWidth: 700, minHeight: 300).environment(\.probes, probes).environment(\.diagrams, painter))
        }

        /// How far under the view's top a row that is built is.
        func under(_ id: Int) -> Int? { probes.conversation["rows"].array.first { $0["id"].int == id }?["top"].int }

        /// How tall a row that is built is.
        func tall(_ id: Int) -> Int? { probes.conversation["rows"].array.first { $0["id"].int == id }.flatMap { r in r["bottom"].int.flatMap { b in r["top"].int.map { b - $0 } } } }

        /// Waits by giving the main actor up: a nested run loop inside a main-actor test does not run
        /// the main queue, where SwiftUI's updates and the view's own follow-up scrolls are queued.
        func settle() async {
            for _ in 0..<10 {
                host.layoutSubtreeIfNeeded()
                try? await Task.sleep(nanoseconds: 30_000_000)
            }
        }

        /// The conversation's scroll view is the one with the tallest content (the composer has one too).
        var chat: NSScrollView {
            func scrollViews(_ v: NSView) -> [NSScrollView] { (v as? NSScrollView).map { [$0] } ?? [] + v.subviews.flatMap(scrollViews) }
            return scrollViews(host).max { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }!
        }
        var height: CGFloat { chat.documentView?.frame.height ?? 0 }
        var top: CGFloat { chat.contentView.bounds.minY }
        /// How far the end, with its margin, is below the view.
        var below: CGFloat { height + chat.contentInsets.bottom - chat.contentView.bounds.maxY }

        /// Settles until the end is in view: a slow machine measures the rows over more passes.
        func settleAtEnd() async {
            let deadline = Date().addingTimeInterval(4)
            repeat { await settle() } while below >= 2 && Date() < deadline
        }

        /// Settled at its end. A swipe on a view with nothing to scroll is taken as a navigation swipe, whose tracking waits
        /// for gesture events that never come: this fails instead of hanging there.
        func opened() async throws {
            // The opening builds rows, a step at a time, until they fill the window twice over (`SessionWindow.fills`) as first
            // measured; what they settle at can be a little less.
            let tall = { self.height > 1.5 * self.chat.contentView.bounds.height }
            let deadline = Date().addingTimeInterval(4)
            var before: CGFloat
            repeat { before = height; await settleAtEnd() } while (height != before || !tall()) && Date() < deadline
            try #require(tall(), "the conversation must be much taller than its window (the fixture's rows were not drawn)")
            #expect(below < 2, "a conversation opens at its newest item")
        }
    }

    /// The lead's conversation in a real window: scrolled up, new replies leave the view where the
    /// person put it; at the bottom, the view follows them.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func aConversationKeepsThePlaceThePersonScrolledTo() async throws {
        let page = SessionPage(200)
        defer { page.window.close() }
        var mainQueueAdvanced = false
        DispatchQueue.main.async { mainQueueAdvanced = true }
        await page.settle()
        try #require(mainQueueAdvanced, "the fixture must run deferred scrolls before checking their result")
        try await page.opened()

        func swipe(_ dy: Int32) async throws {
            try await RealWindow.swipe(page.chat, dy)
            await page.settle()
        }

        // Scroll up and let replies arrive: the view stays.
        for _ in 0..<5 { try await swipe(400) }
        #expect(!page.run.scrolling, "a scroll that ended lets the live run's updates in again")
        let place = page.top
        for _ in 201...204 { page.arrives(); await page.settle() }
        #expect(abs(page.top - place) < 2, "scrolled up, new replies do not move the view")
        #expect(page.below > 100)

        // Back down to the end, and the next replies are followed. Swipe until the end, with a cap
        // far above what the content needs: a slow machine lays the rows out over more passes.
        for _ in 0..<300 where page.below > 1 { try await swipe(-400) }
        #expect(page.below < 2)
        for _ in 205...208 { page.arrives(); await page.settle() }
        await page.settleAtEnd()
        #expect(page.below < 2, "at the bottom, new replies are followed")
    }

    /// The ways a person swipes: the steps of the fingers, and for how many more the view runs on.
    private static let swipes: [(String, [Int32], Int)] = [("two steps", [200, 200], 0), ("slowly", Array(repeating: 12, count: 40), 0), ("flung", [40, 120, 220, 260], 40)]

    /// Swiped up while the lead is writing, or right as a reply of its came: once the fingers moved the view, it goes as far as
    /// they take it and never back down to what is new.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"), arguments: [true, false])
    @MainActor func swipingUpWhileTheAgentWorksLosesNoStep(writes: Bool) async throws {
        for (what, fingers, glide) in Self.swipes {
            for wait in [0, 12] {
                let page = SessionPage(60, live: true)
                defer { page.window.close() }
                for _ in 0..<3 { page.write() }
                try await page.opened()
                let writing = Task { while writes && !Task.isCancelled { page.write(); try? await Task.sleep(for: .milliseconds(25)) } }
                defer { writing.cancel() }
                if writes { try? await Task.sleep(for: .milliseconds(200)) } else { page.arrives(); page.arrives() }
                if wait > 0 { try? await Task.sleep(for: .milliseconds(wait)) }
                let places = Places(page.chat)
                try await RealWindow.swipe(page.chat, fingers: fingers, glide: glide) { page.host.layoutSubtreeIfNeeded() }
                try? await Task.sleep(for: .milliseconds(250))
                let all = CGFloat(fingers.reduce(0, +)), (back, went) = places.up()
                #expect(back < 2 && (glide > 0 ? went > all + 200 : abs(went - all) < 2), "\(what), \(wait) ms: back \(back), \(went) of \(all): \(places.said)")
            }
        }
    }

    /// Flung while the machine has no time for a moment just as the scrolling starts: the glide goes on from where the fingers
    /// left it all the same (`RealWindow.setClock`).
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func aSwipeThatIsSlowToStartGlidesOn() async throws {
        let page = SessionPage(60, live: true), (_, fingers, glide) = Self.swipes[2]
        defer { page.window.close() }
        try await page.opened()
        let held = NotificationCenter.default.addObserver(forName: NSScrollView.willStartLiveScrollNotification, object: page.chat, queue: nil) { _ in Thread.sleep(forTimeInterval: 0.17) }
        defer { NotificationCenter.default.removeObserver(held) }
        let places = Places(page.chat)
        try await RealWindow.swipe(page.chat, fingers: fingers, glide: glide) { page.host.layoutSubtreeIfNeeded() }
        let all = CGFloat(fingers.reduce(0, +)), (back, went) = places.up()
        #expect(back < 2 && went > all + 200, "back \(back), \(went) of \(all): \(places.said)")
    }

    /// Swiped as the conversation opens, while the rows above come in by themselves.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func swipingUpAsAConversationOpensLosesNoStep() async throws {
        for wait in 0..<8 {
            let page = SessionPage(200, short: true), until = ContinuousClock.now + .seconds(3)
            defer { page.window.close() }
            let view = page.chat.contentView.bounds.height
            while page.height < view + 200 || page.below > 1, ContinuousClock.now < until { page.host.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(1)) }
            try? await Task.sleep(for: .milliseconds(wait))
            page.host.layoutSubtreeIfNeeded()
            let opened = page.height
            var trail = Trail(page.chat) { page.height - page.top }
            let from = trail.last
            try await RealWindow.swipe(page.chat, fingers: Array(repeating: 10, count: 20), apart: .milliseconds(8)) {
                trail.step()
            }
            for _ in 0..<20 { try? await Task.sleep(for: .milliseconds(10)); trail.step() }
            #expect(trail.back > -2 && trail.most < 700 && abs(trail.last - from - 200) < 2, "\(wait), \(opened) tall: \(trail.said)")
        }
    }

    /// Swiped on right after the older rows were asked for.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func swipingUpAsOlderRowsComeLosesNoStep() async throws {
        for (what, fingers, glide) in Self.swipes {
            for wait in [0, 12] {
                let page = SessionPage(400)
                defer { page.window.close() }
                try await page.opened()
                for _ in 0..<60 where page.top > 0 { try await RealWindow.swipe(page.chat, 1200) }
                await page.settle()
                let target = SessionTarget.member("lead"), was = page.height
                var trail = Trail(page.chat) { page.height - page.top }
                let from = trail.last
                page.run.sessionFrom[target] = SessionWindow.earlier(page.rowIds, from: page.run.sessionFrom[target])
                if wait > 0 { try? await Task.sleep(for: .milliseconds(wait)) }
                try await RealWindow.swipe(page.chat, fingers: fingers, glide: glide) { trail.step() }
                for _ in 0..<20 { try? await Task.sleep(for: .milliseconds(10)); trail.step() }
                let all = CGFloat(fingers.reduce(0, +)), went = trail.last - from
                #expect(page.height > was + 1000 && trail.back > -2 && trail.most < 700, "\(what), \(wait) ms: \(trail.said)")
                #expect(glide > 0 ? went > all + 200 : abs(went - all) < 2, "\(what), \(wait) ms, \(went) of \(all): \(trail.said)")
            }
        }
    }

    /// A conversation stays where the person left it, a few points above the end too, until they go back to the
    /// newest; at the end it stays there, also as the view gets another size or older rows are let go; and it goes to the row
    /// it is taken to.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func aConversationIsWhereThePersonOrTheEndPutIt() async throws {
        let page = SessionPage(200), target = SessionTarget.member("lead")
        defer { page.window.close() }
        try await page.opened()
        #expect(page.follows)
        try await RealWindow.swipe(page.chat, fingers: [10, 10])
        await page.settle()
        #expect(abs(page.below - 20) < 2 && page.follows, "all but at the end")
        var top = page.top
        page.arrives(8)
        await page.settle()
        #expect(abs(page.top - top) < 2 && page.below > 200 && !page.follows, "what is new does not move it: \(page.top), \(top)")

        try page.click(350, page.backAt)
        await page.settle()
        #expect(page.below < 1 && page.follows, "back at the newest: \(page.below)")
        page.arrives(8)
        await page.settle()
        #expect(page.below < 1 && page.follows, "which is followed again: \(page.below)")

        for height in [420, 600] as [CGFloat] {
            page.window.setContentSize(NSSize(width: 700, height: height))
            await page.settle()
            #expect(page.below < 1 && page.follows, "at the end, \(height) high: \(page.below)")
        }

        try await RealWindow.swipe(page.chat, 400)
        await page.settle()
        let toEnd = page.height - page.top, was = page.height
        page.run.sessionFrom[target] = SessionWindow.earlier(page.rowIds, from: page.run.sessionFrom[target])
        await page.settle()
        #expect(page.height > was + 1000 && abs(page.height - page.top - toEnd) < 1, "older rows come above what is read: \(page.height - page.top), \(toEnd)")
        top = page.top
        page.window.setContentSize(NSSize(width: 700, height: 420))
        await page.settle()
        #expect(abs(page.top - top) < 1, "further up, another size leaves it")
        page.window.setContentSize(NSSize(width: 700, height: 600))

        // One that is not built yet.
        page.run.jump = RecordModel.Jump(target: target, row: 21, n: 1)
        await page.settle()
        #expect((0..<40).contains(page.under(21) ?? -1) && !page.follows, "taken to a row: \(page.under(21) ?? -1) under the top")

        try page.click(350, page.backAt)
        await page.settle()
        #expect(page.below < 1 && page.follows, "and back: \(page.below)")
        let tall = page.height
        page.arrives(90)
        await page.settle()
        #expect(page.below < 1 && page.height < tall + 9000, "the oldest are let go: \(page.height) after \(tall)")
    }

    /// A diagram is drawn after the conversation opened, much taller than its words: above what is read, that stays where it
    /// is; in the view, it grows downwards; at the end, the end stays in view.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"), arguments: [(0, 199), (500, 195), (40, 199)])
    @MainActor func aDiagramDrawnLaterMovesNothingThatIsRead(up: Int, row: Int) async throws {
        let painter = DiagramPainter(), (gate, go) = AsyncStream.makeStream(of: Void.self)
        painter.reads {
            for await _ in gate { break }
            return "<script>async function draw() { return { width: 400, height: 900 } }</script>"
        }
        let page = SessionPage(200, diagram: row, painter: painter)
        defer { page.window.close() }
        try await page.opened()
        if row == 195 {
            page.run.sessionFrom[.member("lead")] = SessionWindow.earlier(page.rowIds, from: page.run.sessionFrom[.member("lead")])
            await page.settle()
        }
        if up > 0 { try await RealWindow.swipe(page.chat, Int32(up)) }
        await page.settle()
        let place = try #require(page.under(row)), above = place < 0, (top, toEnd, was) = (page.top, page.height - page.top, page.height)
        #expect(up == 0 || above == (row == 195), "where the diagram is: \(place) under the top")
        go.yield()
        for _ in 0..<20 where page.height == was { await page.settle() }
        await page.settle()
        #expect(page.height > was + 700, "drawn: \(page.height) after \(was)")
        if up == 0 {
            #expect(page.below < 2, "the end stays in view: \(page.below)")
        } else if above {
            #expect(abs(page.height - page.top - toEnd) < 2, "what is read stays: \(page.height - page.top), \(toEnd)")
        } else {
            #expect(abs(page.top - top) < 2, "what is above it stays: \(page.top), \(top)")
        }
    }

    /// Opened by going to a row, of the newest batch or before it, it opens there and not at its newest.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"), arguments: [21, 171])
    @MainActor func aConversationOpensAtTheRowItIsOpenedFor(row: Int) async throws {
        let page = SessionPage(200, to: row)
        defer { page.window.close() }
        for _ in 0..<4 { await page.settle() }
        #expect((0..<40).contains(page.under(row) ?? -1) && !page.follows, "\(page.under(row) ?? -1) under the top, \(page.height) tall")
    }

    /// Taken to a row, back to the newest, where that row is let go again, and taken to it once more: it stands at the
    /// top as the first time, also when it was further down the last time, older rows having come above it.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"), arguments: [false, true])
    @MainActor func aConversationGoesToTheSameRowAgain(older: Bool) async throws {
        let page = SessionPage(300), target = SessionTarget.member("lead"), row = 151
        defer { page.window.close() }
        try await page.opened()
        for n in 1...4 {
            page.run.jump = RecordModel.Jump(target: target, row: row, n: n)
            await page.settle()
            #expect((0..<40).contains(page.under(row) ?? -1) && !page.follows, "time \(n): \(page.under(row) ?? -1) under the top, \(page.top) of \(page.height)")
            if older {
                let was = page.height
                page.run.sessionFrom[target] = SessionWindow.earlier(page.rowIds, from: page.run.sessionFrom[target])
                await page.settle()
                #expect(page.height > was + 1000 && (0..<40).contains(page.under(row) ?? -1), "time \(n), older rows above: \(page.under(row) ?? -1)")
            }
            try page.click(350, page.backAt)
            await page.settle()
            #expect(page.below < 1 && page.follows && page.run.sessionFrom[target] == nil && page.under(row) == nil, "back at the newest, without the row: \(page.below)")
        }
    }

    /// What the running turn is at stands at the end of the page once the turn's own line went out of view, and
    /// only then: not twice in a short turn, not at the detail level, whose end says it anyway, nor once the
    /// turn is over.
    @Test @MainActor func aLongTurnSaysAtTheEndWhatItIsAt() async throws {
        let run = RecordModel(id: "long-turn", owner: .run, store: testStore)
        let probes = DriverProbes()
        func view(posts: Int, running: Bool = true, detail: Bool = false) -> AnyView {
            let events = [Event(["seq": 2, "ts": 2000, "type": "tool.started", "actor": "lead", "text": "", "data": ["tool": "issues", "callId": "c"]])]
            let head: JSON = ["kind": "head", "id": -9, "turn": 1, "member": "lead", "running": .bool(running), "open": false, "start": .number(L.nowMs() - 5000), "end": 0,
                              "stats": "看进展 2 次", "summary": "工作了 1 分", "step": running ? 2 : .null, "gap": "none"]
            let rows = [head] + (0..<posts).map { i -> JSON in
                ["kind": "post", "id": JSON(-100 - i), "gap": "round", "post": ["seq": JSON(10 + i), "ts": 1000, "kind": "note", "by": "dev", "title": "", "text": JSON("第 \(i) 条"), "you": false]]
            }
            let st = Served.Record(["run": ["status": "running", "goal": "长的一轮"],
                                    "lines": ["2": ["kind": "tool", "board": true, "verb": "", "what": "正在记问题", "mono": false, "state": "waiting", "icon": "flag"]],
                                    "sessions": ["member:lead": ["events": [2], "open": true, "busy": .bool(running), "working": .bool(detail), "composer": "managed", "rows": .array(rows)]]], events: events)
            return AnyView(SessionCard(run: run, st: st, title: "负责人", info: st.session(.member("lead")), target: .member("lead"))
                .frame(width: 700, height: 600).environment(\.probes, probes))
        }
        let host = NSHostingView(rootView: view(posts: 2))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 600), styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = host
        window.isReleasedWhenClosed = false
        window.ignoresMouseEvents = true
        window.alphaValue = 0
        window.orderFrontRegardless()
        defer { window.close() }
        func going(_ wanted: Bool) async -> String? {
            let deadline = Date().addingTimeInterval(4)
            repeat {
                host.layoutSubtreeIfNeeded()
                try? await Task.sleep(nanoseconds: 100_000_000)
            } while (probes.conversation["going"].string != nil) != wanted && Date() < deadline
            return probes.conversation["going"].string
        }
        try? await Task.sleep(nanoseconds: 500_000_000)
        #expect(await going(false) == nil, "the turn's own line is in view")
        host.rootView = view(posts: 40)
        let said = try #require(await going(true), "out of view, what it is at stands at the end")
        #expect(said.hasSuffix(" · 正在记问题") && !said.contains("看进展"), "\(said)")
        host.rootView = view(posts: 40, detail: true)
        #expect(await going(false) == nil, "at the detail level the end says it anyway")
        host.rootView = view(posts: 40)
        #expect(await going(true) != nil)
        host.rootView = view(posts: 40, running: false)
        #expect(await going(false) == nil, "the turn is over")
    }

    /// A chat's running turn is in view, and folds once it is over: at the newest at once, and while the person reads further
    /// up only when they are back, so that what they read stays where it is.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func aTurnThatIsOverFoldsWhereNobodyReads() async throws {
        let page = SessionPage(40, live: true), target = SessionTarget.member("lead")
        defer { page.window.close() }
        try await page.opened()
        page.works(.running)
        await page.settleAtEnd()
        #expect(page.under(9010) != nil && page.below < 2, "its work is in view")
        page.works(.over)
        await page.settleAtEnd()
        #expect(page.under(9010) == nil && page.under(9031) != nil && page.below < 2, "over, it is its line and its reply: \(page.below)")

        page.works(.running)
        await page.settleAtEnd()
        try await RealWindow.swipe(page.chat, 300)
        await page.settle()
        #expect(!page.follows)
        let top = page.top, read = page.under(9010)
        page.works(.over)
        await page.settle()
        #expect(read != nil && page.under(9010) == read && abs(page.top - top) < 1, "what is read does not move: \(page.top), \(top)")
        try page.click(350, page.backAt)
        await page.settleAtEnd()
        #expect(page.under(9010) == nil && page.follows && page.below < 2, "back at the newest, it folds")

        // The person's own click stays.
        page.run.sessionOpen[target] = [SessionPage.turn: true]
        page.works(.over)
        await page.settleAtEnd()
        #expect(page.under(9010) != nil, "opened by hand")
    }

    /// A long reply read from further up stays as it is when its turn is over, whose line then goes, and when the next turn
    /// has said something, which leaves only the beginning of it; back at the newest, that is all there is.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func aLongReplyBeingReadStaysWhole() async throws {
        let page = SessionPage(40, live: true)
        defer { page.window.close() }
        try await page.opened()
        page.works(.replying)
        await page.settleAtEnd()
        try await RealWindow.swipe(page.chat, 300)
        await page.settle()
        #expect(!page.follows)
        let read = try #require(page.under(SessionPage.long)), whole = try #require(page.tall(SessionPage.long))
        for work in [SessionPage.Work.replied, .next] {
            page.works(work)
            await page.settle()
            #expect(page.under(SessionPage.long) == read, "\(work): \(page.under(SessionPage.long) ?? 0), \(read)")
        }
        try page.click(350, page.backAt)
        await page.settleAtEnd()
        let left = try #require(page.tall(SessionPage.long))
        #expect(page.follows && left < 200 && whole > 1000, "back at the newest, only its beginning: \(left) of \(whole)")
    }

    /// Where rows rush by only those in view are built; taken to one further up, it is there all the same.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func aConversationGoesToARowWhereRowsRushBy() async throws {
        let page = SessionPage(300, apart: 3)
        defer { page.window.close() }
        try await page.opened()
        for n in 1...2 {
            page.run.jump = RecordModel.Jump(target: .member("lead"), row: 151, n: n)
            await page.settle()
            #expect((0..<40).contains(page.under(151) ?? -1) && !page.follows, "time \(n): \(page.under(151) ?? -1) under the top")
            try page.click(350, page.backAt)
            await page.settle()
            #expect(page.follows && page.under(151) == nil)
        }
    }
}
