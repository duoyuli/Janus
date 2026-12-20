import Foundation
import JanusBase

/// The run page as a group chat, as the server writes it (`backend/crates/janus-view/src/feed.rs`): the
/// posts everyone should see sit in the lead's conversation at their place (`Served.Session.Row.post`);
/// each subtask's topic holds everything said about it; who is at work is one line each. The app
/// decodes and draws them; it groups and words nothing itself
/// (docs/decisions/20261126-backend_owns_derived_state.md).
// @project-doc docs/architecture/20261206-macos_run_page.md#run_group
package struct Post: Equatable, Identifiable {
    package enum Kind: String {
        case dispatch, start, result, failed, rework, lead, conflict, stuck, note, question, message, ask, delivery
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
    package let lines: [String]
    package let meta: String
    /// A dispatch's subtasks, each with what it covers.
    package let subtasks: [(id: String, scope: String)]
    /// The request an ask is: its card while it is open (`RequestCard.key`).
    package let key: String
    /// How an ask was settled once it is not open.
    package let settled: String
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
        lines = j["lines"].strings
        meta = j["meta"].str
        subtasks = j["subtasks"].array.map { (id: $0["id"].str, scope: $0["scope"].str) }
        key = j["key"].str
        settled = j["settled"].str
        n = j["n"].int ?? 0
        you = j["you"].bool ?? false
        tone = j["tone"].string.flatMap(Tone.init(rawValue:))
    }

    package static func == (a: Post, b: Post) -> Bool {
        a.seq == b.seq && a.kind == b.kind && a.title == b.title && a.text == b.text && a.lines == b.lines && a.meta == b.meta
            && a.settled == b.settled && a.you == b.you && a.subtasks.map(\.id) == b.subtasks.map(\.id) && a.subtasks.map(\.scope) == b.subtasks.map(\.scope)
    }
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

/// What the workbench's inspector shows: the subtasks, the files, or one subtask's topic (its
/// collaborator's session opens in the middle, `RecordModel.sessionTab`).
package enum InspectorTab: Hashable {
    case subtasks, files
    case topic(String)
}
