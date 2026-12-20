import Foundation
import JanusBase

/// The digital employees a chat proposed and nobody has acted on yet, as the server has them
/// (`GET /api/chats/{id}/proposal`).
// @project-doc docs/domains/20261120-chats.md#proposed_employees
package struct Proposal: Equatable {
    /// Which proposal it is: the `employees.proposed` event that made it. Creating or declining names it,
    /// so a newer proposal is never acted on by mistake.
    package let id: JSON
    package let employees: [NumberedEmployee]
    /// The employees in groups, in the server's order (as the settings list digital employees):
    /// each group's title and its employees' numbers.
    package let groups: [(title: String, employees: [String])]
    /// As the server answered, for the end-to-end checks that compare it.
    let json: JSON
    /// Whether it changes saved digital employees, and whether it has new ones to create.
    package var changes: Bool { employees.contains { $0.change != nil } }
    package var creates: Bool { employees.contains { $0.change == nil } }

    package static func == (a: Proposal, b: Proposal) -> Bool { a.json == b.json }

    /// The server's answer; `nil` when it said none (`null`). Typed, so a chat that proposed
    /// nothing can never show「提议了 0 位数字员工」.
    package init?(_ j: JSON) {
        guard !j.isNull else { return nil }
        id = j["proposal"]
        employees = j["employees"].array.map(NumberedEmployee.init)
        groups = j["groups"].array.map { (title: $0["title"].str, employees: $0["employees"].strings) }
        json = j
    }
}

/// One proposed digital employee: a new one, or a change to a saved one (`change`).
package struct NumberedEmployee: Hashable {
    /// Its number in the proposal: what the person ticks.
    package let n: String
    package let name: String
    package let duty: String
    let group: String
    package let prompt: String
    package let initials: String
    package let color: String
    package let lead: Bool
    /// A digital employee already has its name: it starts unticked.
    package let existing: Bool
    /// What it changes on a saved digital employee; `nil` for a new one.
    package let change: ProposedChange?
    /// As proposed, for the person to change before creating it.
    package let draft: EmployeeDraft

    init(_ j: JSON) {
        n = j["n"].str
        name = j["name"].str
        duty = j["duty"].str
        group = j["group"].str
        prompt = j["prompt"].str
        initials = j["displayInitials"].str
        color = j["color"].truthy ? j["color"].str : "#64748b"
        lead = j["lead"].truthy
        existing = j["existing"].truthy
        change = j["change"].isNull ? nil : ProposedChange(j["change"])
        draft = EmployeeDraft(name: name, duty: duty, group: group, lead: lead, prompt: prompt, color: j["color"].str, initials: j["initials"].str)
    }
}

/// A proposed change to a saved digital employee, as the server has it: which one, what it changes
/// (`summary`, the server's words), whether it was deleted since (it starts unticked and cannot be
/// saved), and its instructions now when the change gives it others.
package struct ProposedChange: Hashable {
    let id: String
    package let summary: String
    package let gone: Bool
    package let wasPrompt: String?

    init(_ j: JSON) {
        id = j["id"].str
        summary = j["summary"].str
        gone = j["was"].isNull
        wasPrompt = j["fields"].strings.contains("instructions") ? j["was"]["prompt"].str : nil
    }
}

/// A proposed employee as the person changes it in the sheet: what goes back with Create
/// (`POST /api/chats/{id}/proposal`, `edits`), whole, for the server to check as it checked the
/// proposal. Its color and initials stay as proposed.
package struct EmployeeDraft: Hashable {
    package var name: String
    package var duty: String
    package var group: String
    package var lead: Bool
    package var prompt: String
    let color: String
    let initials: String

    package var json: JSON {
        ["name": JSON(name), "duty": JSON(duty), "group": JSON(group), "lead": JSON(lead), "prompt": JSON(prompt),
         "color": JSON(color), "initials": JSON(initials)]
    }
}
