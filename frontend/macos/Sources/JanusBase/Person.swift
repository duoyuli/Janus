/// Someone who does the work, as every page shows them: a digital employee with a face of their
/// own, or an Agent itself with its kind's mark.
package struct Person: Hashable, Identifiable, Sendable {
    /// The digital employee's id, or the Agent's.
    package let id: String
    package let name: String
    /// The color the employee was given (`#rrggbb`); empty for an Agent, and for one never given a color.
    package let color: String
    /// The employee has a picture of its own (`EnvironmentValues.avatarImage` finds it by `id`).
    package let picture: Bool
    /// The Agent's kind (`codex`, `claude`…) when this is an Agent itself; nil for an employee.
    package let agentKind: String?

    package init(id: String, name: String, color: String = "", picture: Bool = false, agentKind: String? = nil) {
        self.id = id
        self.name = name
        self.color = color
        self.picture = picture
        self.agentKind = agentKind
    }

    /// As the server sends one: `{id, name, color, initials, avatar, agentKind?}`.
    package init(_ json: JSON) {
        self.init(id: json["id"].str, name: json["name"].str, color: json["color"].str, picture: json["avatar"].truthy,
                  agentKind: json["agentKind"].string.flatMap { $0.isEmpty ? nil : $0 })
    }
}
