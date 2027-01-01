import JanusBase

extension Served.Session {
    /// What a chat's agent runs in the background now (`backend/crates/janus-view/src/background.rs`).
    package struct Background {
        /// How many there are, as the server words it.
        package let title: String
        package let commands: [Command]

        package struct Command: Identifiable {
            package let id: String
            package let command: String
            /// Since when it runs (ms).
            package let since: Double
            /// Its agent can stop this one and leave the others.
            package let canStop: Bool
        }

        /// Nil while nothing runs there.
        init?(_ j: JSON) {
            guard !j.isNull else { return nil }
            title = j["title"].str
            commands = j["commands"].array.map {
                Command(id: $0["id"].str, command: $0["command"].str, since: $0["since"].double ?? 0, canStop: $0["canStop"].bool ?? false)
            }
        }
    }
}
