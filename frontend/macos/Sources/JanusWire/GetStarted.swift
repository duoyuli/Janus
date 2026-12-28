import JanusBase

/// 「开始使用 Janus」 (Get Started) as the server counts and words it (`getStarted` of `GET /api/sidebar`,
/// `backend/crates/janus-holding/src/get_started.rs`): the steps to the person's first result.
package struct GetStarted: Equatable {
    /// The page a step is taken on.
    package enum Go: Equatable {
        case agents, newProject
        case start(project: String)
        case record(String, Owner)

        init?(_ j: JSON) {
            switch j["to"].str {
            case "agents": self = .agents
            case "newProject": self = .newProject
            case "start": self = .start(project: j["project"].str)
            case "record": self = .record(j["id"].str, Owner(j["owner"].str))
            default: return nil
            }
        }
    }

    package struct Step: Equatable, Identifiable {
        package let id: String
        package let title: String
        /// What it is about, or how far it is; empty once done.
        package let note: String
        package let done: Bool
        /// The first that is not done.
        package let next: Bool
        /// Nil once done, or while an earlier step has to come first.
        package let go: Go?

        init(_ j: JSON) {
            id = j["id"].str
            title = j["title"].str
            note = j["note"].str
            done = j["done"].bool == true
            next = j["next"].bool == true
            go = Go(j["go"])
        }
    }

    package let title: String
    /// How many are done, of how many.
    package let count: String
    package let steps: [Step]

    /// Nil while the list does not show.
    package init?(_ j: JSON) {
        guard !j["steps"].array.isEmpty else { return nil }
        title = j["title"].str
        count = j["count"].str
        steps = j["steps"].array.map(Step.init)
    }
}
