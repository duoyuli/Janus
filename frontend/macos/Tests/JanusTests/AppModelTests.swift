import Foundation
@testable import JanusBase
@testable import JanusPlatform
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// The window shows the pages only while the server serves (`AppModel.kept`): a server that exits
/// after start-up closes the stores and the window goes back to the start-up page with its retry.
/// The stores' API points at a closed port.
@MainActor
struct AppModelTests {
    @Test func aReadyServerKeepsTheStore() {
        let s = AppStores.forTests()
        #expect(AppModel.kept(s, in: .ready) === s)
        #expect(AppModel.kept(nil, in: .ready) == nil)
    }

    @Test func aServerThatStopsServingDropsAndClosesTheStore() async {
        for phase: Backend.Phase in [.failed(Backend.exited(1, log: "")), .starting("…"), .stale("…"), .held("…")] {
            let s = AppStores.forTests()
            var fired = false
            s.root.wake("test", at: L.nowMs() + 50) { fired = true }
            #expect(AppModel.kept(s, in: phase) == nil)
            // Closed: what it set to happen later does not.
            try? await Task.sleep(nanoseconds: 200_000_000)
            #expect(!fired)
        }
    }
}
