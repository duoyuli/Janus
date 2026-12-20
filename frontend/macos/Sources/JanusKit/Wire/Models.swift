import Foundation

// Setup objects as the server stores them, read once from its JSON. Views read their fields by
// name here instead of by key, so a renamed field is a compile error, not an empty string. The
// editors work on a JSON draft (`json`) and send it back as the server reads it.

/// A digital employee (`backend/crates/janus-library/src/employee/mod.rs`, `Employee`).
struct Employee: Hashable, Identifiable {
    let id: String
    let name: String
    /// What it is responsible for.
    let duty: String
    /// The group it is listed under; empty for none.
    let group: String
    /// Its standing instructions.
    let prompt: String
    /// The agent it runs on; empty until one is bound.
    let agent: String
    let model: String
    /// The session controls it chose, by control id.
    let session: JSON
    /// Whether it may lead a team.
    let lead: Bool
    let color: String
    let initials: String
    /// The hash of its picture; empty shows the initials.
    let avatar: String
    /// The record as the server sent it, the editor's starting draft.
    let json: JSON
    /// Why it cannot run now (no Agent, or its Agent not checked), as the server says; nil when it can.
    var unavailable: String? { json["unavailable"].string }
    /// Whether a team can take it in (it is bound to an Agent), as the server says.
    var memberChoice: Bool { json["memberChoice"].bool == true }

    init(_ j: JSON) {
        json = j
        id = j["id"].str
        name = j["name"].str
        duty = j["duty"].str
        group = j["group"].str
        prompt = j["prompt"].str
        agent = j["agent"].str
        model = j["model"].str
        session = j["session"]
        lead = j["lead"].truthy
        color = j["color"].str
        initials = j["initials"].str
        avatar = j["avatar"].str
    }

    /// What its tile shows without a picture, as the service writes it (`displayInitials`).
    var displayInitials: String { json["displayInitials"].str }
    /// What it does, its permission choices and whether it has instructions, in one line.
    var line: String { json["line"].str }
    /// The model it runs, and its effort; nil until it is bound to an Agent.
    var modelLine: String? { json["modelLine"].string }
}

/// A team: a folder, its shared context, its lead and members (`backend/crates/janus-library/src/team.rs`).
struct Team: Hashable, Identifiable {
    /// An employee in the team.
    struct Member: Hashable {
        let employee: String
    }

    let id: String
    let name: String
    let path: String
    /// The employee that leads its runs.
    let lead: String
    let members: [Member]
    /// The shared context every session of it reads.
    let sharedContext: String
    /// The record as the server sent it, the editor's starting draft.
    let json: JSON

    init(_ j: JSON) {
        json = j
        id = j["id"].str
        name = j["name"].str
        path = j["path"].str
        lead = j["lead"].str
        members = j["members"].array.map { Member(employee: $0["employee"].str) }
        sharedContext = j["sharedContext"].str
    }

    /// What saving team `team` sends (`POST /api/setup/teams`): the team is saved whole, everything
    /// but the shared context as it is saved now.
    static func body(_ team: JSON, sharedContext: String) -> JSON {
        ["id": team["id"], "name": team["name"], "path": team["path"], "lead": team["lead"], "members": team["members"], "sharedContext": JSON(sharedContext)]
    }
}
