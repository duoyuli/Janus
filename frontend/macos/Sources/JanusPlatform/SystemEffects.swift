import AppKit
import JanusBase
import SwiftUI

/// What the app does outside its own windows that a test driving it must not do: open a page in the
/// browser, follow a sign-in page, put text on the clipboard, read a problem out, bring itself
/// forward, post system notifications, register as a login item, look for updates. The app does
/// them (`LiveEffects`); the end-to-end driver keeps them for its `state` instead and leaves the
/// person alone. The composition root picks one.
// @project-doc docs/operations/20261217-macos_tests.md#seams
@MainActor
package protocol SystemEffects: AnyObject {
    /// Opens `url`: a page in the browser, a file or a folder in its app.
    func open(_ url: URL)
    /// Goes to sign-in page `url`, which leads back to the service once done.
    func signIn(at url: URL) async
    /// Puts text the app made for the person (what did not fit a feedback link) on the clipboard.
    func copy(_ text: String)
    /// Reads `text` out to VoiceOver.
    func announce(_ text: String)
    /// Brings the app forward (a click on the menu bar icon or a notification).
    func activate()
    /// Whether system notifications are posted.
    var notifies: Bool { get }
    /// Whether the app looks for updates and swaps itself for them.
    var updates: Bool { get }
    /// What registers the app to open at login.
    var loginItem: any LoginItem { get }
}

/// The app's own effects: the person's browser, clipboard, VoiceOver and login items.
package final class LiveEffects: SystemEffects {
    package init() {}
    package func open(_ url: URL) { NSWorkspace.shared.open(url) }
    package func signIn(at url: URL) async { NSWorkspace.shared.open(url) }
    package func copy(_ text: String) { copyText(text) }
    package func announce(_ text: String) { AccessibilityNotification.Announcement(text).post() }
    package func activate() { NSApp.activate(ignoringOtherApps: true) }
    package var notifies: Bool { true }
    package var updates: Bool { true }
    package let loginItem: any LoginItem = MainAppLoginItem()
}
