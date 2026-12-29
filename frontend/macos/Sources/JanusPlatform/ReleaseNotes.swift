import Foundation
import JanusBase

/// What a version changed, as its page (「更新内容」) shows it. The text is release_notes.py's, from CHANGELOG.md: the changes
/// by kind, each its first sentence on a line and the rest under it, Chinese, then English folded. It comes from the GitHub release for a newer version, where the downloads
/// follow, and from the app's own resources for the one running (package.sh).
package enum ReleaseNotes {
    /// The changes in `raw` (Markdown) in one language: without the tags that fold the English on GitHub, and what
    /// follows. Notes written in one language only are shown as they are.
    package static func text(_ raw: String, english: Bool) -> String {
        let lines = raw.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        // Everything under the rule is about downloading.
        let changes = lines.prefix { $0.trimmingCharacters(in: .whitespaces) != "---" }
        let parts = changes.split(maxSplits: 1, omittingEmptySubsequences: false) { isTag($0, "<details>") }
        let mine = english && parts.count > 1 ? parts[1].prefix { !isTag($0, "</details>") } : parts[0]
        return mine.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Whether a line is the one that folds or ends the fold: between comments, so that it is not words of a change.
    private static func isTag(_ line: String, _ tag: String) -> Bool { line.hasPrefix("<!-- -->\(tag)") }

    // MARK: What there is, at a glance

    /// The kinds of change, in the order they are shown.
    package enum Kind: String, CaseIterable, Sendable {
        case new, improved, fixed, other

        package var title: String {
            switch self {
            case .new: L.text("新功能")
            case .improved: L.text("改进")
            case .fixed: L.text("修复")
            case .other: L.text(key: "其他改动", "其他")
            }
        }

        /// The kind a line is the heading of, in either language.
        fileprivate init?(heading line: String) {
            switch line {
            case "### 新功能", "### New": self = .new
            case "### 改进", "### Improved": self = .improved
            case "### 修复", "### Fixed": self = .fixed
            case "### 其他", "### Other": self = .other
            default: return nil
            }
        }
    }

    /// One change: its first sentence, which names the platform (`**Windows** · `) when it is of one alone, and what else is said of it (Markdown both).
    package struct Change: Equatable {
        package let title: String
        package let detail: String
    }

    package struct Group: Equatable {
        package let kind: Kind
        package let changes: [Change]
    }

    /// The changes in `text` (`text(_:english:)`) under each heading, and what is said before the first of them.
    package static func grouped(_ text: String) -> (text: String, groups: [Group]) {
        var words: [String] = [], found: [(kind: Kind, items: [[String]])] = []
        for line in text.components(separatedBy: "\n") {
            if let kind = Kind(heading: line) {
                found.append((kind, []))
            } else if found.isEmpty {
                words.append(line)
            } else if line.hasPrefix("- ") || found[found.count - 1].items.isEmpty {
                if !line.isEmpty { found[found.count - 1].items.append([line.hasPrefix("- ") ? String(line.dropFirst(2)) : line]) }
            } else {
                let last = found[found.count - 1].items.count - 1
                found[found.count - 1].items[last].append(line.hasPrefix("  ") ? String(line.dropFirst(2)) : line)
            }
        }
        return (words.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines), found.filter { !$0.items.isEmpty }.map { kind, items in
            Group(kind: kind, changes: items.map { lines in
                Change(title: lines[0].trimmingCharacters(in: .whitespaces), detail: lines.dropFirst().joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines))
            })
        })
    }
}

/// A version and what it changed (`ReleaseNotes`), and its release on GitHub when that is known.
package struct VersionNotes: Equatable {
    package let version: String
    /// As released, in every language.
    package let notes: String
    package let page: URL?

    package init(version: String, notes: String, page: URL? = nil) {
        self.version = version
        self.notes = notes
        self.page = page
    }
}
