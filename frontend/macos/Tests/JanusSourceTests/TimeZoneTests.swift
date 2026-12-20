import Foundation
import Testing

/// A time of day the person sets (a Loop's, the daily brief's) is an hour and a minute in Janus's
/// time zone, and a moment the app shows is written by the server in that zone or by the app's
/// formatters, which follow `NSTimeZone.default` (set to Janus's zone, `AppStore.loadTimeZone`).
/// What converts through this Mac's own zone instead is not used: a `DatePicker` shows its time in
/// `TimeZone.current` while `Calendar.current` reads it back in Janus's, so 08:30 picked became
/// another hour (the brief's panel did this); `TimeZone.current` and the `Date.FormatStyle` ways of
/// writing a date stay on the system's zone.
@Test func noTimeGoesThroughThisMacsOwnZone() throws {
    let banned = ["DatePicker(", "TimeZone.current", ".formatted(date:", "Date.FormatStyle", "style: .time", "style: .date", "(.dateTime"]
    let found = try banned.flatMap { b in try lines(containing: b).map { "\($0): \(b)" } }
    #expect(found.isEmpty, "converts a time through this Mac's zone: \(found)")
}
