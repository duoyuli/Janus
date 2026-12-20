import Foundation
import JanusBase
import JanusWire

// A digital employee's versions: listed, one compared with the one before, one put back
// (docs/domains/20261031-agents_and_employees.md#employee_history). Every word is the server's.

/// The employee editor's history: whether it shows in place of the form, the versions as listed
/// and the one opened, held by the store so the end-to-end state reports what is drawn.
package struct EmployeeHistory {
    package var shown = false
    /// `GET /api/employees/{id}/history`: the versions, newest first.
    package var list: Loadable<JSON> = .idle
    /// The version opened, and what it changed from the one before
    /// (`GET /api/employees/{id}/history/{version}`); none while the list shows.
    package var opened: Int?
    package var revision: Loadable<JSON> = .idle

    /// The version opened, once read, when it is not the current one: what 「恢复到这一版」 puts back.
    var restorable: Int? {
        guard let opened, let r = revision.value, r["current"].bool != true else { return nil }
        return opened
    }
}
