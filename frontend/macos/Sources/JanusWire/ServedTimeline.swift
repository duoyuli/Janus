import Foundation
import JanusBase

/// Who worked on what, when, in a task (`timeline` of the view, `backend/crates/janus-view/src/timeline.rs`).
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_view_timeline
package struct ServedTimeline: Equatable {
    package struct Tick: Equatable {
        package let at: Double
        package let label: String
    }

    /// A long stretch in which nobody worked: it takes `shown` of the axis, not its whole length.
    package struct Gap: Equatable {
        package let from, to, shown: Double
        package let label: String
    }

    /// A stretch of someone's work, or of their waiting.
    package struct Segment: Equatable {
        package enum State: String, CaseIterable { case working, waiting, done, failed, cancelled, interrupted }
        /// The subtask it is of, and which try; none for the lead's own work, and no try before one starts.
        package let subtask: String?
        package let attempt: Int?
        package let title: String
        package let from: Double
        package let to: Double?
        /// Nil for a state this app does not know.
        package let state: State?
        package let pill: (String, Tone)

        package static func == (a: Segment, b: Segment) -> Bool {
            a.subtask == b.subtask && a.attempt == b.attempt && a.title == b.title && a.from == b.from && a.to == b.to && a.state == b.state && a.pill == b.pill
        }
    }

    package struct Track: Equatable {
        package let member: String
        package let name: String
        package let segments: [Segment]
    }

    package let from: Double
    package let to: Double
    /// Time goes on: the app moves the present on from here.
    package let live: Bool
    /// Who is at work, or how long they were, in words.
    package let line: String
    package let ticks: [Tick]
    package let gaps: [Gap]
    package let tracks: [Track]

    init?(_ j: JSON) {
        guard !j.isNull, let from = j["from"].double, let to = j["to"].double else { return nil }
        self.from = from
        self.to = to
        live = j["now"].double != nil
        line = j["line"].str
        ticks = j["ticks"].array.map { Tick(at: $0["at"].double ?? 0, label: $0["label"].str) }
        gaps = j["gaps"].array.map { Gap(from: $0["from"].double ?? 0, to: $0["to"].double ?? 0, shown: $0["shown"].double ?? 0, label: $0["label"].str) }
        tracks = j["tracks"].array.map { t in
            Track(member: t["member"].str, name: t["name"].str, segments: t["segments"].array.map { s in
                Segment(subtask: s["subtask"].string, attempt: s["attempt"].int, title: s["title"].str, from: s["startedAt"].double ?? 0,
                        to: s["endedAt"].double, state: Segment.State(rawValue: s["state"].str), pill: servedPill(s["pill"]))
            })
        }
    }
}

/// An Agent out of quota, on the card that asks how to go on (`quota` of a pending item,
/// `QuotaAsk` in `backend/crates/janus-model/src/pending.rs`).
// @project-doc docs/interfaces/20261206-http_api_run_views.md#pending_quota
package struct QuotaWait: Equatable {
    package struct Choice: Equatable, Identifiable {
        package let agent: String
        package let name: String
        /// Another account of the same kind: models and settings stay.
        package let sameKind: Bool
        /// What changes on it, in words.
        package let line: String
        /// What the button that goes on on it says.
        package let goOn: String
        package var id: String { agent }
    }

    /// What answers it (`RunAction.quota`).
    package let key: String
    package let agent: String
    package let agentName: String
    package let title: String
    package let line: String
    /// Until when the Agent said it has no quota; empty when it did not.
    package let resets: String
    /// Beside 「我处理好了」: when to pick it.
    package let note: String
    /// What the button that stays on this Agent says.
    private let stay: String
    /// Those who stopped, by member id, the lead first when it did.
    package let members: [String]
    package let choices: [Choice]
    /// The one the server suggests; empty when there is none to go on on.
    package let suggested: String

    init?(_ j: JSON) {
        let q = j["quota"]
        guard !q.isNull else { return nil }
        key = j["decision"].str
        agent = q["agent"]["id"].str
        agentName = q["agent"]["name"].str
        title = j["title"].str
        line = q["line"].str
        resets = q["resets"].str
        note = q["note"].str
        stay = q["goOn"].str
        members = j["members"].strings
        choices = q["choices"].array.map { Choice(agent: $0["agent"].str, name: $0["name"].str, sameKind: $0["sameKind"].bool ?? false, line: $0["line"].str, goOn: $0["goOn"].str) }
        suggested = q["suggested"].str
    }

    /// The one picked before the person picks another.
    package var pick: Choice? { choices.first { $0.agent == suggested } }

    /// What the button says with `choice` picked, or with none: this Agent goes on.
    package func goOn(on choice: Choice?) -> String { choice?.goOn ?? stay }
}
