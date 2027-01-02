import AppKit
import JanusBase
import JanusPlatform
import JanusShell
import JanusState
import JanusWire

/// The app's stores, on a service that is not there.
@MainActor enum App {
    static let service = StandIn()
    static let services = AppServices(effects: NoEffects(), defaults: UserDefaults(suiteName: "janus-bench")!)
    static let store = AppStore(api: API(replay: service), services: services)

    /// All of the app's stores, with what it reads first; `showing` is the conversation it opened on.
    static func stores(showing chat: String? = nil) -> AppStores {
        let stores = AppStores.assemble(services)(API(replay: service), nil)
        read {
            await stores.root.loadMeta()
            await stores.root.loadSetup()
            await stores.root.loadRuns()
        }
        if let chat {
            stores.root.open(.solo(chat))
            read { while stores.root.run?.shown.events.isEmpty != false { await Task.yield() } }
        }
        return stores
    }

    /// Does `work`, and comes back once it is done.
    static func read(_ work: @escaping @MainActor () async -> Void) {
        var done = false
        Task { await work(); done = true }
        while !done { RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.005)) }
    }
}

/// The service of a measurement: one diff to read, `chat-N` as a conversation of N turns, and for the rest what the demonstration's recording has.
final class StandIn: ServedReplay, @unchecked Sendable {
    var diff = JSON.null
    private let recorded = TourTape.bundled("zh").map(TourReplay.init)

    func answer(_ path: String) -> JSON {
        if path.contains("/diff?") { return diff }
        guard let chat = path.firstMatch(of: #/solos/chat-(\d+)(/view)?\?/#) else { return recorded?.answer(path) ?? [:] }
        let turns = Int(chat.1)!
        if chat.2 != nil { return Sample.view(turns: turns, seq: 1) }
        return ["run": ["id": .string("chat-\(turns)"), "kind": "chat", "status": "running", "goal": "导出", "workdir": "/w/app", "start": 1_000_000], "seq": 1, "events": [], "live": true]
    }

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
