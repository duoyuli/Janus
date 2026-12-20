import JanusBase
/// The environment text the agent editor keeps for each place it can be typed: a kind's auth that
/// is set up by its environment (Claude Code's custom API, Pi's API keys), or a kind's advanced
/// setting. Switching type or auth puts the text away where it was typed and brings back the text
/// of where it goes, so one kind's keys never show up in another kind.
package struct EnvDrafts: Equatable {
    package init() {}
    private var texts: [String: JSON] = [:]

    /// Where text typed for this kind and auth belongs.
    package static func place(kind: String, envAuth: Bool) -> String { "\(kind)/\(envAuth ? "auth" : "advanced")" }

    /// Leaves `text` at `from` and gives what was typed at `to` before, if anything.
    package mutating func move(_ text: JSON, from: String, to: String) -> JSON {
        if from == to { return text }
        texts[from] = text
        return texts[to] ?? ""
    }
}
