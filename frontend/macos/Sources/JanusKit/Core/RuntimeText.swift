import Foundation

/// An Agent card's runtime line as the service words it (`line` on each runtime of
/// `GET /api/runtimes?lang=`, `backend/crates/janus-agents/src/runtimes/view.rs`): the state, the word after the
/// version, the version menu, the notes for a failure. The one thing the app adds is the person's
/// own: an automatic update they already saw on the settings page is not announced again
/// (docs/architecture/20261031-runtimes.md#api_shape).
enum RuntimeText {
    /// The line's state (`CardState`).
    enum State: String, CaseIterable {
        case idle, updating, installing, autoUpdated, failed, notInstalled, installFailed

        /// Of runtime `a`'s line as the server sent it; nil for a state this app does not know.
        static func of(_ a: JSON) -> State? { State(rawValue: a["line"]["state"].str) }
    }

    /// The line's state, with an automatic update the person already saw read as `idle`.
    static func state(_ a: JSON, seen: Set<String>) -> State? {
        let state = State.of(a)
        if state == .autoUpdated, seen.contains(a["line"]["autoUpdated"]["key"].str) { return .idle }
        return state
    }

    /// The word after the version, if this state has one.
    static func word(_ a: JSON, seen: Set<String>) -> String? {
        state(a, seen: seen) == .idle ? nil : a["line"]["word"].string
    }
}
