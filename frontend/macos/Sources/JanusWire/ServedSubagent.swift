import JanusBase

/// An agent that an agent of a conversation handed work to by itself, in one line where it was handed the work, as
/// the server words it (`SubagentLine` in `backend/crates/janus-view/src/subagents.rs`).
package struct ServedSubagent: Equatable {
    /// Where it stands (`SubagentState` there).
    package enum State: String, CaseIterable { case running, asking, done, failed, stopped, lost, untold }

    package let id: String
    /// 「子 Agent」.
    package let label: String
    /// What it is called or works on.
    package let name: String
    package let state: State
    /// What it does now, while it is at work, as of the view; its newest is in the live preview (`preview`).
    package let doing: String
    /// The conversation whose live preview that is, while it is at work.
    package let preview: String
    /// When it began, for its clock while it is at work.
    package let start: Double
    /// How long it took, once it ended.
    package let took: String
    /// Where it stands in a word, unless it is at work or went well.
    package let badge: (text: String, tone: Tone)?
    /// The first line of its answer.
    package let said: String
    /// All it did can be read.
    package let opens: Bool

    package init(_ j: JSON) {
        id = j["id"].str
        label = j["label"].str
        name = j["name"].str
        state = State(rawValue: j["state"].str) ?? .untold
        doing = j["doing"].str
        preview = j["preview"].str
        start = j["start"].double ?? 0
        took = j["took"].str
        badge = j["badge"].isNull ? nil : (j["badge"]["text"].str, j["badge"].tone())
        said = j["said"].str
        opens = j["opens"].bool ?? false
    }

    /// It is at work, with nothing it waits for.
    package var running: Bool { state == .running }

    package static func == (a: ServedSubagent, b: ServedSubagent) -> Bool {
        a.id == b.id && a.name == b.name && a.state == b.state && a.doing == b.doing && a.took == b.took && a.badge?.text == b.badge?.text && a.said == b.said
    }
}

extension LivePreview {
    /// A subagent at work as its newest frame has it.
    package struct Subagent: Equatable {
        /// What it does now, as the server words it.
        package let doing: String
        /// Moves with everything it does: its page, when open, is read again when this changes.
        package let moved: Int
    }
}
