import AppKit
import SwiftUI

/// Which key sends what is typed in a composer (the goal box, a session, a chat): ⌘↩, with ↩
/// starting a new line, or ↩, with ⇧↩ starting a new line. Saved per user in `janus.sendKey` (`SendKeySetting`)
/// (Settings › 通用); every composer and its hints follow the setting at once.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#send_key
enum SendKey: String, CaseIterable, Identifiable {
    case commandReturn
    case returnKey = "return"

    static let standard = SendKey.returnKey

    var id: String { rawValue }

    /// The sending shortcut as hints write it.
    var symbol: String { self == .commandReturn ? "⌘↩" : "↩" }

    /// The setting's choice in Settings › 通用.
    var title: String { self == .commandReturn ? L.text("⌘↩ 发送") : L.text("↩ 发送") }

    /// How to start a new line, and what else sends, for the setting's explanation.
    var note: String { self == .commandReturn ? L.text("现在 ↩ 换行。") : L.text("现在 ⇧↩ 换行，⌘↩ 也能发送。") }

    /// Whether a key press sends. Only Return (36) and keypad Enter (76) can; ⌘ with either
    /// always sends, so the habit carries over after switching. With `.returnKey` a bare ↩ sends
    /// too, and ⇧, ⌥ or ⌃ with it leave it to the text view, which starts a new line.
    func sends(keyCode: UInt16, modifiers: NSEvent.ModifierFlags) -> Bool {
        guard [36, 76].contains(keyCode) else { return false }
        let held = modifiers.intersection([.command, .shift, .option, .control])
        if held.contains(.command) { return true }
        return self == .returnKey && held.isEmpty
    }
}

private struct SendKeyKey: EnvironmentKey {
    static let defaultValue = SendKey.standard
}

extension EnvironmentValues {
    /// The send key in use (`SendKeySetting`), for composers and their hints; given by each window's
    /// root.
    var sendKey: SendKey {
        get { self[SendKeyKey.self] }
        set { self[SendKeyKey.self] = newValue }
    }
}
