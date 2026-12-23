import Foundation

/// What a version changed, as the update page shows it. The text comes from CHANGELOG.md, Chinese
/// then English: from the GitHub release for a newer version, where how to install the DMG follows
/// under a rule, and from the app's own resources for the one running (package.sh).
// @project-doc docs/architecture/20261031-frontend.md#release_notes
package enum ReleaseNotes {
    /// The changes in `raw` (Markdown) in one language: how to install the DMG and GitHub's own
    /// links left out. Notes written in one language only are shown as they are; empty when there
    /// is nothing about changes.
    package static func text(_ raw: String, english: Bool) -> String {
        let lines = raw.replacingOccurrences(of: "\r\n", with: "\n").split(separator: "\n", omittingEmptySubsequences: false)
        // Everything under the rule is about installing.
        let changes = lines.prefix { $0.trimmingCharacters(in: .whitespaces) != "---" }
        let parts = changes.split { $0.allSatisfy(\.isWhitespace) }.map { $0.joined(separator: "\n") }
            // The first releases had no rule and no changes: only how to install, and GitHub's link.
            .filter { part in !["下载 Janus-", "Download Janus-", "**Full Changelog**"].contains(where: part.hasPrefix) }
        let mine = parts.filter { isEnglish($0) == english }
        return (mine.isEmpty ? parts : mine).joined(separator: "\n\n")
    }

    /// Whether a part is English: more words in Latin letters than Chinese characters. A name or a
    /// command in the other language does not outweigh the sentence it is in.
    private static func isEnglish(_ text: String) -> Bool {
        var words = 0, characters = 0, inWord = false
        for u in text.unicodeScalars {
            let latin = u.isASCII && u.properties.isAlphabetic
            if latin && !inWord { words += 1 }
            inWord = latin
            if (0x4E00...0x9FFF).contains(u.value) { characters += 1 }
        }
        return words > characters
    }
}
