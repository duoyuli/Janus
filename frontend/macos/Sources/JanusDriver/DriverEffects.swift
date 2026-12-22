import AppKit
import Foundation
import JanusPlatform

/// The effects of an app a test drives (`SystemEffects`): nothing reaches the person's browser,
/// Finder, clipboard, notifications, login items or GitHub. What the app would have opened, shown in
/// Finder or copied is kept for `state`; a sign-in page is followed as a browser would, back to the service.
// @project-doc docs/operations/20261217-macos_tests.md#seams
package final class DriverEffects: SystemEffects {
    /// The pages and files the app would have opened, in the browser or in their app, oldest first.
    private(set) var opened: [URL] = []
    /// The files and folders the app would have shown in Finder, oldest first.
    private(set) var revealed: [URL] = []
    /// What the app last put on the clipboard for the person.
    private(set) var copied: String?
    /// The last question the app asked (`ask`) since the test said what it answers: no, until it says yes.
    private(set) var asked: NSAlert?
    var answer = false { didSet { asked = nil } }
    /// Whether the app is out of the person's way (`QuietWindows`): then it never comes forward.
    let quiet: Bool

    init(quiet: Bool) { self.quiet = quiet }

    package func open(_ url: URL) { opened.append(url) }
    package func open(_ url: URL, withApp app: String) { opened.append(url) }
    package func reveal(_ url: URL) { revealed.append(url) }
    package func signIn(at url: URL) async { _ = try? await URLSession.shared.data(from: url) }
    package func copy(_ text: String) { copied = text }
    package func announce(_ text: String) {}
    package func ask(_ alert: NSAlert) -> Bool {
        asked = alert
        return answer
    }
    package func activate() { if !quiet { NSApp.activate(ignoringOtherApps: true) } }
    package var notifies: Bool { false }
    package var updates: Bool { false }
    package let loginItem: any LoginItem = MemoryLoginItem()
}

/// The login item of an app a test drives: the switch works, and this Mac's login items stay as
/// they are.
@MainActor final class MemoryLoginItem: LoginItem {
    private(set) var state: LaunchAtLogin.State = .off
    func register() throws { state = .on }
    func unregister() throws { state = .off }
    func openSystemSettings() {}
}
