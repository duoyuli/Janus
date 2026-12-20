import Foundation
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
    /// assembles them.
    @MainActor static func forTests(_ api: API = API(base: URL(string: "http://127.0.0.1:9")!), permissions: MacPermissions? = nil) -> AppStores {
        AppStores.assemble(.forTests())(api, permissions)
    }
}
