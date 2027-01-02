import Foundation
import JanusBase

// Setup objects as the server stores them, read once from its JSON. Views read their fields by
// name here instead of by key, so a renamed field is a compile error, not an empty string. The
// editors work on a JSON draft (`json`) and send it back as the server reads it.

/// A digital employee (`backend/crates/janus-library/src/employee/mod.rs`, `Employee`).
package struct Employee: Hashable, Identifiable {
    package let id: String
    package let name: String
    /// Its name in the other language, for a default one the person gave no name; nil for everyone else.
    let otherName: String?
    /// What it is responsible for.
    package let duty: String
    /// The group it is listed under; empty for none.
    package let group: String
    /// Its standing instructions.
    let prompt: String
    /// The agent it runs on; empty until one is bound.
    package let agent: String
    let model: String
    /// The session controls it chose, by control id.
    let session: JSON
    /// Whether it may lead a team.
    package let lead: Bool
    /// The color it goes by where there is no room for its picture, as the server says.
    let hue: Hue
    /// The hash of its picture; empty shows a silhouette.
    package let avatar: String
    /// The record as the server sent it, the editor's starting draft.
    package let json: JSON
    /// Why it cannot run now (no Agent, or its Agent not checked), as the server says; nil when it can.
    package var unavailable: String? { json["unavailable"].string }
    /// Why it cannot lead a team, as the server says; nil when it can.
    package var leadNote: String? { json["leadNote"].string }
    /// What keeps it from being deleted: where it is used, what to do and the buttons that go there;
    /// nil when nothing does.
    package var inUse: Problem? { Problem(json["inUse"]) }
    /// One of the default ones that always stay (「老友」「招聘顾问」「项目主控」): it is not deleted,
    /// archived or put in another group, as the server says.
    package var fixed: Bool { json["fixed"].truthy }
    /// Whether a team can take it in (it is bound to an Agent), as the server says.
    package var memberChoice: Bool { json["memberChoice"].bool == true }

    package init(_ j: JSON) {
        json = j
        id = j["id"].str
        name = j["name"].str
        otherName = j["otherName"].string
        duty = j["duty"].str
        group = j["group"].str
        prompt = j["prompt"].str
        agent = j["agent"].str
        model = j["model"].str
        session = j["session"]
        lead = j["lead"].truthy
        hue = Hue(j["hue"])
        avatar = j["avatar"].str
    }

    /// Its face.
    package var person: Person { Person(id: id, name: name, hue: hue, picture: !avatar.isEmpty) }
    /// Whether searching for `words` finds it: by its name, in either language, or its duty.
    package func found(by words: String) -> Bool {
        [name, otherName ?? "", duty].contains { $0.localizedCaseInsensitiveContains(words) }
    }
    /// Out of use: in no picker, kept with its history, and can come back.
    package var archived: Bool { json["archived"].truthy }
    /// The presets it is in, by id and name.
    package var presets: [JSON] { json["presets"].array }
    /// In none.
    package var spare: Bool { json["spare"].truthy }
    /// How much it has worked lately, in words.
    package var usageLine: String { json["usage"]["line"].str }
    /// What it does, its permission choices and whether it has instructions, in one line.
    package var line: String { json["line"].str }
    /// The model it runs, and its effort; nil until it is bound to an Agent.
    package var modelLine: String? { json["modelLine"].string }
}

/// The way straight into a new chat with 项目主控 in a project (`projectHub` of `GET /api/setup`), in the
/// server's words: what it does, and what a menu calls it.
package struct ProjectHub: Hashable {
    package let employee: String
    package let line: String
    package let talk: String

    /// Nil when there is no such one, or it is archived (`null`).
    package init?(_ j: JSON) {
        guard let id = j["employee"].string else { return nil }
        employee = id
        line = j["line"].str
        talk = j["talk"].str
    }
}
