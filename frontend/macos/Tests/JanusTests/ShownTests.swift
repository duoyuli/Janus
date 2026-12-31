import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusDriver
@testable import JanusSession
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// What was done with the collaboration tools, as the server words it.
struct ShownTests {
    /// A line is pieces, those that lead somewhere among them; what it opens to is one of three kinds.
    @Test func aLineReadsWithItsPlaces() {
        let act = Shown.Act(["icon": "arrow.turn.up.right", "spans": [["text": "告诉「"], ["text": "改导出", "open": ["kind": "record", "id": "w1", "owner": "solo"]], ["text": "」："]],
                             "said": "表头也要", "tail": "排在它这一轮后面", "tone": "amber", "body": ["kind": "text", "text": "表头也要，旧文件不改"]])
        #expect(act.line == "告诉「改导出」：表头也要 · 排在它这一轮后面" && act.tone == .amber)
        #expect(act.spans.map(\.open) == [nil, .record(id: "w1", owner: .solo), nil])
        guard case .text("表头也要，旧文件不改")? = act.body else { Issue.record("its text"); return }
        #expect(Shown.Span(["text": "T2", "open": ["kind": "subtask", "id": "T2"]]).open == .subtask("T2"))
        #expect(Shown.Span(["text": "x", "open": ["kind": "later", "id": "x"]]).open == nil, "a place this app does not know is text")
        #expect(Shown.Act([:]).body == nil && Shown.Act([:]).tone == nil)
    }

    /// Work left going when what handed it out stops, each piece with its own Stop.
    @Test func whatGoesOnIsListed() {
        let act = Shown.Act(["icon": "stop", "spans": [["text": "停了「值班」"]], "body": ["kind": "work", "title": "还有 2 件在做", "items": [
            ["id": "w1", "owner": "solo", "title": "改导出", "state": ["text": "进行中", "tone": "blue"], "canStop": true, "told": "项目主控"],
            ["id": "w2", "owner": "run", "title": "对账", "state": ["text": "等你审批", "tone": "amber"]]]]])
        guard case .work(let title, let items)? = act.body else { Issue.record("the work"); return }
        #expect(title == "还有 2 件在做" && items.map(\.id) == ["w1", "w2"] && items.map(\.canStop) == [true, false] && items[0].told == "项目主控")
        #expect(items[1].ref.owner == .run && items[1].state == ("等你审批", .amber))
    }

    /// A question is answered with its own card, or with the card of the work it is of: never with another
    /// request that happens to have its key.
    @Test func aQuestionFindsTheCardThatAnswersIt() {
        let asked = Shown.Asked(["key": "q1", "code": "#4", "by": "lead", "you": true])
        let own = ServedCard(["key": "q1", "kind": "question"])
        let ofWork = ServedCard(["key": "w1/q1", "kind": "question", "of": ["id": "w1", "owner": "solo", "title": "改导出"]])
        let other = ServedCard(["key": "w1/q2", "kind": "question", "of": ["id": "w1", "owner": "solo", "title": "改导出"]])
        #expect(asked.asks(own) && asked.asks(ofWork) && !asked.asks(other))
        #expect(!Shown.Asked(["code": "#4"]).asks(ServedCard(["key": "", "kind": "question"])), "one without a key has no card")
        // Read once it is settled, it has no card, and still the face of who asked.
        #expect(Shown.Asked(["line": "小周问你", "face": ["id": "e1", "name": "小周"]]).face?.name == "小周" && asked.face == nil)
    }

    /// Where it was asked, a question that waits on the person is its card, or a line when that is over the
    /// composer; one left with the delivery is answered there and is still read where it was asked.
    @MainActor @Test func aQuestionIsAlwaysSeenWhereItWasAsked() {
        func place(delivered: Bool, docked: [String] = [], you: Bool = true) -> String {
            let st = Served.Record(["review": ["stage": "delivered", "full": .bool(delivered)], "cards": [["key": "q1", "kind": "decision", "title": "要不要发公告？"]]])
            return switch AskedRow.place(Shown.Asked(["key": "q1", "by": "lead", "you": .bool(you)]), in: st, docked: docked) {
            case .read: "read"
            case .here(let card): "here \(card.key)"
            case .docked(let card): "docked \(card.key)"
            }
        }
        #expect(place(delivered: false) == "here q1")
        #expect(place(delivered: false, docked: ["q1"]) == "docked q1")
        #expect(place(delivered: true) == "read" && place(delivered: false, you: false) == "read")
    }

    /// What was said and does not fit the line opens to all of it; what fits has nothing to open.
    @MainActor @Test func aLineTooNarrowForWhatWasSaidOpensToIt() async {
        let act = Shown.Act(["icon": "stop", "spans": [["text": "停下「"], ["text": "改导出", "open": ["kind": "record", "id": "w1", "owner": "solo"]], ["text": "」："]],
                             "said": "这个版本先不改导出，等表头定下来再说，免得做两遍", "tail": "之后还能接着做"])
        func arrow(in width: CGFloat) async -> (shown: Bool, taller: Bool) {
            let probes = DriverProbes()
            let doors = WorkDoors(store: AppStores.forTests().root, open: { _ in }, stop: { _, _ in })
            var height: CGFloat = 0
            let view = ActLine(act: act, doors: doors).onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            let size = CGSize(width: width, height: 300)
            let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            let host = NSHostingView(rootView: view.environment(\.probes, probes).frame(maxHeight: .infinity, alignment: .top))
            host.sizingOptions = []
            window.contentView = host
            func settle() async { for _ in 0..<6 { try? await Task.sleep(for: .milliseconds(5)); window.contentView?.layoutSubtreeIfNeeded() } }
            await settle()
            let (button, line) = (probes.buttons[act.line]?.values.first, height)
            button?.action()
            await settle()
            window.contentView = nil
            return (button != nil, height > line + 10)
        }
        let (narrow, wide) = (await arrow(in: 320), await arrow(in: 900))
        #expect(narrow.shown && narrow.taller, "\(narrow)")
        #expect(!wide.shown && !wide.taller, "\(wide)")
    }

    /// In a line, a question is its words and an approval without any the command.
    @Test func aLineSaysWhatIsAsked() {
        #expect(Shown.Asked(["text": "推到远端", "command": "git push"]).what == "推到远端")
        #expect(Shown.Asked(["command": "git push"]).what == "git push")
    }

    /// Only what the server says is Markdown is drawn as it: a command, a path or the person's own words are not.
    @Test func whatIsNotMarkdownIsSaidToBe() {
        #expect(Shown.Asked(["text": "重试几次？", "markdown": true]).markdown && !Shown.Asked(["text": "rm *_old*.csv"]).markdown)
        #expect(Post(["seq": 1, "kind": "rework", "text": "- I1：漏了", "markdown": true]).markdown && !Post(["seq": 2, "kind": "message", "text": "看 __init__.py"]).markdown)
    }

    /// Where there is no room for the whole line, the number of a subtask in it stays: the words after it are cut.
    @Test @MainActor func aSubtaskInALineKeepsItsNumber() throws {
        func drawn(_ id: String) throws -> Data {
            let act = Shown.Act(["icon": "arrowshape.turn.up.right", "spans": [["text": "Janus told it: upstream "], ["text": JSON(id), "open": ["kind": "subtask", "id": JSON(id)]], ["text": " is being reworked and may change"]]])
            let line = ActLine(act: act, doors: WorkDoors(store: AppStores.forTests().root, open: { _ in }, stop: { _, _ in }))
            return try #require(ImageRenderer(content: line.frame(width: 250)).nsImage?.tiffRepresentation)
        }
        let (one, again, other) = (try drawn("T1"), try drawn("T1"), try drawn("T4"))
        #expect(one == again && one != other)
    }

    /// A post is drawn as what it says it is; a card's subtasks past the first few wait for a click.
    @Test func aPostIsDrawnAsWhatItIs() {
        let merged = Post(["seq": 1, "kind": "merged", "by": "janus", "brought": ["title": "合并到了 main", "files": "改了 2 个文件", "undoLine": "想撤回，运行", "undo": "git revert a1"]])
        guard case .brought(let b)? = merged.drawn else { Issue.record("what was brought"); return }
        #expect(merged.kind == .merged && b.title == "合并到了 main" && b.undo == "git revert a1")
        let old = Post(["seq": 2, "kind": "result", "by": "dev", "title": "做完了 T1", "text": "好了"])
        #expect(old.drawn == nil && old.text == "好了", "one from before is its text")
        let critic = Post(["seq": 4, "kind": "result", "found": ["title": "没有发现新问题", "tone": "amber", "still": "之前的还在：I1", "resolved": "确认已经解决：I2"]])
        guard case .found(let f)? = critic.drawn else { Issue.record("what was found"); return }
        #expect(f.still == "之前的还在：I1" && f.resolved == "确认已经解决：I2" && f.tone == .amber)
        let many = Post(["seq": 3, "kind": "dispatch", "progress": "做完 1/6", "subtasks": [["id": "T1"], ["id": "T6", "folded": true, "again": "接着原来的会话"]]])
        #expect(many.progress == "做完 1/6" && many.subtasks.map(\.folded) == [false, true] && many.subtasks[1].again == "接着原来的会话")
    }
}

extension RealWindow {
    /// `view` in a window of its own at its real size, clicked as the person clicks it.
    @MainActor final class Clicked {
        let size: CGSize
        let window: NSWindow
        private(set) var height: CGFloat = 0

        init(_ view: some View, width: CGFloat, height: CGFloat = 400) {
            size = CGSize(width: width, height: height)
            window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = NSHostingView(rootView: view.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { [weak self] in self?.height = $0 }
                .frame(width: width, height: size.height, alignment: .top))
            window.makeKeyAndOrderFront(nil)
        }

        func settle() async {
            for _ in 0..<10 { window.contentView?.layoutSubtreeIfNeeded(); try? await Task.sleep(for: .milliseconds(30)) }
        }

        /// A click `x` from the left and `y` from the top.
        func click(_ x: CGFloat, _ y: CGFloat) throws {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] { try mouse(type, CGPoint(x: x, y: y)) }
        }

        /// The mouse at `at`, from the top left.
        func mouse(_ type: NSEvent.EventType, _ at: CGPoint) throws {
            window.sendEvent(try #require(NSEvent.mouseEvent(with: type, location: NSPoint(x: at.x, y: size.height - at.y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                             windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
        }

        /// What it looks like now.
        func picture() throws -> NSBitmapImageRep {
            let host = try #require(window.contentView)
            host.layoutSubtreeIfNeeded()
            let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
            host.cacheDisplay(in: host.bounds, to: rep)
            return rep
        }

        /// Whether a click `x` from the left turned a line over.
        func turned(_ x: CGFloat) async throws -> Bool {
            let before = height
            try click(x, 9)
            await settle()
            return abs(height - before) > 10
        }
    }

    /// A line that opens to more does so where it is clicked: on its words, on the room beside them, at its arrow.
    /// A place in it still opens what it names.
    @Test @MainActor func aLineOpensWhereverItIsClicked() async throws {
        let act = Shown.Act(["icon": "pencil", "spans": [["text": "改了 "], ["text": "T1", "open": ["kind": "subtask", "id": "T1"]], ["text": " 的结论："]], "said": "只导今年",
                             "body": ["kind": "change", "parts": [["label": "原来", "text": "全部导出"], ["label": "改成", "text": "只导今年"]]]])
        var went: [Shown.Open] = []
        let doors = WorkDoors(store: AppStores.forTests().root, open: { went.append($0) }, stop: { _, _ in })
        let line = Clicked(ActLine(act: act, doors: doors), width: 600)
        defer { line.window.close() }
        await line.settle()
        for (x, what) in [(5.0, "the arrow"), (24, "the icon"), (48, "its first words"), (130, "what was said"), (560, "the room beside them")] {
            let (opened, closed) = (try await line.turned(x), try await line.turned(x))
            #expect(opened && closed, "\(what): \(opened), \(closed)")
        }
        #expect(went.isEmpty)
        let link = try await line.turned(72)
        #expect(!link && went == [.subtask("T1")], "\(link), \(went)")
    }

    /// What was changed is said once where the line opens: under what it was and what it is.
    @Test @MainActor func aChangeIsSaidOnceWhereItsLineOpens() async throws {
        let now = String(repeating: "Exports only the current year. ", count: 6)
        let doors = WorkDoors(store: AppStores.forTests().root, open: { _ in }, stop: { _, _ in })
        func opened(_ said: String) async throws -> CGFloat {
            let act = Shown.Act(["icon": "pencil", "spans": [["text": "Revised: "]], "said": JSON(said), "body": ["kind": "change", "parts": [["label": "Before", "text": "All"], ["label": "Now", "text": JSON(now)]]]])
            let line = Clicked(ActLine(act: act, doors: doors), width: 420)
            defer { line.window.close() }
            await line.settle()
            #expect(try await line.turned(5))
            return line.height
        }
        #expect(try await opened(now) == opened("This year"))
    }

    /// With no other work to name, 「看改动」 begins where the lines above and below it do.
    @Test @MainActor func aMergeWithNoWorkToNameKeepsItsEdge() async throws {
        var seen = 0
        let doors = WorkDoors(store: AppStores.forTests().root, open: { _ in }, stop: { _, _ in })
        let brought = Shown.Brought(["title": "Janus 提交到了 main", "why": "验收通过", "undoLine": "想撤回，运行", "undo": "git revert a1"])
        let card = Clicked(BroughtCard(brought: brought, doors: doors, changes: { seen += 1 }), width: 500)
        defer { card.window.close() }
        await card.settle()
        // The card's side, the room its symbol takes, and a little into the first letter.
        for y in stride(from: 4, to: card.height, by: 4) { try card.click(16 + 28 + 4, y) }
        await card.settle()
        #expect(seen > 0)
    }
}
