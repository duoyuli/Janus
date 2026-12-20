import Foundation
import Testing
@testable import JanusBase
@testable import JanusKit
@testable import JanusPlatform
@testable import JanusWire

/// The window shows the pages only while the server serves (`AppModel.kept`): a server that exits
/// after start-up closes the store and the window goes back to the start-up page with its retry.
/// The store's API points at a closed port.
@MainActor
struct AppModelTests {
    private func store() -> AppStore { AppStore(api: API(base: URL(string: "http://127.0.0.1:9")!), services: .forTests()) }

    @Test func aReadyServerKeepsTheStore() {
        let s = store()
        #expect(AppModel.kept(s, in: .ready) === s)
        #expect(AppModel.kept(nil, in: .ready) == nil)
    }

    @Test func aServerThatStopsServingDropsAndClosesTheStore() async {
        for phase: Backend.Phase in [.failed(Backend.exited(1, log: "")), .starting("…"), .stale("…"), .held("…")] {
            let s = store()
            var fired = false
            s.wake("test", at: L.nowMs() + 50) { fired = true }
            #expect(AppModel.kept(s, in: phase) == nil)
            // Closed: what it set to happen later does not.
            try? await Task.sleep(nanoseconds: 200_000_000)
            #expect(!fired)
        }
    }
}
