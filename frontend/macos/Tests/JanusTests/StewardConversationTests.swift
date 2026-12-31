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

        func show(_ messages: [JSON], working: String? = nil) async {
            let view: JSON = ["messages": .array(messages), "sources": [["id": "s"]], "talkable": true, "working": working.map { JSON($0) } ?? .null]
            host.rootView = AnyView(StewardConversation(store: stores.root, steward: stores.steward, view: view).frame(width: 720, height: 700)
                .janusLook().appEnvironment(stores.root.services))
            await settle()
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
    }

    /// What the person scrolled while more came in above is not taken back.
    @Test func whatComesInAboveLeavesTheViewWhereItIsNow() {
        func seen(_ height: CGFloat, _ top: CGFloat) -> StewardWindow.Seen { .init(height: height, view: 700, top: top) }
        #expect(seen(3000, 500).kept(from: seen(2000, 500)) == 1500)
        #expect(seen(3000, 460).kept(from: seen(2000, 500)) == 1460, "scrolled up 40 meanwhile")
        #expect(seen(3000, 2300).kept(from: seen(2000, 1300)) == nil, "gone along by itself, at the end")
        #expect(seen(3000, 2300).kept(from: seen(2000, 500)) == 1500, "taken to the end")
    }
}

extension RealWindow {
    /// Swiped up, the older messages come in under the person's fingers: what is read goes down as far as
    /// they swiped, never back up, and never by the height of what came in.
    @Test(.disabled(if: screenLocked, "屏幕已锁定或显示器睡着：窗口没有显示周期，无法检查真实窗口的滚动"))
    @MainActor func swipingUpTheStewardReadsOnWithoutAJump() async throws {
        let page = StewardConversationTests.Page()
        page.window.ignoresMouseEvents = true
        page.window.alphaValue = 0
        page.window.orderFrontRegardless()
        defer { page.window.close() }
        await page.show(StewardConversationTests.messages(60))
        try #require(page.below < 1 && page.height > 1400)
        let opened = page.height
        var last = page.toEnd, back: CGFloat = 0, most: CGFloat = 0
        for _ in 0..<60 where page.scroll.contentView.bounds.minY > 0 {
            try await RealWindow.swipe(page.scroll, 400) {
                page.host.layoutSubtreeIfNeeded()
                // Pulled past the first one, the view springs back to it.
                let now = min(page.toEnd, page.height), moved = now - last
                (back, most, last) = (min(back, moved), max(most, moved), now)
            }
        }
        #expect(back > -2, "went back down by \(-back)")
        #expect(most < 700, "jumped by \(most)")
        #expect(page.scroll.contentView.bounds.minY <= 0 && page.height > 3 * opened, "to the first one: \(page.height)")
    }
}
