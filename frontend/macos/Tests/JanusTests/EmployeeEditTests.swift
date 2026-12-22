import Foundation
@testable import JanusBase
@testable import JanusPeople
@testable import JanusSettings
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// A digital employee as it is changed in Settings: what was typed is kept apart from what is saved,
/// and stays while the person looks at someone else.
@MainActor
struct EmployeeEditTests {
    private let saved: JSON = ["id": "r", "name": "林舟", "duty": "写代码", "instructions": "先读测试"]

    @Test func anEditIsUnsavedUntilItIsSavedOrLetGo() {
        let edit = EmployeeEdit(saved)
        #expect(!edit.dirty)
        edit.draft["duty"] = "审代码"
        #expect(edit.dirty)
        edit.settle()
        #expect(!edit.dirty && edit.draft["duty"] == "写代码", "let go: the form is the record again")
        edit.picture = Data([1])
        #expect(edit.dirty, "a picture chosen is a change too")
        edit.settle(["id": "r", "name": "林舟", "duty": "审代码"])
        #expect(!edit.dirty && edit.draft["duty"] == "审代码")
    }

    /// The record changed elsewhere (the CLI, an upgrade): what is being typed stays, the rest follows.
    @Test func aRecordReadAgainKeepsWhatWasTyped() {
        let edit = EmployeeEdit(saved)
        edit.draft["duty"] = "审代码"
        edit.follow(["id": "r", "name": "林大舟", "duty": "写文档", "instructions": "先读测试"])
        #expect(edit.draft["duty"] == "审代码" && edit.draft["name"] == "林大舟" && edit.dirty)
        edit.settle()
        #expect(edit.draft["duty"] == "写文档", "let go: what is saved now, not what was when it opened")
    }

    @Test func eachEmployeeKeepsItsOwnEdit() {
        let agents = AppStores.forTests().agents
        let first = agents.edit(of: Employee(saved)), second = agents.edit(of: Employee(["id": "s", "name": "韩松"]))
        first.draft["name"] = "林大舟"
        #expect(agents.edit(of: Employee(saved)) === first && !second.dirty)
        // One page going away after the next came leaves the next on screen.
        agents.shows(first)
        agents.shows(second)
        agents.hides(first)
        #expect(agents.employeeEdit === second)
        agents.hides(second)
        #expect(agents.employeeEdit == nil)
    }

    /// The versions of whoever was looked at before, come late, do not take the place of those on screen.
    @Test func historyIsOfTheOneOnScreen() async {
        let agents = AppStores.forTests().agents
        await agents.openEmployee("s")
        agents.employeeHistory.list = .loaded(["versions": [["version": 2]]])
        await agents.loadEmployeeHistory("r")
        #expect(agents.employeeHistory.list.value != nil && agents.employeeHistory.list.problem == nil)
        await agents.loadEmployeeHistory("s")
        #expect(agents.employeeHistory.list.problem != nil, "their own is taken, here that it cannot be read")
    }

    /// Whoever can be picked is listed in the server's order; one archived is not.
    @Test func peopleAreListedInTheServersOrder() {
        let s = AppStores.forTests().root
        s.employees = [Employee(["id": "b", "name": "乙"]), Employee(["id": "old", "archived": true]), Employee(["id": "a", "name": "甲", "spare": true])]
        #expect(s.everyEmployee == [.employee("b"), .employee("a")])
        #expect(s.employees.map(\.spare) == [false, false, true])
    }
}
