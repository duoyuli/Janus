import AppKit
import JanusBase
import SwiftUI

/// What the app does outside its own windows that a test driving it must not do: open a page in the
/// browser or a file in its app, show a file in Finder, follow a sign-in page, put text on the clipboard, read a problem out, bring itself
/// forward, post system notifications, register as a login item, look for updates. The app does
/// them (`LiveEffects`); the end-to-end driver keeps them for its `state` instead and leaves the
/// person alone. The composition root picks one.
// @project-doc docs/operations/20261217-macos_tests.md#seams
@MainActor
package protocol SystemEffects: AnyObject {
    /// Opens `url`: a page in the browser, a file or a folder in its app.
    func open(_ url: URL)
    /// Opens file `url` in the app with bundle id `app` (a picture in Preview); where that app is
    /// missing, in the app that opens it.
    func open(_ url: URL, withApp app: String)
    /// Shows file or folder `url` selected in Finder (「在 Finder 中显示」).
    func reveal(_ url: URL)
    /// Goes to sign-in page `url`, which leads back to the service once done.
    func signIn(at url: URL) async
    /// Puts text the app made for the person (what did not fit a feedback link) on the clipboard.
    func copy(_ text: String)
    /// Reads `text` out to VoiceOver.
    func announce(_ text: String)
    /// Asks the person `alert` and waits for the answer: whether they chose its first button.
    func ask(_ alert: NSAlert) -> Bool
    /// Brings the app forward (a click on the menu bar icon or a notification).
    func activate()
    /// Whether system notifications are posted.
    var notifies: Bool { get }
    /// The app that looks for updates and swaps itself for them.
    var updates: UpdatingApp { get }
    /// What registers the app to open at login.
    var loginItem: any LoginItem { get }
}

/// The app's own effects: the person's browser, Finder, clipboard, VoiceOver and login items.
package final class LiveEffects: SystemEffects {
    package init() {}
    package func open(_ url: URL) { NSWorkspace.shared.open(url) }
    package func open(_ url: URL, withApp app: String) {
        guard let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: app) else { return open(url) }
        NSWorkspace.shared.open([url], withApplicationAt: app, configuration: NSWorkspace.OpenConfiguration())
    }
    package func reveal(_ url: URL) { NSWorkspace.shared.activateFileViewerSelecting([url]) }
    package func signIn(at url: URL) async { NSWorkspace.shared.open(url) }
    package func copy(_ text: String) { copyText(text) }
    package func announce(_ text: String) { AccessibilityNotification.Announcement(text).post() }
    package func ask(_ alert: NSAlert) -> Bool { alert.runModal() == .alertFirstButtonReturn }
    package func activate() { NSApp.activate(ignoringOtherApps: true) }
    package var notifies: Bool { true }
    package var updates: UpdatingApp { .running }
    package let loginItem: any LoginItem = MainAppLoginItem()
}
