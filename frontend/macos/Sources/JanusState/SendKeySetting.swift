import Foundation
import JanusDesign
import Observation

/// The send key in use, one for the whole app (`AppServices.sendKey`): the settings pane writes it,
/// and every window's root hands it to its composers and hints (`EnvironmentValues.sendKey`), so a
/// change reaches the ones already open.
@MainActor @Observable package final class SendKeySetting {
    private static let key = "janus.sendKey"
    private let defaults: UserDefaults

    package var value: SendKey {
        didSet { defaults.set(value.rawValue, forKey: Self.key) }
    }

    init(defaults: UserDefaults) {
        self.defaults = defaults
        value = defaults.string(forKey: Self.key).flatMap(SendKey.init(rawValue:)) ?? .standard
    }
}
