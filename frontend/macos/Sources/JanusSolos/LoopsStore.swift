import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// Project Loops: reading them, making and changing them, waking, pausing and deleting them, and what
/// each did (`/api/loops`). A Loop's session is a Solo of kind `loop`, opened like any record.
// @project-doc docs/interfaces/20261216-http_api_solos.md#loops
@Observable @MainActor
package final class LoopsStore {
    let root: AppStore
    let api: API

    /// Every project's Loops with what each is doing now (`GET /api/loops`), read again when the
    /// global stream says one changed.
    package var loops: [JSON] = []
    /// The Loop a project's Loops page shows under the timeline, by id: set before opening the page
    /// from another. The first one stands in when it is not the project's.
    package var picked: String?
    /// What the Loop on the page did, wake by wake; nil while no page shows one.
    package var log: Log?
    /// Loop made or edited in the sheet (empty id for a new one).
    package var editingLoop: JSON? {
        get { root.sheet { if case .loop(let l) = $0 { l } else { nil } } }
        set { root.setSheet(newValue, AppSheet.loop) { if case .loop(let l) = $0 { l } else { nil } } }
    }

    /// The last wakes of a Loop, newest first (`GET /api/loops/{id}/log`).
    package struct Log: Equatable {
        package let loop: String
        /// How many were asked for: as many as that came, there may be more.
        let limit: Int
        package let wakes: [JSON]

        static let first = 20
        /// The most the server gives.
        static let most = 200
        var more: Bool { wakes.count == limit && limit < Self.most }
    }

    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    /// Open the form for a new Loop in project `project`: whoever is in charge there watches every
    /// morning and hands what it finds to whom the project's work goes to, until the person says otherwise.
    package func newLoop(in project: String) {
        editingLoop = ["id": "", "project": JSON(project)]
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

    package func loops(of project: String) -> [JSON] { loops.filter { $0["project"].str == project } }

    /// The Loop project `project`'s page shows: the one picked, else the first.
    package func shown(in project: String) -> JSON? {
        let list = loops(of: project)
        return list.first { $0["id"].str == picked } ?? list.first
    }

    /// The Loop whose session is Solo `id`.
    package func loop(ofRun id: String) -> JSON? { loops.first { $0["solo"].str == id } }

    /// Go to a project's Loops page, on Loop `loop`.
    package func open(_ loop: JSON) {
        picked = loop["id"].str
        root.open(.loops(loop["project"].str))
    }

    /// Read the last `limit` wakes of Loop `loop`.
    func loadLog(_ loop: String, limit: Int = Log.first) async {
        await root.refresh(self, \.log, "/api/loops/\(API.q(loop))/log?limit=\(limit)", context: L.text("读取值班的记录失败")) {
            Log(loop: loop, limit: limit, wakes: $0.array)
        }
    }

    /// Make a Loop (`original` without an id) and go to it, or change one; `false` when the server refused.
    func saveLoop(_ original: JSON, _ body: JSON) async -> Bool {
        do {
            if original["id"].str.isEmpty {
                let made = try await api.post("/api/projects/\(API.q(original["project"].str))/loops", body)
                await loadLoops()
                await root.loadRuns()
                open(made)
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

    /// Delete a Loop with its session; what it dispatched stays.
    package func deleteLoop(_ loop: JSON) async {
        guard confirm(L.text("删除值班「\(loop["title"].str)」？"), L.text("时间表、它的会话和记录一起删掉，找不回来；派出去的事都留着。"), ok: L.text("删除")) else { return }
        do {
            try await api.delete("/api/loops/\(API.q(loop["id"].str))")
            root.leave(.solo(loop["solo"].str))
            await loadLoops()
            await root.loadRuns()
        } catch { root.fail(error) }
    }
}

extension LoopsStore: StreamListener {
    /// A Loop changed, or something one dispatched did: its counts, its place in the list and its log did too.
    package func heard(_ notice: StreamNotice) async {
        switch notice {
        case .loop, .run(_, .some): await readAll()
        default: break
        }
    }

    package func readAll() async {
        await loadLoops()
        if let log, loops.contains(where: { $0["id"].str == log.loop }) { await loadLog(log.loop, limit: log.limit) }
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

/// What a wake came to (`WakeState` in `backend/crates/janus-solos/src/loops/log.rs`): it handed
/// nothing out, it did, it could not look, or it is at it now.
enum WakeState: String, CaseIterable {
    case quiet, dispatched, failed, awake
}

/// What the app says about a Loop, as the server words it (`GET /api/loops`,
/// `backend/crates/janus-solos/src/loops/words.rs`). Its times are written there in Janus's time
/// zone; the app converts none of them through this Mac's.
package enum LoopText {
    /// When it looks, and when it does next, or what it is doing instead: 「每小时，今天 05:00 开工」, 「每小时，已暂停」.
    package static func when(_ l: JSON) -> String { L.text("\(l["scheduleText"].str)，\(l["wakes"].string ?? l["pill"]["text"].str)") }

    /// The time it asked for itself (`next_wake`) and why, when that is what wakes it next.
    package static func asked(_ l: JSON) -> String? { l["asked"]["text"].string }

    /// Who gets what it finds, in words: only the person, whoever watches, or 「交给 …」.
    package static func to(_ l: JSON) -> String {
        guard let to = Who(l["to"]), to.one == nil || to.one != One(l["by"]) else { return l["toName"].str }
        return L.text("交给 \(l["toName"].str)")
    }
}
