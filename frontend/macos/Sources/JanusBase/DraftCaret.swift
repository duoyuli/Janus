import Foundation

/// Where the caret is in a draft, counted as AppKit and the server do (UTF-16). It is of that text only: once
/// the draft is another, it says nothing.
package struct DraftCaret: Equatable, Sendable {
    package let text: String
    package let at: Int

    package init(_ text: String, at: Int) {
        self.text = text
        self.at = at
    }

    /// What of `draft` is before the caret and what after it; all of it before where nothing says where it is.
    package static func cut(_ draft: String, at caret: DraftCaret?) -> (before: String, after: String) {
        guard let caret, caret.text == draft else { return (draft, "") }
        let text = draft as NSString
        let at = min(max(0, caret.at), text.length)
        return (text.substring(to: at), text.substring(from: at))
    }
}
