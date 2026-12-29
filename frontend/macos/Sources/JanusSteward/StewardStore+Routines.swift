import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// What the person does with a routine or a proposal (`RoutineAct` in
/// `backend/crates/janus-steward/src/routines/mod.rs`, `POST /api/steward/routines/{n}/{act}`).
package enum RoutineAct: String, CaseIterable {
    case agree, decline, pause, resume, delete, run
}

/// Whether a routine is done when its time comes (`RoutineState` in
/// `backend/crates/janus-steward/src/store/routines.rs`), of those the page lists.
enum RoutineState: String {
    case active, paused

    /// Of routine `r`; nil for one this app does not know.
    static func of(_ r: JSON) -> RoutineState? { RoutineState(rawValue: r["state"].str) }
}

/// What starts a routine (`kind` of its `trigger`, `Trigger` in
/// `backend/crates/janus-steward/src/store/routines.rs`).
enum RoutineTrigger: String, CaseIterable {
    case schedule, items
}

/// A routine as its form holds it.
package struct RoutineDraft: Equatable {
    package var name: String
    var trigger: RoutineTrigger
    var when: ScheduleDraft
    /// The sources that count, by id; empty for any.
    var sources: Set<String>
    /// It was for sources of which none is left: with none picked it would be for any instead.
    private let sourcesGone: Bool
    /// The words an item holds one of, as typed: one a line or parted by commas.
    var words: String
    package var look: String
    package var deliver: String

    /// The form of routine `r` (a row of `routines.list`), which offers the sources `offered`: one taken
    /// away, or only looked in, has no box to leave it out with.
    package init(_ r: JSON, offered: [String]) {
        let t = r["trigger"]
        name = r["name"].str
        look = r["look"].str
        deliver = r["deliver"].str
        trigger = RoutineTrigger(rawValue: t["kind"].str) ?? .schedule
        when = trigger == .schedule ? ScheduleDraft(t["cron"].str, shape: r["shape"]) : ScheduleDraft()
        let picked = t["sources"].strings
        sources = Set(picked).intersection(offered)
        sourcesGone = !picked.isEmpty && sources.isEmpty
        words = t["words"].strings.joined(separator: L.text("、"))
    }

    var picks: [String] {
        words.components(separatedBy: CharacterSet(charactersIn: ",，、;；\n")).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    /// What saving it sends (`RoutineTerms`).
    package var body: JSON {
        let t: JSON = switch trigger {
        case .schedule: ["kind": "schedule", "cron": JSON(when.schedule?.cron ?? "")]
        case .items: ["kind": "items", "sources": .array(sources.sorted().map { JSON($0) }), "words": .array(picks.map { JSON($0) })]
        }
        return ["name": JSON(name), "trigger": t, "look": JSON(look), "deliver": JSON(deliver)]
    }

    /// The sources it was for are gone and no other is picked yet.
    private var needsSource: Bool { sourcesGone && sources.isEmpty }

    /// What the form says under its sources: what picking none means, or that one must be picked.
    var sourcesHint: String {
        needsSource ? L.text("原来选的信息源不在了，先重新选一个")
            : L.text("管家归纳完新收进的内容后看一次，符合的一起处理。一个信息源都不选，就是任何信息源。")
    }

    /// What is still to fill in; nil when only the schedule is left to check.
    var missing: String? {
        func empty(_ s: String) -> Bool { s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        if empty(name) { return L.text("先起个名字") }
        if trigger == .items, needsSource { return sourcesHint }
        if trigger == .items, sources.isEmpty, picks.isEmpty { return L.text("先选信息源，或写几个关键词") }
        if empty(look) { return L.text("先写看什么") }
        return empty(deliver) ? L.text("先写交什么") : nil
    }
}

extension StewardStore {
    /// A routine being changed, while its sheet shows (a row of `routines.list`).
    package var stewardRoutine: JSON? {
        get { root.sheet { if case .routine(let r) = $0 { r } else { nil } } }
        set { root.setSheet(newValue, AppSheet.routine) { if case .routine(let r) = $0 { r } else { nil } } }
    }

    /// Do `act` with routine or proposal `n`.
    package func actOnRoutine(_ n: Int, _ act: RoutineAct) async {
        let failed = switch act {
        case .agree: L.text("没能生效")
        case .run: L.text("没开始做")
        case .decline, .pause, .resume, .delete: L.text("没存上")
        }
        await root.mutate(.post, "/api/steward/routines/\(n)/\(act.rawValue)", failed: failed, then: loadSteward)
    }

    /// Save routine `n` as the person changed it. Whether the server took it.
    package func saveRoutine(_ n: Int, _ body: JSON) async -> Bool {
        await root.mutate(.put, "/api/steward/routines/\(n)", body, failed: L.text("没存上"), then: loadSteward) != nil
    }

    /// Show routine `n` in the panel, opened to its history.
    package func openRoutine(_ n: Int) async {
        root.stewardTab = .routines
        stewardPanels.routinesOpen.insert(n)
        await loadRoutineRuns()
    }

    /// Open routine `n` to its history, or close it.
    package func toggleRoutine(_ n: Int) async {
        if stewardPanels.routinesOpen.remove(n) == nil { await openRoutine(n) }
    }

    /// Read the history of the routines opened again (`GET /api/steward/routines/{n}/runs`); one
    /// that is gone is closed.
    func loadRoutineRuns() async {
        for n in stewardPanels.routinesOpen {
            do {
                let r = try await api.get("/api/steward/routines/\(n)/runs")
                if routineRuns[n] != r { routineRuns[n] = r }
            } catch let e as APIError where e.status != 0 {
                stewardPanels.routinesOpen.remove(n)
                routineRuns[n] = nil
            } catch {
                // Not reached: what was read stays, and the page says the service is away.
            }
        }
    }
}
