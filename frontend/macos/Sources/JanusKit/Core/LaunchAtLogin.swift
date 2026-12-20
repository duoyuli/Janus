import Foundation
import Observation
import ServiceManagement

/// Settings › 通用 › 开机时打开: Janus.app as a login item of this Mac (`SMAppService.mainApp`).
/// Off until the person turns it on. macOS keeps whether it is on, and the person can change it in
/// System Settings › General › Login Items too, so the state is read from macOS, never stored here.
// @project-doc docs/architecture/20261031-frontend.md#launch_at_login
@MainActor @Observable final class LaunchAtLogin {
    /// What macOS says of Janus as a login item.
    enum State: String {
        case off
        case on
        /// Registered, waiting for the person to allow it in System Settings.
        case needsApproval
        /// Not a Janus.app (`swift run`, the test's plain binary): there is nothing to open at login.
        case unavailable
    }

    static let shared = LaunchAtLogin(item: Snapshots.active ? MemoryLoginItem() : MainAppLoginItem())

    private let item: LoginItem
    private(set) var state: State

    init(item: LoginItem) {
        self.item = item
        state = item.state
    }

    /// Reads the state again: the person may have changed it in System Settings meanwhile.
    func refresh() { state = item.state }

    /// Turns it on or off; when macOS refuses, the state stays what macOS says and the error is
    /// the caller's to show.
    func set(_ on: Bool) throws {
        defer { refresh() }
        if on { try item.register() } else { try item.unregister() }
    }

    func openSystemSettings() { item.openSystemSettings() }
}

/// What registers Janus to open at login: macOS for Janus.app, memory for an app a test drives.
@MainActor protocol LoginItem {
    var state: LaunchAtLogin.State { get }
    func register() throws
    func unregister() throws
    func openSystemSettings()
}

@MainActor struct MainAppLoginItem: LoginItem {
    var state: LaunchAtLogin.State {
        guard Bundle.main.bundleURL.pathExtension == "app" else { return .unavailable }
        switch SMAppService.mainApp.status {
        case .enabled: return .on
        case .requiresApproval: return .needsApproval
        default: return .off
        }
    }

    func register() throws { try SMAppService.mainApp.register() }
    func unregister() throws { try SMAppService.mainApp.unregister() }
    func openSystemSettings() { SMAppService.openSystemSettingsLoginItems() }
}

/// The login item of an app a test drives: the switch works, and this Mac's login items stay as
/// they are.
@MainActor final class MemoryLoginItem: LoginItem {
    private(set) var state: LaunchAtLogin.State = .off
    func register() throws { state = .on }
    func unregister() throws { state = .off }
    func openSystemSettings() {}
}
