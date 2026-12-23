import Foundation
@testable import JanusBase
@testable import JanusShell
@testable import JanusState
@testable import JanusWire
import Testing

/// Finding this Mac's addresses takes the server a moment, so an answer may come after the person
/// has gone on: what they did last is what shows.
@MainActor
struct OtherDevicesTests {
    private func store(_ server: SlowServer) -> AppStore { AppStores.forTests(API(replay: server)).root }

    /// The links asked for from one card do not take the place of another's asked for after it, nor
    /// show once the card is gone.
    @Test func onlyTheLastCardAskedFromShowsItsLinks() async {
        let server = SlowServer(slow: "/artifacts/a1/")
        let s = store(server)
        let first = Task { await s.showLinks(run: "r", owner: .run, artifact: "a1", card: "one") }
        await server.asked()
        await s.showLinks(run: "r", owner: .run, artifact: "a2", card: "two")
        #expect(s.artifactLinks?.card == "two")
        server.go()
        await first.value
        #expect(s.artifactLinks?.card == "two")

        let gone = Task { await s.showLinks(run: "r", owner: .run, artifact: "a1", card: "one") }
        await server.asked()
        s.hideLinks(card: "one")
        server.go()
        await gone.value
        #expect(s.artifactLinks?.card == "two", "another card's stay")
        s.hideLinks(card: "two")
        #expect(s.artifactLinks == nil)
    }

    /// Turned off while Settings was still being read: the switch stays as the person put it.
    @Test func aReadFromBeforeDoesNotTurnTheSwitchBack() async {
        let server = SlowServer(slow: "/api/other-devices")
        let s = store(server)
        let read = Task { await s.loadOtherDevices() }
        await server.asked()
        await s.setOtherDevices(false)
        let chosen = s.otherDevices
        #expect(chosen != nil)
        server.go()
        await read.value
        #expect(s.otherDevices == chosen && s.otherDevices?["enabled"].bool != true)
    }
}

/// Answers a path with `slow` in it only when told to (`go`), any other at once.
private final class SlowServer: ServedReplay, @unchecked Sendable {
    private let slow: String
    private let came = DispatchSemaphore(value: 0)
    private let release = DispatchSemaphore(value: 0)

    init(slow: String) { self.slow = slow }

    /// Until the slow one is asked for.
    func asked() async {
        await withCheckedContinuation { c in
            DispatchQueue.global().async { _ = self.came.wait(timeout: .now() + 10); c.resume() }
        }
    }

    func go() { release.signal() }

    func answer(_ path: String) -> JSON {
        if path.contains(slow) {
            came.signal()
            _ = release.wait(timeout: .now() + 10)
        }
        return ["enabled": true, "detail": "", "about": "", "list": []]
    }

    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { $0.finish() } }
}
