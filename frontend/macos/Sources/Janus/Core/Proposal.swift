import Foundation

/// The digital employees a chat proposed and nobody has acted on yet, as the server has them
/// (`GET /api/runs/{id}/proposal`).
// @project-doc docs/domains/20261120-chats.md#proposed_employees
struct Proposal: Equatable {
    /// Which proposal it is: the `roles.proposed` event that made it. Creating or declining names it,
    /// so a newer proposal is never acted on by mistake.
    let id: JSON
    let roles: [ProposedRole]
    /// The employees in groups, in the server's order (as the settings list digital employees):
    /// each group's title and its employees' numbers.
    let groups: [(title: String, roles: [String])]
    /// As the server answered, for the end-to-end checks that compare it.
    let json: JSON

    static func == (a: Proposal, b: Proposal) -> Bool { a.json == b.json }

    /// The server's answer; `nil` when it said none (`null`). Typed, so a chat that proposed
    /// nothing can never show「提议了 0 位数字员工」.
    init?(_ j: JSON) {
        guard !j.isNull else { return nil }
        id = j["proposal"]
        roles = j["roles"].array.map(ProposedRole.init)
        groups = j["groups"].array.map { (title: $0["title"].str, roles: $0["roles"].strings) }
        json = j
    }
}

/// One proposed digital employee.
struct ProposedRole: Hashable {
    /// Its number in the proposal: what the person ticks.
    let n: String
    let name: String
    let desc: String
    let group: String
    let prompt: String
    let initials: String
    let color: String
    let lead: Bool
    /// A digital employee already has its name: it starts unticked.
    let existing: Bool
    /// As proposed, for the person to change before creating it.
    let draft: RoleDraft

    init(_ j: JSON) {
        n = j["n"].str
        name = j["name"].str
        desc = j["desc"].str
        group = j["group"].str
        prompt = j["prompt"].str
        initials = Role.initials(j["init"].str, name: j["name"].str)
        color = j["color"].truthy ? j["color"].str : "#64748b"
        lead = j["lead"].truthy
        existing = j["existing"].truthy
        draft = RoleDraft(name: name, desc: desc, group: group, lead: lead, prompt: prompt, color: j["color"].str, initial: j["init"].str)
    }
}

/// A proposed employee as the person changes it in the sheet: what goes back with Create
/// (`POST /api/runs/{id}/proposal`, `edits`), whole, for the server to check as it checked the
/// proposal. Its color and avatar letter stay as proposed.
struct RoleDraft: Hashable {
    var name: String
    var desc: String
    var group: String
    var lead: Bool
    var prompt: String
    let color: String
    let initial: String

    var json: JSON {
        ["name": JSON(name), "desc": JSON(desc), "group": JSON(group), "lead": JSON(lead), "prompt": JSON(prompt),
         "color": JSON(color), "init": JSON(initial)]
    }
}
