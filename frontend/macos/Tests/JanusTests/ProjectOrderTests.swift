import AppKit
@testable import JanusBase
@testable import JanusDriver
@testable import JanusShell
@testable import JanusState
@testable import JanusSteward
@testable import JanusWire
import SwiftUI
import Testing

/// The person's order of the projects: moved at once here, by the server's own rule.
@MainActor
struct ProjectOrderTests {
    static func side(_ ids: String, _ api: API) -> AppStores {
        let s = AppStores.forTests(api)
        s.root.sidebar = view(ids)
        s.sidebar.grouping = .project
        for id in s.sidebar.folded { s.sidebar.fold(id) }
        return s
    }

    static func view(_ ids: String) -> SidebarView {
        SidebarView(PlacingServer.json(ids))
    }

    static func ids(_ s: AppStores) -> String { s.root.sidebar.projects.map(\.id).joined() }

    /// The cases of the server's `a_project_lands_by_its_neighbours`.
    @Test func aProjectLandsByItsNeighbours() {
        func to(_ id: String, _ after: String?, _ before: String?) -> String? {
            ProjectSpot(after: after, before: before).moving(id, in: ["a", "b", "c", "d"])?.joined()
        }
        #expect(to("a", "b", "c") == "bacd" && to("d", nil, "a") == "dabc" && to("a", "d", nil) == "bcda" && to("b", "a", "c") == "abcd")
        #expect(to("a", "gone", "d") == "bcad" && to("a", "d", "b") == "bcda")
        #expect(to("c", nil, "gone") == "cabd" && to("a", "gone", nil) == "bcda")
        #expect(to("gone", "a", nil) == nil && to("a", "gone", "gone too") == nil && to("a", "a", "a") == nil && to("a", nil, nil) == nil)
        #expect(ProjectSpot(gap: 0, of: ["a", "b"]) == .init(after: nil, before: "a") && ProjectSpot(gap: 1, of: ["a", "b"]) == .init(after: "a", before: "b"))
        #expect(ProjectSpot(gap: 2, of: ["a", "b"]) == .init(after: "b", before: nil))
    }

    /// While the server has not answered, a list read meanwhile, still in the order from before, shows the move
    /// made; a project that came or went since stays come or gone. Not taken, the move goes back, and only it.
    @Test func aMoveShowsAtOnceAndGoesBackWhenItIsNotTaken() {
        var moves = ProjectMoves()
        let show = { (m: ProjectMoves, ids: String) in m.on(Self.view(ids)).projects.map(\.id).joined() }
        moves.add("c", to: .init(after: nil, before: "a"), from: ["a", "b", "c"])
        moves.add("a", to: .init(after: "b", before: nil), from: ["c", "a", "b"])
        #expect(show(moves, "abc") == "cba" && show(moves, "nabc") == "ncba" && show(moves, "ac") == "ca")
        var refused = moves
        refused.answered(nil)
        #expect(refused.again(on: Self.view("cba")).projects.map(\.id) == ["b", "a", "c"], "the second still stands")
        moves.answered(["c", "a", "b"])
        #expect(show(moves, "cab") == "cba")
        moves.answered(["c", "b", "a"])
        #expect(show(moves, "cba") == "cba" && show(moves, "abc") == "abc", "nothing is held over what the server says")
    }

    @Test func aMoveTheServerDoesNotTakeGoesBack() async {
        let s = Self.side("abc", API(base: URL(string: "http://127.0.0.1:9")!))
        let sent = s.root.place(project: "c", at: .init(after: nil, before: "a"))
        #expect(Self.ids(s) == "cab")
        #expect(await sent.value == false)
        #expect(Self.ids(s) == "abc")
        #expect(s.root.problems.contains { $0.context == L.text("移动项目失败") })
    }

    /// One place at a time, not past an end, not by state; ⌘Z and ⇧⌘Z go back and forth, and what it was next
    /// to being gone moves nothing.
    @Test func movesByOneAndBack() async throws {
        let server = PlacingServer("abc")
        let s = Self.side("abc", API(replay: server)), model = s.sidebar
        let undo = UndoManager()
        model.undo = undo
        #expect(!model.canMove("a", by: -1) && !model.canMove("c", by: 1) && model.canMove("a", by: 1))
        model.move("a", by: 1)
        #expect(Self.ids(s) == "bac" && undo.undoActionName == L.text("移动项目"))
        model.move("a", by: 1)
        #expect(Self.ids(s) == "bca")
        undo.undo()
        #expect(Self.ids(s) == "bac")
        undo.redo()
        #expect(Self.ids(s) == "bca")
        undo.undo(); undo.undo()
        #expect(Self.ids(s) == "abc")
        _ = await s.root.projectMoves.sending?.value
        #expect(server.placed == ["a b-c", "a c-", "a b-c", "a c-", "a b-c", "a -b"] && server.ids == "abc" && Self.ids(s) == "abc")
        undo.redo(); undo.redo()
        _ = await s.root.projectMoves.sending?.value
        s.root.sidebar = Self.view("a")
        undo.undo()
        #expect(Self.ids(s) == "a" && s.root.toast == L.text("原来旁边的项目已经不在了，没有移动"))
        s.root.sidebar = Self.view("abc")
        model.grouping = .state
        #expect(!model.canMove("a", by: 1))
        model.grouping = .project
    }

    /// The list as the pointer goes over it: the one dragged stays under it, whatever stood open above, and
    /// the line is where it would land.
    @Test func theLineIsWhereItLands() {
        var ids = ["a", "b", "c", "d"]
        // 「c」 pressed at 300, under what stands open in 「a」 and 「b」.
        let drag = ProjectDrag("c", from: 300, at: CGPoint(x: 40, y: 310), height: 600, order: { ids }, giveUp: {})
        defer { drag.end() }
        #expect(drag.top + 2 * ProjectDrag.row + ProjectHead.gap == 300 && drag.gap == 2, "where it is")
        drag.move(to: CGPoint(x: 40, y: 310 - 40))
        #expect(drag.gap == 1 && drag.line == drag.top + ProjectDrag.row + 3)
        drag.move(to: CGPoint(x: 40, y: 40))
        #expect(drag.gap == 0 && drag.line == drag.top + 3)
        drag.move(to: CGPoint(x: 40, y: 560))
        #expect(drag.gap == 3 && drag.line == drag.top + 4 * ProjectDrag.row + 3)
        ids = ["a", "c"]
        #expect(drag.gap == 1, "others went meanwhile")
        ids = ["a"]
        #expect(drag.gap == 1 && drag.line > 0, "it went itself")
    }
}

extension RealWindow {
    /// At the edge of the room the list moves on, to its end and no further.
    /// Here for its turn alone: as long as one is dragged, Esc is that one's, in every window.
    @Test @MainActor func theListMovesOnAtTheEdge() async {
        let ids = (0..<30).map(String.init)
        let drag = ProjectDrag("0", from: 6, at: .zero, height: 400, order: { ids }, giveUp: {})
        defer { drag.end() }
        func reached(_ done: () -> Bool) async {
            let until = ContinuousClock.now + .seconds(20)
            while !done(), ContinuousClock.now < until { try? await Task.sleep(for: .milliseconds(10)) }
        }
        drag.move(to: CGPoint(x: 40, y: 398))
        let end = 400 - 30 * ProjectDrag.row - ProjectHead.gap
        await reached { drag.top == end }
        #expect(drag.top == end && drag.gap == 29 && drag.line < 400, "the line shows")
        drag.move(to: CGPoint(x: 40, y: 200))
        let still = drag.top
        try? await Task.sleep(for: .milliseconds(60))
        #expect(drag.top == still)
        drag.move(to: CGPoint(x: 40, y: 2))
        await reached { drag.top == 0 }
        #expect(drag.top == 0 && drag.gap == 0)
    }

    /// The mouse on the sidebar's list: a click opens the project, a small tremble is one, a drag moves it and
    /// opens nothing, wherever it is let go; Esc, the project gone and grouping by state give it up.
    @Test @MainActor func aProjectIsDraggedByItsName() async throws {
        let server = PlacingServer("abcd"), probes = DriverProbes()
        let s = ProjectOrderTests.side("abcd", API(replay: server)), model = s.sidebar
        s.root.open(.inbox)
        let shown = Clicked(HStack(spacing: 0) { Sidebar(stores: s); Color.clear }.environment(\.probes, probes), width: 500, height: 520)
        defer { shown.window.close() }
        await shown.settle()
        let ids = { ProjectOrderTests.ids(s) }
        // The list is measured from the top of the window, the mouse from under its title bar.
        let bar = shown.window.frame.height - shown.size.height
        func place(_ id: String) throws -> CGPoint { CGPoint(x: probes.list.minX + 150, y: probes.list.minY - bar + (try #require(model.heads[id])).midY) }

        let a = try place("a"), c = try place("c")
        try shown.mouse(.leftMouseDown, a); try shown.mouse(.leftMouseDragged, CGPoint(x: a.x + 1, y: a.y + 1)); try shown.mouse(.leftMouseUp, CGPoint(x: a.x + 1, y: a.y + 1))
        await shown.settle()
        #expect(s.root.screen == .project("a") && ids() == "abcd", "a click with a tremble")

        s.root.open(.inbox)
        await shown.settle()
        func drag(_ from: CGPoint, by y: CGFloat) async throws {
            try shown.mouse(.leftMouseDown, from)
            for i in 1...6 { try shown.mouse(.leftMouseDragged, CGPoint(x: from.x, y: from.y + y * CGFloat(i) / 6)); try? await Task.sleep(for: .milliseconds(20)) }
        }
        // The names alone are 40 apart: up over 「b」.
        try await drag(c, by: -45)
        #expect(model.drag?.id == "c" && model.drag?.gap == 1)
        try shown.mouse(.leftMouseUp, CGPoint(x: c.x, y: c.y - 45))
        await shown.settle()
        #expect(ids() == "acbd" && model.drag == nil && s.root.screen == .inbox)

        // Let go where it was pressed, it is no click.
        let d = try place("d")
        try await drag(d, by: -45)
        try shown.mouse(.leftMouseDragged, d); try shown.mouse(.leftMouseUp, d)
        await shown.settle()
        #expect(ids() == "acbd" && s.root.screen == .inbox)

        try await drag(d, by: -90)
        #expect(model.drag != nil)
        NSApp.sendEvent(try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: shown.window.windowNumber, context: nil,
                                                      characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53)))
        #expect(model.drag == nil)
        try shown.mouse(.leftMouseDragged, CGPoint(x: d.x, y: d.y - 120)); try shown.mouse(.leftMouseUp, CGPoint(x: d.x, y: d.y - 120))
        await shown.settle()
        #expect(ids() == "acbd" && model.drag == nil, "Esc")

        try await drag(d, by: -90)
        server.ids = "acb"
        s.root.sidebar = ProjectOrderTests.view("acb")
        await shown.settle()
        #expect(model.drag == nil, "deleted meanwhile")
        try shown.mouse(.leftMouseUp, CGPoint(x: d.x, y: d.y - 90))
        await shown.settle()
        #expect(ids() == "acb")

        try await drag(try place("b"), by: -45)
        model.grouping = .state
        await shown.settle()
        #expect(model.drag == nil, "by state")
        try shown.mouse(.leftMouseUp, a)
        model.grouping = .project
        await shown.settle()
        #expect(ids() == "acb")
        // And the next press is one again.
        try shown.click(a.x, a.y)
        await shown.settle()
        #expect(s.root.screen == .project("a"))
    }

    /// More projects than fit: the list that closed up stays in its room, and what is above it is as it was.
    @Test @MainActor func aLongListStaysInItsRoomWhileDragged() async throws {
        let ids = "abcdefghijklmnopqrst", probes = DriverProbes()
        let s = ProjectOrderTests.side(ids, API(replay: PlacingServer(ids))), model = s.sidebar
        s.root.open(.inbox)
        let shown = Clicked(HStack(spacing: 0) { Sidebar(stores: s); Color.clear }.environment(\.probes, probes), width: 500, height: 520)
        defer { shown.window.close() }
        await shown.settle()
        let above = probes.list.minY - (shown.window.frame.height - shown.size.height)
        func top() throws -> [NSColor?] {
            let picture = try shown.picture(), scale = CGFloat(picture.pixelsHigh) / shown.size.height
            var seen: [NSColor?] = []
            for y in stride(from: CGFloat(2), to: above - 4, by: 2) {
                for x in stride(from: CGFloat(4), to: 180, by: 2) { seen.append(picture.colorAt(x: Int(x * scale), y: Int(y * scale))) }
            }
            return seen
        }
        let before = try top(), a = CGPoint(x: probes.list.minX + 150, y: above + (try #require(model.heads["a"])).midY)
        #expect(Set(before).count > 1)
        try shown.mouse(.leftMouseDown, a)
        for y in stride(from: 10.0, through: 120, by: 10) { try shown.mouse(.leftMouseDragged, CGPoint(x: a.x, y: a.y + y)); try? await Task.sleep(for: .milliseconds(20)) }
        await shown.settle()
        let during = try top()
        #expect(model.drag?.id == "a" && during == before)
        try shown.mouse(.leftMouseUp, CGPoint(x: a.x, y: a.y + 120))
        await shown.settle()
    }
}

extension RealWindow {
    /// The sidebar and the steward's page undo in one row: ⌘Z takes back what was done last, whichever it was, one at
    /// a time and nothing that is out of sight. Nothing here comes with an event, as an answer of the server does not.
    @Test @MainActor func undoingGoesByWhatWasDoneLast() async throws {
        let server = PlacingServer("abc")
        let s = ProjectOrderTests.side("abc", API(replay: server)), steward = s.steward
        s.root.open(.steward)
        s.root.stewardTab = .followUps
        let shown = Clicked(HStack(spacing: 0) { Sidebar(stores: s); Color.clear.undoesFollowUps(steward) }, width: 500, height: 520)
        defer { shown.window.close() }
        await shown.settle()
        let undo = try #require(shown.window.undoManager), ids = { ProjectOrderTests.ids(s) }
        func settle(_ id: String) async { steward.settled(id, as: .deleted, in: steward.shownTab); await shown.settle() }
        func back() async { undo.undo(); await shown.settle() }

        await settle("b1")
        s.sidebar.move("a", by: 1)
        #expect(ids() == "bac" && undo.undoActionName == L.text("移动项目"))
        await back()
        #expect(ids() == "abc" && server.undone == [] && undo.undoActionName == L.text("删除跟进"))
        await back()
        #expect(server.undone == ["b1"] && !undo.canUndo)

        s.sidebar.move("a", by: 1)
        await settle("b2")
        await settle("b3")
        await back()
        #expect(ids() == "bac" && server.undone == ["b1", "b3"])
        await back()
        #expect(ids() == "bac" && server.undone == ["b1", "b3", "b2"])
        await back()
        #expect(ids() == "abc" && !undo.canUndo)
        undo.redo()
        #expect(ids() == "bac", "a move can be done again")

        // The notice took it back: ⌘Z goes on to what was done before it.
        await settle("b4")
        await steward.undoFollowUps("b4")
        await shown.settle()
        await back()
        #expect(ids() == "abc" && server.undone.filter { $0 == "b4" }.count == 1)

        // Out of sight, it is not taken back; the move still is.
        s.sidebar.move("a", by: 1)
        await settle("b5")
        s.root.stewardTab = .wiki
        await shown.settle()
        await back()
        #expect(ids() == "abc" && !server.undone.contains("b5") && !undo.canUndo)
        steward.settled("b6", as: .deleted, in: .followUps)
        await shown.settle()
        #expect(!undo.canUndo, "the answer came once the tab was left")

        // The same for the order of the projects.
        s.root.stewardTab = .followUps
        await shown.settle()
        await settle("b7")
        s.sidebar.move("a", by: 1)
        s.sidebar.grouping = .state
        await shown.settle()
        await back()
        #expect(ids() == "bac" && server.undone.last == "b7")
        s.sidebar.grouping = .project
        s.sidebar.move("a", by: 1)
        await settle("b8")
        s.root.showingSettings = true
        await shown.settle()
        #expect(!undo.canUndo && !undo.canRedo, "under the settings")
    }
}

/// A server with these projects that takes every move, and keeps which it was asked.
final class PlacingServer: ServedReplay, @unchecked Sendable {
    var ids: String
    private(set) var placed: [String] = []
    /// The batches of follow-ups taken back.
    private(set) var undone: [String] = []
    init(_ ids: String) { self.ids = ids }

    static func json(_ ids: String) -> JSON { ["projects": .array(ids.map { ["id": JSON(String($0)), "name": JSON("项目\($0)"), "records": []] })] }

    func answer(_ path: String) -> JSON { path == "/api/sidebar" ? Self.json(ids) : [:] }
    func wrote(_ method: String, _ path: String, _ body: JSON) {
        if path.hasPrefix("/api/steward/follow-ups/settle/") { undone.append(String(path.split(separator: "/")[4])) }
        guard path.hasSuffix("/place") else { return }
        let id = String(path.split(separator: "/")[2]), spot = ProjectSpot(after: body["after"].string, before: body["before"].string)
        placed.append("\(id) \(spot.after ?? "")-\(spot.before ?? "")")
        ids = spot.moving(id, in: ids.map(String.init))?.joined() ?? ids
    }
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
