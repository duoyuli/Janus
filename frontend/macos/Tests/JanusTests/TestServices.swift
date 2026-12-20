import Foundation
@testable import JanusKit

extension AppServices {
    /// The services of a store under test: the driver's effects, so nothing reaches the browser,
    /// the clipboard, notifications, login items or GitHub.
    @MainActor static func forTests() -> AppServices { AppServices(effects: DriverEffects(quiet: true)) }
}
