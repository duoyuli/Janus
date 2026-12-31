import AppKit
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusBase
import JanusDesign
import JanusWire
import SwiftUI
import Testing

/// The conversation with the steward, a week of long replies in it.
@MainActor struct StewardConversationTests {
    fileprivate static func messages(_ n: Int) -> [JSON] {
        (0..<n).map { i in
            let text = i % 4 == 0 ? "第 \(i) 条" : "第 \(i) 条\n\n" + String(repeating: "- 登录流程已经合并，剩下 **两处** 要你确认。\n", count: 6 + i % 9)
            return ["id": JSON("m\(i)"), "kind": i % 4 == 0 ? "user" : "reply", "text": JSON(text), "day": JSON("第 \(i / 60) 天"), "at": "09:00"]
        }
    }

    /// The page in a window that is never put on screen.
    @MainActor fileprivate final class Page {
        let stores = AppStores.forTests()
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 720, height: 700), styleMask: [.titled], backing: .buffered, defer: false)
        let host = NSHostingView(rootView: AnyView(EmptyView()))

        init() {
            window.isReleasedWhenClosed = false
            window.contentView = host
        }

        func show(_ messages: [JSON], working: String? = nil, drafts: [JSON] = [], turns: Int = 40) async {
            let view: JSON = ["messages": .array(messages), "sources": [["id": "s"]], "talkable": true, "working": working.map { JSON($0) } ?? .null,
                              "projects": ["drafts": .array(drafts)]]
            host.rootView = AnyView(StewardConversation(store: stores.root, steward: stores.steward, view: view).frame(width: 720, height: 700)
                .janusLook().appEnvironment(stores.root.services))
            await settle(turns)
        }

        func settle(_ turns: Int = 40) async {
            for _ in 0..<turns { host.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(10)) }
        }

        /// The conversation's scroll view; the box has one too.
        var scroll: NSScrollView {
            func all(_ v: NSView) -> [NSScrollView] { ((v as? NSScrollView).map { [$0] } ?? []) + v.subviews.flatMap(all) }
            return all(host).max { ($0.documentView?.frame.height ?? 0) < ($1.documentView?.frame.height ?? 0) }!
        }
        /// How tall what is built is.
        var height: CGFloat { scroll.documentView!.frame.height }
        /// From the view's top to the end, which what is put in above does not change.
        var toEnd: CGFloat { height - scroll.contentView.bounds.minY }
        var below: CGFloat { height - scroll.contentView.bounds.maxY }

        func move(_ dy: CGFloat) async {
            let clip = scroll.contentView
            clip.scroll(to: NSPoint(x: 0, y: min(max(0, clip.bounds.minY + dy), max(0, height - clip.bounds.height))))
            scroll.reflectScrolledClipView(clip)
            await settle(6)
        }
    }

    /// Opening costs the same however long the conversation: only what is near its end is built.
    @Test func aLongConversationOpensAsAShortOneDoes() async {
        let page = Page(), long = Page(), all = Self.messages(400)
        await page.show(Array(all.suffix(40)))
        await long.show(all)
        #expect(long.height == page.height && long.height > 1400 && long.height < 3500, "\(long.height), \(page.height)")
        #expect(long.below < 1, "it opens at its end")
        for few in [0, 4] {
            let late = Page()
            await late.show(Array(all.prefix(few)))
            await late.show(all)
            #expect(late.height < 12000 && late.below < 1, "read after \(few): \(late.height), \(late.below) below")
        }
    }

    /// Going up, the messages before come in above without moving what is read, up to the first one; back
    /// at the end they are let go, and what is written there stays in view.
    @Test func olderMessagesComeInWithoutMovingWhatIsRead() async {
        let page = Page(), all = Self.messages(60)
        await page.show(all)
        let opened = page.height
        for _ in 0..<200 where page.scroll.contentView.bounds.minY > 0 {
            let was = page.toEnd, up = min(300, page.scroll.contentView.bounds.minY)
            await page.move(-300)
            #expect(abs(page.toEnd - was - up) < 1, "the view moved by \(page.toEnd - was - up)")
        }
        #expect(page.height > 3 * opened && page.scroll.contentView.bounds.minY == 0, "all of it: \(page.height)")
        await page.move(.greatestFiniteMagnitude)
        await page.settle()
        #expect(page.height < opened * 1.5 && page.below < 1, "let go: \(page.height), \(page.below)")
        await page.show(all, working: "正在看")
        #expect(page.below < 1, "at work: \(page.below)")
        await page.show(all + [["id": "new", "kind": "reply", "text": "看完了", "day": "第 9 天", "at": "10:00"]])
        await page.settle(60)
        #expect(page.below < 1, "a new one: \(page.below)")
        await page.show([])
        #expect(page.height <= 700, "cleared")
    }

    @Test func whatIsBuiltStartsNearTheEnd() {
        let m = Self.messages(10)
        #expect(StewardWindow.start(m, from: nil) == 6 && StewardWindow.start([], from: nil) == 0)
        #expect(StewardWindow.earlier(m, from: nil) == "m2" && StewardWindow.earlier(m, from: "m2") == "m0")
        #expect(StewardWindow.earlier(m, from: "m0") == "m0", "all are")
        #expect(StewardWindow.start(m, from: "gone") == 6, "one no longer there is as none")
        #expect(StewardWindow.held(m, from: nil, was: 9) == "m5" && StewardWindow.held(Array(m.prefix(5)), from: "gone", was: 4) == "m0", "a new message takes none away")
        #expect(StewardWindow.held(m, from: "m2", was: 9) == "m2" && StewardWindow.held([], from: "m2", was: 9) == nil)
        let many = Self.messages(400)
        #expect(StewardWindow.held(many, from: nil, was: 0) == nil && StewardWindow.held(many, from: "m0", was: 4) == nil, "many at once open as a long conversation does")
    }
}

extension RealWindow {
    /// The steward's page on screen, unseen and out of the pointer's way: what moves is drawn frame by frame, as
    /// for the person.
    @MainActor private static func stewardPage() -> StewardConversationTests.Page {
        let page = StewardConversationTests.Page()
        page.window.ignoresMouseEvents = true
        page.window.alphaValue = 0
        page.window.orderFrontRegardless()
        return page
    }

    /// How far up what is read went at each step, for a swipe that goes wrong to say what happened.
    @MainActor private struct Trail {
        let page: StewardConversationTests.Page
        var last: CGFloat, back: CGFloat = 0, most: CGFloat = 0, steps: [String] = []

        init(_ page: StewardConversationTests.Page) {
            self.page = page
            last = page.toEnd
        }

        mutating func step() {
            page.host.layoutSubtreeIfNeeded()
            // Pulled past the first one, the view springs back to it.
            let now = min(page.toEnd, page.height), moved = now - last
            (back, most, last) = (min(back, moved), max(most, moved), now)
            steps.append("\(Int(moved)) (\(Int(page.scroll.contentView.bounds.minY)) of \(Int(page.height)))")
        }

        var said: String { "went back down by \(-back), up by \(most) at most; each step (where the view's top was then): \(steps.suffix(80).joined(separator: ", "))" }
    }

    /// Swiped up, the older messages come in under the person's fingers: what is read goes down as far as
    /// they swiped, never back up, and never by the height of what came in. By small steps and by large ones, and
    /// while the view runs on by itself.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func swipingUpTheStewardReadsOnWithoutAJump() async throws {
        for (what, fingers, glide) in [("two steps", [200, 200], 0), ("slowly", Array(repeating: 24, count: 30), 0),
                                       ("flung", [40, 120, 220, 260], 40)] as [(String, [Int32], Int)] {
            let page = Self.stewardPage()
            defer { page.window.close() }
            await page.show(StewardConversationTests.messages(40))
            try #require(page.below < 1 && page.height > 1400)
            let opened = page.height
            var trail = Trail(page)
            for n in 0..<60 where page.scroll.contentView.bounds.minY > 0 {
                let was = trail.last, all = CGFloat(fingers.reduce(0, +))
                try await RealWindow.swipe(page.scroll, fingers: fingers, glide: glide) { trail.step() }
                let went = trail.last - was
                #expect((glide > 0 ? went > all + 200 : abs(went - all) < 2) || page.scroll.contentView.bounds.minY <= 0, "\(what), swipe \(n) went \(went) of \(all): \(trail.said)")
            }
            #expect(trail.back > -2 && trail.most < 700, "\(what): \(trail.said)")
            #expect(page.scroll.contentView.bounds.minY <= 0 && page.height > 3 * opened, "\(what), to the first one: \(page.height)")
        }
    }

    /// The same swiped as the conversation opens, however far it got: none of the swipe is lost.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func swipingUpAsTheStewardOpensLosesNoStep() async throws {
        for turns in 0..<8 {
            let page = Self.stewardPage()
            defer { page.window.close() }
            await page.show(StewardConversationTests.messages(60), turns: turns)
            page.host.layoutSubtreeIfNeeded()
            var trail = Trail(page)
            for _ in 0..<6 { try await RealWindow.swipe(page.scroll, 400) { trail.step() } }
            await page.settle(6)
            trail.step()
            #expect(trail.back > -2 && trail.most < 700, "\(turns) turns after it opened: \(trail.said)")
            #expect(abs(page.below - 2400) < 2, "\(turns) turns after it opened, \(page.below) up of 2400: \(trail.said)")
        }
    }

    /// What is said, and the draft that comes with an answer, is in view whole: in a conversation that grows
    /// past what is built at once, in one begun again, and in a long one that only just opened.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func whatTheStewardSaysComesIntoViewWhole() async throws {
        let draft: JSON = ["id": "d1", "code": "1", "at": "今天 09:00", "goal": "修好值班手册里的失效链接", "title": "修好值班手册里的失效链接",
                           "project": "handbook", "projectName": "handbook", "who": "project-hub", "whoName": "项目主控", "words": "值班手册里的旧链接也找人修一下"]
        func said(_ i: Int, lines: Int) -> JSON {
            let text = "第 \(i) 条" + (i % 2 == 1 ? "\n\n" + String(repeating: "- 还有一处要你确认。\n", count: lines) : "")
            return ["id": JSON("s\(i)"), "kind": i % 2 == 0 ? "user" : "reply", "text": JSON(text), "day": "今天", "at": "09:00"]
        }
        // How much each reply says moves where the fifth message finds the view: short of a view's height, at it, past it.
        for lines in [2, 8, 20] {
            let page = Self.stewardPage()
            defer { page.window.close() }
            let all = (0..<8).map { said($0, lines: lines) }
            for again in [false, true] {
                await page.show([])
                await page.show(Array(all.prefix(3)))
                for n in 4...8 {
                    let working = n % 2 == 1
                    await page.show(Array(all.prefix(n)), working: working ? "正在想" : nil)
                    #expect(page.height <= page.scroll.contentView.bounds.height || page.below < 1, "\(lines) lines, again \(again), message \(n): \(page.below) below")
                }
            }
            await page.show([])
            await page.show(Array(all.prefix(3)))
            await page.show(Array(all.prefix(4)), working: "正在想")
            await page.show(Array(all.prefix(5)), drafts: [draft])
            #expect(page.height <= page.scroll.contentView.bounds.height || page.below < 1, "\(lines) lines, with a draft: \(page.below) below")
        }
        let long = StewardConversationTests.messages(60)
        for turns in [0, 1, 3] {
            let page = Self.stewardPage()
            defer { page.window.close() }
            await page.show(long, turns: turns)
            await page.show(long + [said(1, lines: 6)], drafts: [draft])
            #expect(page.below < 1, "\(turns) turns after it opened: \(page.below) below")
        }
    }

    /// Reading far up, what is new takes the view to the end, and the draft the person asks to see is shown,
    /// whatever comes in above meanwhile.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func whatIsNewIsShownToWhoReadsFurtherUp() async throws {
        let page = Self.stewardPage(), all = StewardConversationTests.messages(60)
        let draft: JSON = ["id": "d1", "code": "1", "goal": "修好失效链接", "title": "修好失效链接", "project": "handbook", "projectName": "handbook"]
        defer { page.window.close() }
        await page.show(all)
        for n in 0..<4 {
            for _ in 0...(2 * n) { try await RealWindow.swipe(page.scroll, 400) }
            try #require(page.below > 300)
            await page.show(all + (0...n).map { ["id": JSON("new\($0)"), "kind": "reply", "text": "看完了", "day": "第 9 天", "at": "10:00"] }, turns: 60)
            #expect(page.below < 1, "message \(n): \(page.below) below")
        }
        // Going up from what is new, older messages come in and none of it takes the view back there.
        for _ in 0..<8 {
            let was = page.toEnd
            try await RealWindow.swipe(page.scroll, 400)
            await page.settle(6)
            #expect(page.toEnd > was + 100, "taken back to the new one by \(was + 400 - page.toEnd)")
        }
        await page.show(all, drafts: [draft], turns: 60)
        for _ in 0..<4 { try await RealWindow.swipe(page.scroll, 400) }
        // The hand is off the trackpad and on 「看看」.
        await page.settle()
        page.stores.steward.stewardPanels.draftSought = "d1"
        await page.settle(80)
        #expect(page.below < 1, "sought: \(page.below) below")
        // On its way to what is new, the view goes with the hand that swipes it.
        for _ in 0..<6 { try await RealWindow.swipe(page.scroll, 400) }
        await page.show(all, turns: 3)
        let was = page.below
        for _ in 0..<2 { try await RealWindow.swipe(page.scroll, 400) }
        await page.settle()
        #expect(page.below > was + 700, "swiped up on its way to the end: \(page.below) below, \(was) before")
    }
}
