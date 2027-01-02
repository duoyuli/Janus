import AppKit
import JanusBase
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

// The lines of a diff, drawn many to a view: how many are built, and what one of them takes.

extension RealWindow {
    /// A diff of thousands of lines builds only those seen, and is as tall as its lines are: with things of unequally
    /// many views in it the lazy list built every line to count them, at each step, and took itself for a hundred times taller.
    @Test @MainActor func aLongDiffIsAsTallAsItsLines() async throws {
        let review = DiffReview(run: RecordModel(id: "r", owner: .run, store: testStore), output: Output(["kind": "run_changes", "path": "/a.diff"]))
        let hunks: [JSON] = (0..<100).map { h in
            let lines: [JSON] = (0..<30).map { n in
                let id = JSON(h * 30 + n), kind: JSON = n % 3 == 0 ? "added" : "context"
                return ["id": id, "kind": kind, "text": "value", "new": id]
            }
            return ["id": JSON(h), "header": "@@ -1,30 +1,30 @@", "lines": .array(lines)]
        }
        review.list = .loaded(DiffList(["files": [["id": 0, "path": "a.py", "added": 1000, "removed": 0, "lines": 3000, "hunks": .array(hunks)]], "total": 1, "matched": 1]))
        // Nothing is waited for: the view asks the service for the diff again, and there is none here.
        let content = NSHostingView(rootView: DiffReviewView(run: review.run, review: review) { EmptyView() }.frame(width: 700, height: 500))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 500), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = content
        defer { window.close() }
        content.layoutSubtreeIfNeeded()
        let scroll = try #require(find(NSScrollView.self, in: content).first)
        func step() {
            scroll.contentView.scroll(to: NSPoint(x: 0, y: scroll.contentView.bounds.minY + 30))
            scroll.reflectScrolledClipView(scroll.contentView)
            CATransaction.flush()
        }
        for _ in 0..<60 { step() }
        let tall = scroll.documentView?.frame.height ?? 0
        #expect((3000 * 12...3000 * 30).contains(tall), "\(tall)")
        let built = find(DiffLinesView.self, in: content).count
        #expect((1...20).contains(built), "\(built) of 300 blocks there for a view of 500 points")
        #expect(find(DiffLinesView.self, in: content).allSatisfy { $0.lines.count <= DiffLines.most })
    }

    /// A line of a diff takes what the person does to it: the pointer over it, a click and the keys to write on it, a
    /// right click to copy it, VoiceOver. Nothing of it can be written on once no one hears it.
    @Test @MainActor func aLineOfADiffIsClickedCopiedAndRead() async throws {
        let long = String(repeating: "words that wrap ", count: 20)
        let said: [JSON] = [["id": 7, "kind": "context", "text": "one", "old": 1, "new": 1], ["id": 8, "kind": "removed", "text": JSON(long), "old": 2], ["id": 9, "kind": "added", "text": "three", "new": 2]]
        let lines = try #require(DiffFile(["hunks": [["lines": .array(said)]]]).hunks?.first).lines
        let heard = Heard()
        func view(_ comments: Bool) -> some View {
            DiffLines(lines: lines, comment: comments ? { heard.said.append("write \($0)") } : nil) { heard.said.append("copy \($0)") }
        }
        let window = await shown(VStack(spacing: 0) { view(true); Spacer(minLength: 0) }, NSSize(width: 400, height: 300))
        defer { window.close() }
        let content = try #require(window.contentView), block = try #require(find(DiffLinesView.self, in: content).first)
        let read = try #require(block.accessibilityChildren() as? [NSAccessibilityElement])
        #expect(read.map { $0.accessibilityLabel() } == ["1   one", "2 − \(long)", "2 + three"])
        #expect(read.allSatisfy { $0.accessibilityRole() == .button })
        let tall = read.map { $0.accessibilityFrame().height }
        #expect(tall[1] > tall[0] * 3 && tall[0] == tall[2], "the long line wraps: \(tall)")
        #expect(block.frame.height == tall.reduce(0, +), "and the block is as tall as its lines")

        func middle(_ n: Int) -> NSPoint { window.convertPoint(fromScreen: NSPoint(x: read[n].accessibilityFrame().midX, y: read[n].accessibilityFrame().midY)) }
        func mouse(_ type: NSEvent.EventType, _ n: Int) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: middle(n), modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        }
        block.updateTrackingAreas()
        #expect(block.toolTip != nil && block.trackingAreas.filter { $0.owner === block && $0.options.contains(.mouseMoved) }.count == 1, "\(block.trackingAreas): told of the pointer, a tooltip there or not")
        block.mouseMoved(with: try mouse(.mouseMoved, 2))
        #expect(block.lit == 2)
        block.mouseDown(with: try mouse(.leftMouseDown, 1))
        block.mouseUp(with: try mouse(.leftMouseUp, 1))
        block.mouseDown(with: try mouse(.leftMouseDown, 1))
        block.mouseUp(with: try mouse(.leftMouseUp, 2))
        #expect(heard.said == ["write 8"], "let go on another line, it is no click")
        let menu = try #require(block.menu(for: try mouse(.rightMouseDown, 2)))
        #expect(menu.items.map(\.title) == [L.text("复制这一行")])
        menu.performActionForItem(at: 0)
        #expect(read[0].accessibilityPerformPress())
        func key(_ code: UInt16) throws {
            block.keyDown(with: try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: code)))
        }
        try key(125)
        try key(125)
        try key(49)
        try key(126)
        try key(36)
        #expect(heard.said == ["write 8", "copy three", "write 7", "write 9", "write 8"])

        window.contentView = NSHostingView(rootView: view(false))
        window.contentView?.layoutSubtreeIfNeeded()
        let deaf = try #require(window.contentView.flatMap { find(DiffLinesView.self, in: $0).first })
        heard.said = []
        deaf.mouseDown(with: try mouse(.leftMouseDown, 0))
        deaf.mouseUp(with: try mouse(.leftMouseUp, 0))
        let plain = try #require(deaf.accessibilityChildren() as? [NSAccessibilityElement])
        #expect(!plain[0].accessibilityPerformPress() && plain[0].accessibilityRole() == .staticText && !deaf.acceptsFirstResponder && heard.said.isEmpty)
    }
}
