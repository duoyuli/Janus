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
    let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources").standardizedFileURL
    let banned = ["DatePicker(", "TimeZone.current", ".formatted(date:", "Date.FormatStyle", "style: .time", "style: .date", "(.dateTime"]
    var found: [String] = []
    for case let url as URL in FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil)! where url.pathExtension == "swift" {
        for (n, line) in try String(contentsOf: url, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let code = line.split(separator: "//", maxSplits: 1, omittingEmptySubsequences: false).first ?? ""
            for b in banned where code.contains(b) { found.append("\(url.lastPathComponent):\(n + 1): \(b)") }
        }
    }
    #expect(found.isEmpty, "converts a time through this Mac's zone: \(found)")
}
