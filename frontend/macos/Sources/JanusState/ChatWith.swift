import Foundation
import JanusBase
import JanusWire

/// Who a new chat is with: an Agent itself (its id) or a digital employee. Kept in the
/// app's settings as `agent:<id>` or `employee:<id>`.
package enum ChatWith: Equatable {
    case agent(String)
    case employee(String)
    case none

    package init(_ stored: String) {
        if stored.hasPrefix("agent:") { self = .agent(String(stored.dropFirst(6))) }
        else if stored.hasPrefix("employee:") { self = .employee(String(stored.dropFirst(9))) }
        else { self = .none }
    }

    package var stored: String {
        switch self {
        case .agent(let id): "agent:\(id)"
        case .employee(let id): "employee:\(id)"
        case .none: ""
        }
    }
}

/// Where a chat works and who it is with, as its record keeps them (`snapshot.chat`;
/// `ChatPlace` in `backend/crates/janus-model/src/chat.rs`). Either is nil for a value this app does not know.
package struct ChatPlace {
    package enum With: String, CaseIterable { case employee, agent }
    package enum Dir: String, CaseIterable { case own, project }

    package let with: With?
    package let dir: Dir?

    /// Of chat row or run `c` (its `snapshot.chat`).
    package init(_ c: JSON) {
        let chat = c["snapshot"]["chat"]
        with = With(rawValue: chat["with"].str)
        dir = Dir(rawValue: chat["dir"].str)
    }
}
