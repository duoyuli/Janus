import JanusDesign
import JanusPlatform
import JanusWire
import SwiftUI

/// What the app is built with, once, by its composition root (`AppDelegate`): the services that
/// outlive a store (the server can restart under one app), and how the app meets the world outside
/// its windows. Every store gets the same ones, the demonstration's too. An app a test drives gets
/// the driver's effects, probes and tap (`Snapshots`); the person's app gets its own effects and
/// none of the others.
@MainActor
package final class AppServices {
    package let effects: any SystemEffects
    package let updater: Updater
    package let notifier: Notifier
    package let launchAtLogin: LaunchAtLogin
    package let sendKey: SendKeySetting
    package let avatars = AvatarImages()
    package let diagrams = DiagramPainter()
    /// The document and diff review windows.
    package let windows = SideWindows()
    /// The driver's probes, put in every window's environment (`appEnvironment`).
    let probes: (any Probes)?
    /// The driver's tap on what the service answers.
    package let tap: (any ResponseTap)?

    package init(effects: any SystemEffects, defaults: UserDefaults = .janus, probes: (any Probes)? = nil, tap: (any ResponseTap)? = nil) {
        self.effects = effects
        updater = Updater(defaults: defaults, app: effects.updates)
        notifier = Notifier(posts: effects.notifies)
        launchAtLogin = LaunchAtLogin(item: effects.loginItem)
        sendKey = SendKeySetting(defaults: defaults)
        self.probes = probes
        self.tap = tap
    }
}

extension View {
    /// What every window's views read from the app's services: the send key, the employees'
    /// pictures, what draws diagrams, the driver's probes, and copying, opening links and files and showing them in
    /// Finder through the app's effects (`\.copy`, `\.openURL`, `\.openWithApp`, `\.reveal`).
    /// Each window's root sets it: a window of its own (a document, a diff) does not inherit the
    /// main window's environment.
    package func appEnvironment(_ services: AppServices) -> some View {
        modifier(AppEnvironment(services: services))
    }
}

private struct AppEnvironment: ViewModifier {
    let services: AppServices

    func body(content: Content) -> some View {
        // Read here, so a change of the setting reaches every composer and hint below.
        let sendKey = services.sendKey.value
        content
            .environment(\.sendKey, sendKey)
            .environment(\.avatarImage, { [avatars = services.avatars] in avatars.image($0) })
            .environment(\.diagrams, services.diagrams)
            .environment(\.probes, services.probes)
            .environment(\.copy, { [effects = services.effects] in effects.copy($0) })
            .environment(\.reveal, { [effects = services.effects] in effects.reveal($0) })
            .environment(\.openWithApp, { [effects = services.effects] in effects.open($0, withApp: $1) })
            .environment(\.openURL, OpenURLAction { [effects = services.effects] url in
                effects.open(url)
                return .handled
            })
    }
}
