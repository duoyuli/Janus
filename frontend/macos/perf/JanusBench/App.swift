import AppKit
import JanusBase
import JanusPlatform
import JanusState
import JanusWire

/// The app's stores, on a service that is not there.
@MainActor enum App {
    static let service = StandIn()
    static let store = AppStore(api: API(replay: service), services: AppServices(effects: NoEffects(), defaults: UserDefaults(suiteName: "janus-bench")!))
}

/// The service of a measurement: one diff to read, and nothing else.
final class StandIn: ServedReplay, @unchecked Sendable {
    var diff = JSON.null
    func answer(_ path: String) -> JSON { path.contains("/diff?") ? diff : [:] }
    func wrote(_ method: String, _ path: String, _ body: JSON) {}
    func stream(ready: Bool) -> AsyncThrowingStream<API.StreamItem, Error> { AsyncThrowingStream { _ in } }
}

/// What the app does to this Mac, of which a measurement does none.
final class NoEffects: SystemEffects {
    func open(_ url: URL) {}
    func open(_ url: URL, withApp app: String) {}
    func reveal(_ url: URL) {}
    func signIn(at url: URL) async {}
    func copy(_ text: String) {}
    func announce(_ text: String) {}
    func ask(_ alert: NSAlert) -> Bool { false }
    func activate() {}
    var notifies: Bool { false }
    let updates = UpdatingApp(version: "0", bundle: URL(fileURLWithPath: "/nonexistent"), releases: nil)
    let loginItem: any LoginItem = Never()

    private final class Never: LoginItem {
        let state = LaunchAtLogin.State.off
        func register() throws {}
        func unregister() throws {}
        func openSystemSettings() {}
    }
}
