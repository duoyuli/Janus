import Foundation
import JanusBase
import JanusWire

/// When something is done over and over, as the forms that set it hold it (a Loop's, a routine's of
/// the steward): one of the common schedules, or a cron expression of the person's. It goes to the
/// server as cron, and the server reads cron back into the same shapes.
package enum ClockSchedule: Equatable {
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
    /// `backend/crates/janus-model/src/schedule/words.rs`).
    package enum Kind: String, CaseIterable {
        case minutes, hours, daily, weekdays, weekly, monthly, cron
    }

    package static let minuteChoices = [5, 10, 15, 20, 30]
    package static let hourChoices = [1, 2, 3, 4, 6, 8, 12]

    package var cron: String {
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
    package static func weekday(_ d: Int) -> String {
        [L.text("周日"), L.text("周一"), L.text("周二"), L.text("周三"), L.text("周四"), L.text("周五"), L.text("周六")][d % 7]
    }
}

/// A schedule as its form holds it: which shape is chosen, and what each shape says, kept while
/// another is looked at.
package struct ScheduleDraft: Equatable {
    /// Which shape of schedule; nil for none.
    package var often: ClockSchedule.Kind? = .daily
    package var minutes = 15
    package var hours = 1
    package var hour = 9
    package var minute = 0
    package var weekday = 1
    package var monthDay = 1
    package var cron = ""

    package init() {}

    /// Of expression `written` (nil: no schedule), which the server reads as `shape`.
    package init(_ written: String?, shape: JSON) {
        guard let written else { often = nil; return }
        cron = written
        often = ClockSchedule.Kind(rawValue: shape["kind"].str) ?? .cron
        minutes = shape["minutes"].int ?? minutes
        hours = shape["hours"].int ?? hours
        hour = shape["hour"].int ?? hour
        minute = shape["minute"].int ?? minute
        if often == .weekly { weekday = shape["day"].int ?? weekday }
        if often == .monthly { monthDay = shape["day"].int ?? monthDay }
    }

    /// The schedule it says; nil for none.
    package var schedule: ClockSchedule? { often.map(schedule) }

    /// The schedule it says in shape `kind`.
    package func schedule(_ kind: ClockSchedule.Kind) -> ClockSchedule {
        switch kind {
        case .minutes: .minutes(minutes)
        case .hours: .hours(hours)
        case .daily: .daily(hour: hour, minute: minute)
        case .weekdays: .weekdays(hour: hour, minute: minute)
        case .weekly: .weekly(day: weekday, hour: hour, minute: minute)
        case .monthly: .monthly(day: monthDay, hour: hour, minute: minute)
        case .cron: .cron(cron.trimmingCharacters(in: .whitespaces))
        }
    }
}

/// What the server said of a schedule being set.
package struct ScheduleCheck: Equatable {
    /// 「接下来：… ·」「…」, as the server writes when it comes round, each time a piece that stays on one line; empty while unknown.
    package var upcoming: [String] = []
    /// Why it is not a schedule.
    package var problem: String?

    package init(upcoming: [String] = [], problem: String? = nil) {
        self.upcoming = upcoming
        self.problem = problem
    }

    /// Why a form with this schedule cannot be saved yet; nil when it can.
    package var missing: String? { problem ?? (upcoming.isEmpty ? L.text("正在核对时间") : nil) }
}

extension AppStore {
    /// What the server says of schedule `draft`, read in Janus's time zone.
    package func check(_ draft: ScheduleDraft) async -> ScheduleCheck {
        guard let cron = draft.schedule?.cron else { return ScheduleCheck() }
        if cron.isEmpty { return ScheduleCheck(problem: L.text("写一条 5 段的 cron 表达式：分 时 日 月 星期")) }
        do {
            return ScheduleCheck(upcoming: try await api.get("/api/loops/schedule?cron=\(API.q(cron))")["upcoming"].array.compactMap(\.string))
        } catch let e as APIError {
            return ScheduleCheck(problem: e.message)
        } catch {
            return ScheduleCheck(problem: Problem.of(error).line)
        }
    }

    /// The time zone schedules are read in, by its name.
    package var scheduleZone: String { timeZone?["using"].string ?? NSTimeZone.default.identifier }
}
