import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// Team Loops: reading them, making and changing them, waking, pausing and deleting them
/// (`/api/loops`). The Loop's session is a run of kind `loop`, opened like any run.
// @project-doc docs/interfaces/20261216-http_api_solos.md#loops
@Observable @MainActor
package final class LoopsStore {
    let root: AppStore
    let api: API

    /// Every team's Loops with what each is doing now (`GET /api/loops`), read again when the
    /// global stream says one changed.
    package var loops: [JSON] = []
    /// Loop made or edited in the sheet (empty id for a new one).
    package var editingLoop: JSON? {
        get { root.sheet { if case .loop(let l) = $0 { l } else { nil } } }
        set { root.setSheet(newValue, AppSheet.loop) { if case .loop(let l) = $0 { l } else { nil } } }
    }

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    package static func blankLoop(_ team: String) -> JSON {
        ["id": "", "team": JSON(team), "name": "", "prompt": "",
         "schedule": ["cron": JSON(LoopSchedule.daily(hour: 9, minute: 0).cron)],
         "scheduleShape": ["kind": JSON(LoopSchedule.Kind.daily.rawValue), "hour": 9, "minute": 0]]
    }

    /// When a schedule comes round next, as the server reads it in Janus's time zone and words it
    /// (「接下来：今天 09:00 · …」); `error` says why it is not a schedule.
    func preview(cron: String) async -> (next: String, error: String?) {
        do {
            let r = try await api.get("/api/loops/schedule?cron=\(API.q(cron))")
            return (r["upcoming"].str, nil)
        } catch let e as APIError {
            return ("", e.message)
        } catch {
            return ("", Problem.of(error).line)
        }
    }

    /// Every Loop, in the order the server lists them (what needs the person first). Read again
    /// whenever the global stream names one: a change of what it is doing can move it in that
    /// order, and a Loop gone from the server goes here too.
    package func loadLoops() async {
        await root.refresh(self, \.loops, "/api/loops", context: L.text("读取值班失败")) { $0["loops"].array }
    }

    package func loops(of team: String) -> [JSON] { loops.filter { $0["team"].str == team } }

    /// The Loop whose session is run `id`.
    package func loop(ofRun id: String) -> JSON? { loops.first { $0["solo"].str == id } }

    /// Make a Loop (`original` without an id) or change one; `false` when the server refused.
    func saveLoop(_ original: JSON, _ body: JSON) async -> Bool {
        do {
            if original["id"].str.isEmpty {
                let made = try await api.post("/api/teams/\(API.q(original["team"].str))/loops", body)
                await loadLoops()
                await root.loadRuns()
                root.open(.solo(made["solo"].str))
            } else {
                _ = try await api.put("/api/loops/\(API.q(original["id"].str))", body)
                await loadLoops()
            }
            return true
        } catch {
            root.fail(error, context: L.text("保存值班失败"))
            return false
        }
    }

    /// Wake, pause or resume a Loop.
    func loopAction(_ loop: JSON, _ action: LoopAction) async {
        await root.mutate(.post, "/api/loops/\(API.q(loop["id"].str))/\(action.rawValue)", then: loadLoops)
    }

    /// Delete a Loop with its session; the runs it dispatched stay.
    package func deleteLoop(_ loop: JSON) async {
        guard confirm(L.text("删除值班「\(loop["title"].str)」？"), L.text("它的会话和记录一起删掉，找不回来；派出的任务保留。"), ok: L.text("删除")) else { return }
        do {
            try await api.delete("/api/loops/\(API.q(loop["id"].str))")
            root.leave(.solo(loop["solo"].str))
            await loadLoops()
            await root.loadRuns()
        } catch { root.fail(error) }
    }

    /// A page of the runs a Loop dispatched, newest first, and where the next page starts; nil
    /// when it did not come back (said as a problem).
    func dispatched(by loop: String, before: String? = nil) async -> (runs: [JSON], next: String?)? {
        guard !loop.isEmpty else { return ([], nil) }
        let cursor = before.map { "&cursor=\(API.q($0))" } ?? ""
        do {
            let r = try await api.get("/api/runs?loop=\(API.q(loop))&limit=100\(cursor)")
            return (r["runs"].array, r["next"].string)
        } catch {
            if !Task.isCancelled { root.fail(error, context: L.text("读取派出的任务失败")) }
            return nil
        }
    }
}

extension LoopsStore: StreamListener {
    /// A Loop changed, or a run one dispatched did: its counts and list did too.
    package func heard(_ notice: StreamNotice) async {
        switch notice {
        case .loop, .run(_, .some): await loadLoops()
        default: break
        }
    }

    package func readAll() async {
        await loadLoops()
    }
}

/// A Loop's schedule as the form writes it: one of the common shapes it offers, or any other
/// five-field cron expression. The server reads an expression back into its shape and words
/// (`scheduleShape`, `scheduleText`), checks it and says when it comes round.
enum LoopSchedule: Equatable {
    /// Every `m` minutes, on the clock.
    case minutes(Int)
    /// Every `h` hours, on the hour.
    case hours(Int)
    case daily(hour: Int, minute: Int)
    case weekdays(hour: Int, minute: Int)
    /// On one day of the week, 0 Sunday.
    case weekly(day: Int, hour: Int, minute: Int)
    /// On one day of the month.
    case monthly(day: Int, hour: Int, minute: Int)
    case cron(String)

    /// The form's shapes of a schedule: the `kind` of the server's `scheduleShape` (`Shape` in
    /// `backend/crates/janus-solos/src/loops/words.rs`).
    enum Kind: String, CaseIterable {
        case minutes, hours, daily, weekdays, weekly, monthly, cron
    }

    static let minuteChoices = [5, 10, 15, 20, 30]
    static let hourChoices = [1, 2, 3, 4, 6, 8, 12]


    var cron: String {
        switch self {
        case .minutes(let m): "*/\(m) * * * *"
        case .hours(1): "0 * * * *"
        case .hours(let h): "0 */\(h) * * *"
        case .daily(let h, let m): "\(m) \(h) * * *"
        case .weekdays(let h, let m): "\(m) \(h) * * 1-5"
        case .weekly(let d, let h, let m): "\(m) \(h) * * \(d)"
        case .monthly(let d, let h, let m): "\(m) \(h) \(d) * *"
        case .cron(let c): c
        }
    }

    /// A day of the week, 0 Sunday.
    static func weekday(_ d: Int) -> String {
        [L.text("周日"), L.text("周一"), L.text("周二"), L.text("周三"), L.text("周四"), L.text("周五"), L.text("周六")][d % 7]
    }
}

/// Whether a Loop keeps its schedule (`LoopState` in `backend/crates/janus-solos/src/loops/mod.rs`).
enum LoopState: String, CaseIterable {
    case active, paused

    /// Loop `loop`'s state; nil for one this app does not know.
    static func of(_ loop: JSON) -> LoopState? { LoopState(rawValue: loop["state"].str) }
}

/// What the person can do to a Loop from its page (`POST /api/loops/{id}/<action>`).
enum LoopAction: String, CaseIterable {
    case wake, pause, resume
}
