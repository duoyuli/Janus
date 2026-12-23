import Foundation
import JanusBase

/// What a version changed, as its page (「更新内容」) shows it. The text comes from CHANGELOG.md, Chinese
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

    // MARK: What there is, at a glance

    /// The kinds of change CHANGELOG.md starts its items with, in the order they are shown.
    package enum Kind: String, CaseIterable, Sendable {
        case new, improved, fixed

        package var title: String {
            switch self {
            case .new: L.text("新功能")
            case .improved: L.text("改进")
            case .fixed: L.text("修复")
            }
        }

        /// The words that say it, those of older versions too.
        fileprivate var words: [String] {
            switch self {
            case .new: ["新功能", "新增", "New"]
            case .improved: ["改进", "Improved"]
            case .fixed: ["修复", "Fixed", "Fix"]
            }
        }
    }

    /// One change: its first sentence, and what else is said of it (Markdown both).
    package struct Change: Equatable {
        package let title: String
        package let detail: String
    }

    /// The changes of one kind; of none of them (`开发：`, `安全：`) when there is no kind.
    package struct Group: Equatable {
        package let kind: Kind?
        package let changes: [Change]
    }

    /// The changes in `text` (`text(_:english:)`) by kind, those of no kind last, and the text that
    /// comes with them. Notes that name no kind, as older ones do, are all text, as they were written.
    package static func grouped(_ text: String) -> (text: String, groups: [Group]) {
        var words: [String] = [], items: [[String]] = [], after = ""
        for line in text.components(separatedBy: "\n") {
            if line.hasPrefix("- ") {
                items.append([String(line.dropFirst(2))])
            } else if items.isEmpty || (after.isEmpty && !line.hasPrefix(" ")) {
                words.append(line)
            } else {
                items[items.count - 1].append(line.hasPrefix("  ") ? String(line.dropFirst(2)) : line)
            }
            after = line
        }
        var found: [Kind?: [Change]] = [:]
        for lines in items {
            let (kind, first) = kind(of: lines[0])
            let (title, rest) = firstSentence(first)
            let detail = ([rest] + lines.dropFirst()).joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            found[kind, default: []].append(Change(title: title, detail: detail))
        }
        guard found.keys.contains(where: { $0 != nil }) else { return (text, []) }
        let order = Kind.allCases.map(Optional.some) + [nil]
        return (words.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines),
                order.compactMap { kind in found[kind].map { Group(kind: kind, changes: $0) } })
    }

    /// The kind an item starts with and the item without it; an item of no kind as it is.
    private static func kind(of item: String) -> (Kind?, String) {
        for kind in Kind.allCases {
            let word = "(?:\(kind.words.joined(separator: "|")))(?:（[^）]*）| \\([^)]*\\))?"
            // Bold in some of the older ones, with the colon or without it.
            let start = "^(?:\(word)[：:]|\\*\\*\(word)[：:]\\*\\*|\\*\\*\(word)\\*\\*[：:])\\s*"
            guard let found = item.range(of: start, options: .regularExpression) else { continue }
            let rest = item[found.upperBound...]
            // "Fixed: a crash." starts a line of its own now; a name in its own case (macOS) stays.
            let name = rest.prefix { $0.isLetter }
            return (kind, name == name.lowercased() ? rest.prefix(1).uppercased() + rest.dropFirst() : String(rest))
        }
        return (nil, item)
    }

    /// The first sentence of `text` without its full stop, and the rest: a stop inside brackets,
    /// quotes, code or bold ends nothing, nor does a dot inside a name or a number.
    private static func firstSentence(_ text: String) -> (String, String) {
        let all = Array(text)
        var open = 0, inCode = false, inBold = false
        for (i, c) in all.enumerated() {
            if c == "`" { inCode.toggle() }
            if inCode { continue }
            if c == "*", i > 0, all[i - 1] == "*" { inBold.toggle() }
            if "（(「『“[".contains(c) { open += 1 }
            if "）)」』”]".contains(c) { open = max(open - 1, 0) }
            guard open == 0, !inBold, c == "。" || c == "." else { continue }
            let rest = all[(i + 1)...]
            if c == ".", !rest.isEmpty {
                guard rest.first == " ", let next = rest.dropFirst().first, !next.isLowercase else { continue }
            }
            return (String(all[..<i]), String(rest).trimmingCharacters(in: .whitespaces))
        }
        return (text, "")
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
