import Foundation

extension UserDefaults {
    /// Where the app keeps its own view settings (inbox snoozes, chosen team, appearance …).
    /// `JANUS_DEFAULTS_SUITE` names a separate store, so the end-to-end test's app never changes
    /// the person's own settings.
    nonisolated(unsafe) package static let janus: UserDefaults = ProcessInfo.processInfo.environment["JANUS_DEFAULTS_SUITE"]
        .flatMap { $0.isEmpty ? nil : UserDefaults(suiteName: $0) } ?? .standard
}
