import AppKit

/// Puts `s` on the clipboard, as every 「复制」 does.
package func copyText(_ s: String) {
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(s, forType: .string)
}
