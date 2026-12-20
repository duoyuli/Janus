import SwiftUI
import Testing
@testable import JanusKit

/// A busy flag is up from the click: a second click while the work runs does nothing, and the
/// flag comes down once it is done.
@MainActor @Test func aSecondClickWhileBusyDoesNothing() async throws {
    var flag = false
    var sent = 0
    let busy = Binding(get: { flag }, set: { flag = $0 })
    busy.run { sent += 1; try? await Task.sleep(for: .milliseconds(30)) }
    #expect(flag, "up before the task starts")
    busy.run { sent += 1 }
    for _ in 0..<100 where flag { try await Task.sleep(for: .milliseconds(10)) }
    #expect(sent == 1 && !flag)
}
