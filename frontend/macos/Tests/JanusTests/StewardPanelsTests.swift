import Foundation
@testable import JanusSteward
import Testing

/// Folders just added stay marked for their own moment: a second add does not clear the first's
/// marks early, and the first's time running out does not clear a folder added again since.
@MainActor @Test func twoAddsKeepTheirOwnFreshMarks() async throws {
    let p = StewardPanels()
    p.freshFor = .milliseconds(200)
    p.markFresh(["/a"])
    try await Task.sleep(for: .milliseconds(120))
    p.markFresh(["/b", "/a"])
    #expect(Set(p.freshFolders.keys) == ["/a", "/b"])
    try await Task.sleep(for: .milliseconds(120))
    #expect(Set(p.freshFolders.keys) == ["/a", "/b"], "the first add's time is up, but /a was added again since")
    try await Task.sleep(for: .milliseconds(400))
    #expect(p.freshFolders.isEmpty)
}
