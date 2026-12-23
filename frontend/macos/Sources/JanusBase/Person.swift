/// Someone who does the work, as every page shows them: a digital employee with a face of their
/// own, or an Agent itself with its kind's mark.
package struct Person: Hashable, Identifiable, Sendable {
    /// The digital employee's id, or the Agent's.
    package let id: String
    package let name: String
    /// The color they go by on this page, as the server says; grey for an Agent itself.
    package let hue: Hue
    /// The employee has a picture of its own (`EnvironmentValues.avatarImage` finds it by `id`).
    package let picture: Bool
    /// The Agent's kind (`codex`, `claude`…) when this is an Agent itself; nil for an employee.
    package let agentKind: String?

    package init(id: String, name: String, hue: Hue = .grey, picture: Bool = false, agentKind: String? = nil) {
        self.id = id
        self.name = name
        self.hue = hue
        self.picture = picture
        self.agentKind = agentKind
    }

    /// As the server sends one: `{id, name, hue, avatar, agentKind?}`.
    package init(_ json: JSON) {
        self.init(id: json["id"].str, name: json["name"].str, hue: Hue(json["hue"]), picture: json["avatar"].truthy,
                  agentKind: json["agentKind"].string.flatMap { $0.isEmpty ? nil : $0 })
    }
}

/// The seven colors people come in, and the grey of an Agent itself (`janus_model::employee::hue`).
/// Whose is which is the server's to say; how each looks is `Hue.color`.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_hue
package enum Hue: String, CaseIterable, Sendable {
    case grey, blue, green, orange, violet, cyan, pink, yellow

    /// As the server names one; grey for someone it said nothing of yet.
    package init(_ json: JSON) { self = Hue(rawValue: json.str) ?? .grey }
}
