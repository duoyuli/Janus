import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// A proposal that could not be read is not said to be taken care of: the service gone shows as
/// a problem with 「重试」, and no sheet opens. The store's API points at a closed port.
@MainActor @Test func aProposalNotReadIsNotSaidToBeHandled() async throws {
    let stores = AppStores.forTests(API(base: URL(string: "http://127.0.0.1:9")!))
    let s = stores.root
    s.present(.solo("c1"))
    let run = try #require(s.run)
    await s.openProposal(run, 3)
    #expect(s.toast == nil, "not 「已经处理过」")
    #expect(s.proposalSheet == nil)
    let p = try #require(s.problems.last)
    #expect(p.context == L.text("打不开这一批数字员工") && s.problemRetries[p.id] != nil)
}
