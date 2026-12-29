import AppKit
@testable import JanusBase
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

/// What can be done to a digital employee and to a team preset from a list's row and from the page, and
/// deleting one from there.
@MainActor
struct PeopleMenuTests {
    /// The titles of a menu as AppKit shows it, a separator's empty.
    private func titles(_ menu: some View) -> [String] {
        let menu = NSHostingMenu(rootView: menu)
        menu.update()
        return menu.items.map(\.title)
    }

    private func employee(_ id: String, _ more: [String: JSON] = [:], runs: Int = 0) -> JSON {
        .object(["id": JSON(id), "name": JSON(id), "usage": ["runs30": JSON(runs)]].merging(more) { $1 })
    }

    @Test func eachMenuSaysWhatCanBeDone() {
        let stores = AppStores.forTests()
        let s = stores.root
        let rest = [L.text("导出为文件…"), "", L.text("删除…")]
        #expect(titles(EmployeeMenu(store: s, agents: stores.agents, employee: Employee(employee("a")))) == [L.text("试聊"), L.text("归档")] + rest)
        #expect(titles(EmployeeMenu(store: s, agents: stores.agents, employee: Employee(employee("a", ["archived": true])))) == [L.text("恢复")] + rest)
        // One that always stays offers neither 归档 nor 删除…; archived before, it can come back.
        #expect(titles(EmployeeMenu(store: s, agents: stores.agents, employee: Employee(employee("friend", ["fixed": true])))) == [L.text("试聊"), L.text("导出为文件…")])
        #expect(titles(EmployeeMenu(store: s, agents: stores.agents, employee: Employee(employee("friend", ["fixed": true, "archived": true])))) == [L.text("恢复"), L.text("导出为文件…")])
        #expect(titles(PresetMenu(store: s, preset: Preset(["id": "p", "name": "P"]))) == [L.text("修改…"), L.text("用它开始"), "", L.text("删除…")])
    }

    /// The page goes on to the next in the list as it is shown: by group, in the server's order, the
    /// archived ones last, within what the person asked the list for.
    @Test func thePageGoesOnToTheNextInTheList() {
        let stores = AppStores.forTests()
        let (s, agents) = (stores.root, stores.agents)
        s.employees = [employee("a"), employee("b", runs: 5), employee("c"), employee("old", ["archived": true])].map(Employee.init)
        s.servedEmployeeGroups = [["group": "研发", "employees": ["b", "a"]], ["group": "", "employees": ["c"]]]
        #expect(agents.shownEmployee?.id == "b", "the first in the list before anyone is chosen")
        #expect(["b", "a", "c"].map(agents.next(after:)) == ["a", "c", "old"])
        #expect(agents.next(after: "old") == "c", "the last one: the one before it")
        agents.filter.query = "c"
        #expect(agents.next(after: "c") == nil && agents.next(after: "a") == "c")
    }

    /// A default digital employee is found by its name in the other language too; one the person
    /// named has no other.
    @Test func aDefaultIsFoundByEitherName() {
        let stores = AppStores.forTests()
        stores.root.employees = [employee("a", ["name": "Yiming", "otherName": "张一鸣", "duty": "Leads"]), employee("b", ["name": "Boss"])].map(Employee.init)
        for (words, found) in [("张一", ["a"]), ("yim", ["a"]), ("lead", ["a"]), ("bos", ["b"]), ("雷", [])] {
            #expect(stores.root.employees.filter { $0.found(by: words) }.map(\.id) == found)
            #expect(["a", "b"].filter { stores.root.found(.employee($0), by: words) } == found)
        }
    }

    /// One still in use is not asked about: where it is used shows at once, in the server's words, with
    /// the buttons that go there, and nothing is sent.
    @Test func oneInUseSaysWhereBeforeAnythingIsAsked() async throws {
        let why: JSON = ["title": "「a」还在用，删不了", "fix": "团队预设「P」里有它。", "owner": "user", "actions": [
            ["label": "修改预设「P」", "to": ["kind": "open", "place": "preset", "item": "p"]],
            ["label": "去值班「看 CI」", "to": ["kind": "open", "place": "loops", "item": "w"]]]]
        let server = SetupServer(["employees": [employee("a", ["inUse": why])], "presets": [["id": "p", "name": "P"]], "projects": [["id": "w", "name": "W"]]])
        let stores = AppStores.forTests(API(replay: server))
        let s = stores.root
        await stores.agents.remove(Employee(employee("a")))
        let shown = try #require(s.problems.first)
        #expect(shown.title == "「a」还在用，删不了" && shown.actions.count == 2 && server.writes.isEmpty)
        await s.perform(shown.actions[0], of: shown)
        #expect(s.sheet?.id == "preset:p" && s.problems.isEmpty, "gone where it is put right")
        s.closeSheet()
        s.openSettings(.employees)
        await s.perform(shown.actions[1], of: shown)
        #expect(s.screen == .loops("w") && !s.showingSettings)
    }
}

/// A server with one setup, that keeps what it is asked to change.
private final class SetupServer: ServedReplay, @unchecked Sendable {
    private let setup: JSON
    private let lock = NSLock()
    private var wrote: [String] = []

    init(_ setup: JSON) { self.setup = setup }

    var writes: [String] { lock.withLock { wrote } }
    func answer(_ path: String) -> JSON { path.hasPrefix("/api/setup") ? setup : [:] }
    func wrote(_ method: String, _ path: String, _ body: JSON) { lock.withLock { wrote.append("\(method) \(path)") } }
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
