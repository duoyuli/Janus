import Foundation
import JanusBase
import JanusWire

// A digital employee's versions: listed, one compared with the one before, one put back
// (docs/domains/20261031-agents_and_employees.md#employee_history). Every word is the server's.

/// The employee editor's history: whether it shows in place of the form, the versions as listed
/// and the one opened, held by the store so the end-to-end state reports what is drawn.
struct EmployeeHistory {
    var shown = false
    /// `GET /api/employees/{id}/history`: the versions, newest first.
    var list: Loadable<JSON> = .idle
    /// The version opened, and what it changed from the one before
    /// (`GET /api/employees/{id}/history/{version}`); none while the list shows.
    var opened: Int?
    var revision: Loadable<JSON> = .idle

    /// The version opened, once read, when it is not the current one: what 「恢复到这一版」 puts back.
    var restorable: Int? {
        guard let opened, let r = revision.value, r["current"].bool != true else { return nil }
        return opened
    }
}

extension AppStore {
    /// Show employee `id`'s history from its list.
    func showEmployeeHistory(_ id: String) async {
        employeeHistory = EmployeeHistory(shown: true, list: .loading)
        await loadEmployeeHistory(id)
    }

    func loadEmployeeHistory(_ id: String) async {
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await api.get("/api/employees/\(API.q(id))/history") }) {
            employeeHistory.list = read
        }
    }

    /// Open `version` of employee `id` in its history, or go back to the list with none.
    func openEmployeeVersion(_ id: String, _ version: Int?) async {
        employeeHistory.opened = version
        guard let version else { employeeHistory.revision = .idle; return }
        employeeHistory.revision = .loading
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await api.get("/api/employees/\(API.q(id))/history/\(version)") }),
           employeeHistory.opened == version {
            employeeHistory.revision = read
        }
    }

    /// Put `version` of employee `id` back: it is saved as a new version, and the editor showing
    /// the employee as it was closes.
    func restoreEmployee(_ id: String, version: Int) async {
        guard await mutate(.post, "/api/employees/\(API.q(id))/history/\(version)/restore", failed: L.text("恢复历史版本失败"),
                           then: { await self.loadSetup() }) != nil else { return }
        employeeHistory = EmployeeHistory()
        closeEmployeeEditor()
        show(L.text("已恢复到第 \(version) 版"))
    }
}
