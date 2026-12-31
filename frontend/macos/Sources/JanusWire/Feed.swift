import Foundation
import JanusBase

/// The team's updates in a task's conversation, as the server writes them (`backend/crates/janus-view/src/feed.rs`): the
/// posts everyone should see sit in the lead's conversation at their place (`Served.Session.Row.post`);
/// each subtask's topic holds everything said about it; who is at work is one line each. The app
/// decodes and draws them; it groups and words nothing itself.
package struct Post: Equatable, Identifiable {
    package enum Kind: String {
        case dispatch, start, result, failed, rework, lead, conflict, stuck, note, question, message, ask, delivery, merged
    }

    /// One of a dispatch's subtasks: how it reads now is on the task (`SubtaskState`).
    package struct Dispatched: Equatable, Identifiable {
        package let id: String
        /// What it covers.
        package let scope: String
        /// How one done again goes on: 「接着原来的会话」, 「新开会话 · 换给 Ada」.
        package let again: String
        /// Left out of the card until the person asks for all of them.
        package let folded: Bool

        init(_ j: JSON) {
            id = j["id"].str
            scope = j["scope"].str
            again = j["again"].str
            folded = j["folded"].truthy
        }
    }

    /// What it is drawn as, when it has a line or a card of its own: all of it then.
    package enum Drawn {
        case act(Shown.Act), asked(Shown.Asked), submitted(Shown.Submitted), found(Shown.Found), brought(Shown.Brought)
    }

    package let seq: Int
    package let ts: Double
    package let kind: Kind
    /// A member's id, `user` or `janus`.
    package let by: String
    package let subtask: String?
    let other: String?
    /// In the group too, not only in its subtask's topic.
    let group: Bool
    package let title: String
    package let text: String
    /// `text` is Markdown, an agent's; anything else stands as it is written.
    package let markdown: Bool
    /// A result in one line; empty when it says nothing beyond its title.
    package let brief: String
    package let lines: [String]
    package let drawn: Drawn?
    /// A dispatch's subtasks, and how many of them are done: 「做完 2/5」.
    package let subtasks: [Dispatched]
    package let progress: String
    /// A delivery's number.
    package let n: Int
    /// Waits on the person now: drawn as a mention.
    package let you: Bool
    package let tone: Tone?

    package var id: Int { seq }

    init(_ j: JSON) {
        seq = j["seq"].int ?? 0
        ts = j["ts"].double ?? 0
        kind = Kind(rawValue: j["kind"].str) ?? .note
        by = j["by"].str
        subtask = j["subtask"].string
        other = j["other"].string
        group = j["group"].bool ?? false
        title = j["title"].str
        text = j["text"].str
        markdown = j["markdown"].truthy
        brief = j["brief"].str
        lines = j["lines"].strings
        drawn = !j["act"].isNull ? .act(Shown.Act(j["act"]))
            : !j["asked"].isNull ? .asked(Shown.Asked(j["asked"]))
            : !j["submitted"].isNull ? .submitted(Shown.Submitted(j["submitted"]))
            : !j["found"].isNull ? .found(Shown.Found(j["found"]))
            : !j["brought"].isNull ? .brought(Shown.Brought(j["brought"])) : nil
        subtasks = j["subtasks"].array.map(Dispatched.init)
        progress = j["progress"].str
        json = j
        n = j["n"].int ?? 0
        you = j["you"].bool ?? false
        tone = j["tone"].string.flatMap(Tone.init(rawValue:))
    }

    /// As the server sent it: two are alike when that is.
    private let json: JSON

    package static func == (a: Post, b: Post) -> Bool { a.json == b.json }
}

/// What sits beside the lead's conversation: each subtask's topic, and the posts waiting on the person (their row
/// ids, where 「@你」 jumps).
package struct Feed {
    package var topics: [String: [Post]] = [:]
    package var mentions: [Int] = []

    init() {}

    init(_ j: JSON) {
        topics = j["topics"].object.mapValues { $0.array.map(Post.init) }
        mentions = j["mentions"].array.compactMap(\.int)
    }
}
