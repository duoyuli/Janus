import AppKit
import Foundation
import JanusPlatform

/// The effects of an app a test drives (`SystemEffects`): nothing reaches the person's browser,
/// Finder, clipboard, notifications, login items or GitHub, and the app is never swapped for another. What the app would have opened, shown in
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

    /// The versions the app would have put in its place, oldest first.
    private(set) var installed: [URL] = []
    private let standIn: [String: String]?

    /// `updates` stands in for the app and its releases (`JANUS_E2E_UPDATES`, a JSON object: the
    /// `version`, `bundle` and `icon` of the app, `releases` where they are, on this Mac): it is updated for
    /// real up to the swap. Without one the app has no updates.
    init(quiet: Bool, updates: String? = nil) {
        self.quiet = quiet
        standIn = updates.flatMap { try? JSONDecoder().decode([String: String].self, from: Data($0.utf8)) }
    }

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
    package private(set) lazy var updates: UpdatingApp = {
        guard let s = standIn, let version = s["version"], let bundle = s["bundle"], let releases = s["releases"].flatMap(URL.init(string:)) else {
            return UpdatingApp(version: UpdatingApp.running.version, bundle: UpdatingApp.running.bundle, releases: nil)
        }
        // The app built for a test has no icon of its own; the page shows it as large as it gets.
        if let icon = s["icon"].flatMap(NSImage.init(contentsOfFile:)) { NSApplication.shared.applicationIconImage = icon }
        return UpdatingApp(version: version, bundle: URL(fileURLWithPath: bundle), releases: releases) { [weak self] new in self?.installed.append(new) }
    }()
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
