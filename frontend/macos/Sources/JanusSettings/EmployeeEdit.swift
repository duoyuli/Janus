import Foundation
import JanusBase
import JanusWire

/// A digital employee being changed: the record as saved and as it stands in the form, the picture
/// chosen, and what the server says of the draft. `AgentsStore` keeps one per employee, so what was
/// typed stays while the person looks at someone else; the sheet of a new one has its own.
@Observable @MainActor
package final class EmployeeEdit {
    enum Picture: Equatable {
        case unchanged
        case set(Data)
        case remove
    }

    package private(set) var original: JSON
    package var draft: JSON
    var picture = Picture.unchanged
    /// What the server says of the draft (`POST /api/employees/draft`): whether it may lead, its
    /// Agent's controls with the draft's values, and someone much like it.
    package var judged: JSON = .null
    var saving = false

    init(_ employee: JSON) {
        original = employee
        draft = employee
    }

    package var id: String { draft["id"].str }
    package var dirty: Bool { draft != original || picture != .unchanged }

    /// The record was read again: what was not changed here takes its new value, what was stays.
    func follow(_ now: JSON) {
        guard now != original else { return }
        var next = now
        for (key, mine) in draft.object where mine != original[key] { next[key] = mine }
        original = now
        draft = next
    }

    /// Saved, or let go: the form is the record again.
    func settle(_ now: JSON? = nil) {
        if let now { original = now }
        draft = original
        picture = .unchanged
    }

}

/// A digital employee's versions, shown in place of its form: the versions as listed and the one
/// opened (docs/domains/20261031-agents_and_employees.md#employee_history). Every word is the server's.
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
