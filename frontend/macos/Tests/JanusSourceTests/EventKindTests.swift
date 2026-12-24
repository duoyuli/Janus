import Foundation
import Testing

/// The server's `EventKind` and the app's name the same kinds: one the app does not know reads as
/// `.unknown`, and the audit log files it under the wrong filter.
@Test func theAppKnowsEveryKindOfEventTheServerWrites() throws {
    let rust = try String(contentsOf: repo.appendingPathComponent("backend/crates/janus-model/src/record/events.rs"), encoding: .utf8)
    let swift = try String(contentsOf: repo.appendingPathComponent("frontend/macos/Sources/JanusWire/EventKind.swift"), encoding: .utf8)
    // Up to the closing brace of each: the file goes on with other enums.
    let server = try #require(rust.components(separatedBy: "pub enum EventKind {").dropFirst().first?.components(separatedBy: "\n    }").first)
    let written = Set(server.matches(of: #/^ +[A-Z]\w* = "([^"]+)",/#.anchorsMatchLineEndings()).map { String($0.1) })
    // `unknown` has no text of its own in the app.
    let known = Set(swift.matches(of: #/^ +case \w+ = "([^"]+)"/#.anchorsMatchLineEndings()).map { String($0.1) } + ["unknown"])
    #expect(written.count > 100, "this check no longer finds the server's kinds")
    #expect(written.subtracting(known).isEmpty, "add to EventKind.swift: \(written.subtracting(known).sorted())")
    #expect(known.subtracting(written).isEmpty, "the server has no such kind: \(known.subtracting(written).sorted())")
}
