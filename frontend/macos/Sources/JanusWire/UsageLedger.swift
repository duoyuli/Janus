import Foundation
import JanusBase

// The run's read-only usage ledger, as the server computes it from the event log
// (`GET /api/runs/{id}/usage`, `backend/crates/janus-agents/src/usage/mod.rs`, docs/architecture/20261206-macos_run_page.md#usage_ledger).
// The app reads it for the live run and for each replayed position, with the words the server
// writes for it (`words`, `backend/crates/janus-agents/src/usage/words.rs`): the numbers, the reminders and their
// thresholds have one source, the server's. Missing numbers are words, never 0.

/// Token counts under the ACP names. `nil` is "not reported", never 0.
package struct UsageTokens: Equatable {
    package var total: Int?

    static func server(_ j: JSON) -> UsageTokens { UsageTokens(total: j["total"].int) }
}

/// One range: here the whole run.
package struct UsageScope: Equatable {
    package var tokens = UsageTokens()
    /// Wall-clock span; nil when the range has no records, so it is not shown as 0.
    var durationMs: Int?

    static func server(_ j: JSON) -> UsageScope {
        UsageScope(tokens: .server(j["tokens"]), durationMs: j["durationMs"].int)
    }
}

/// Where the collaborators' time went (`TimeSplit` in the server): each attempt's wall-clock time
/// as work, verification or rework.
package struct UsageTime: Equatable {
    package var workMs = 0
    package var verifyMs = 0
    package var reworkMs = 0

    static func server(_ j: JSON) -> UsageTime {
        UsageTime(workMs: j["workMs"].int ?? 0, verifyMs: j["verifyMs"].int ?? 0, reworkMs: j["reworkMs"].int ?? 0)
    }
}

/// The ledger in the person's language, as the server writes it (`words`,
/// `backend/crates/janus-agents/src/usage/words.rs`): the run card's numbers, the reminders, the expanded rows and
/// each subtask's and member's detail.
package struct UsageWords: Equatable {
    package struct Row: Equatable, Identifiable {
        package let label: String
        package let value: String
        package let help: String
        package var id: String { label }
    }

    package struct Detail: Equatable {
        package let id: String
        package let text: String
        package let help: String
    }

    var hasUsage = false
    /// The run card's items after the subtasks' progress; `elapsed` is the wall-clock one.
    var card: [String] = []
    var voice: [String] = []
    var elapsed = 0
    package var reminders: String?
    package var rows: [Row] = []
    package var sessions = ""
    package var subtasks: [Detail] = []
    package var members: [Detail] = []

    static func server(_ j: JSON) -> UsageWords {
        let detail = { (d: JSON) in Detail(id: d["id"].str, text: d["text"].str, help: d["help"].str) }
        return UsageWords(hasUsage: j["hasUsage"].bool ?? false, card: j["card"].strings, voice: j["voice"].strings,
                          elapsed: j["elapsed"].int ?? 0, reminders: j["reminders"].string,
                          rows: j["rows"].array.map { Row(label: $0["label"].str, value: $0["value"].str, help: $0["help"].str) },
                          sessions: j["sessions"].str, subtasks: j["subtasks"].array.map(detail), members: j["members"].array.map(detail))
    }
}

/// The run's ledger: the run's range, the collaborators' time and its words.
package struct UsageLedger: Equatable {
    package var run = UsageScope()
    package var time = UsageTime()
    package var words = UsageWords()

    package static let empty = UsageLedger()

    /// The ledger as `GET /api/runs/{id}/usage` returns it.
    package static func server(_ j: JSON) -> UsageLedger {
        UsageLedger(run: .server(j["run"]), time: .server(j["time"]), words: .server(j["words"]))
    }

    /// Whether the run card offers the ledger's disclosure. A position with reports offers it;
    /// once the ledger is open the control stays, so a replayed position that reported nothing
    /// can still fold it again.
    package func showsLedgerControl(open: Bool) -> Bool { words.hasUsage || open }

    /// The run's wall-clock time at `now`. While the run is `ticking` (live, not a replayed
    /// position, still going) and has a start, it counts from `start` to `now`, never below the
    /// recorded value, so a clock that moves back does not make it shrink. Otherwise the recorded value.
    // @project-doc docs/architecture/20261206-macos_run_page.md#usage_ledger
    package func elapsedMs(at now: Double, since start: Double, ticking: Bool) -> Int? {
        guard ticking, start > 0 else { return run.durationMs }
        return max(run.durationMs ?? 0, Int(max(0, now - start).rounded()))
    }

    /// The run card's line (`·`) and its full-digit reading (`，`) at `now`: the subtasks'
    /// progress, then the server's items with the wall-clock one counted on while ticking.
    package func cardLine(progress: String?, at now: Double, since start: Double, ticking: Bool) -> (line: String, voice: String) {
        func items(_ xs: [String]) -> [String] {
            var xs = xs
            if ticking, start > 0, words.elapsed < xs.count, let ms = elapsedMs(at: now, since: start, ticking: true) {
                xs[words.elapsed] = L.text("耗时 \(L.text("\(L.dur(Double(ms)))（总时长）"))")
            }
            return [progress].compactMap { $0 } + xs
        }
        return (items(words.card).joined(separator: " · "), items(words.voice).joined(separator: L.text("，")))
    }
}

/// One line a usage card renders: a label and the value beside it.
package struct UsageLine: Equatable, Identifiable {
    package let label: String
    package let value: String
    package var id: String { label }
}
