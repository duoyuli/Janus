import AppKit
import JanusBase
@testable import JanusDriver
import JanusPlatform
@testable import JanusShell
@testable import JanusState
import JanusWire

extension AppServices {
    /// The services of a store under test: the driver's effects, so nothing reaches the browser,
    /// the clipboard, notifications, login items or GitHub.
    @MainActor static func forTests() -> AppServices { AppServices(effects: DriverEffects(quiet: true)) }
}

extension AppStores {
    /// The stores of a server at `api` (by default one that is not there), assembled as the app
    /// assembles them. What the app remembers on this Mac is forgotten first, as it outlives the test that
    /// set it and the run of the tests; `relaunched` keeps it, as opening the app again does.
    @MainActor static func forTests(_ api: API = API(base: URL(string: "http://127.0.0.1:9")!), permissions: MacPermissions? = nil, relaunched: Bool = false) -> AppStores {
        _ = iconForTests
        if !relaunched {
            for key in UserDefaults.janus.dictionaryRepresentation().keys where key.hasPrefix("janus.") { UserDefaults.janus.removeObject(forKey: key) }
        }
        return AppStores.assemble(.forTests())(api, permissions)
    }

    /// An icon for the app, drawn to the margin the app's own has, set once and before anything reads one: the settings show it. The tests'
    /// process has none of its own, and to read that asks macOS' icon service, which on GitHub's Intel Macs never answered: the main thread waited for it
    /// for good.
    @MainActor private static let iconForTests: Void = {
        NSApplication.shared.applicationIconImage = NSImage(size: CGSize(width: 100, height: 100), flipped: false) {
            NSColor.brown.setFill()
            $0.insetBy(dx: 10, dy: 10).fill()
            return true
        }
    }()
}
