import Foundation

// Setup objects as the server stores them, read once from its JSON. Views read their fields by
// name here instead of by key, so a renamed field is a compile error, not an empty string. The
// editors work on a JSON draft (`json`) and send it back as the server reads it.

/// A digital employee (`backend/src/agents/employees.rs`, `Employee`).
struct Employee: Hashable, Identifiable {
    let id: String
    let name: String
    /// What it is responsible for.
    let desc: String
    /// The group it is listed under; empty for none.
    let group: String
    /// Its standing instructions.
    let prompt: String
    /// The agent connection it runs on; empty until one is bound.
    let connection: String
    let model: String
    /// The session controls it chose, by control id.
    let session: JSON
    /// Whether it may lead a workspace.
    let lead: Bool
    let color: String
    let initials: String
    /// The hash of its picture; empty shows the initials.
    let avatar: String
    /// Whether it is one of Janus's default employees.
    let isDefault: Bool
    /// The record as the server sent it, the editor's starting draft.
    let json: JSON
    /// Why it cannot run now (no Agent, or its Agent not checked), as the server says; nil when it can.
    var unavailable: String? { json["unavailable"].string }

    init(_ j: JSON) {
        json = j
        id = j["id"].str
        name = j["name"].str
        desc = j["desc"].str
        group = j["group"].str
        prompt = j["prompt"].str
        connection = j["connection"].str
        model = j["model"].str
        session = j["session"]
        lead = j["lead"].truthy
        color = j["color"].str
        initials = j["init"].str
        avatar = j["avatar"].str
        isDefault = !j["seed"].isNull
    }

    /// What its tile shows without a picture, as the service writes it (`displayInit`).
    var displayInitials: String { json["displayInit"].str }
    /// What it does, its permission choices and whether it has instructions, in one line.
    var line: String { json["line"].str }
    /// The model it runs, and its effort; nil until it is bound to an Agent.
    var modelLine: String? { json["modelLine"].string }
}

/// A workspace: a folder, its shared context and its team (`backend/src/agents/workspaces.rs`).
struct Workspace: Hashable, Identifiable {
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
    /// What keeps its team from running, one per cause, as the server says.
    var problems: [(text: String, action: String, tab: AppStore.SettingsTab)] {
        json["problems"].array.map { ($0["text"].str, $0["action"].str, AppStore.SettingsTab(rawValue: $0["tab"].str) ?? .agents) }
    }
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
}
