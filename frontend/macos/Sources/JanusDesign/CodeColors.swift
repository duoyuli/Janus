import JanusBase
import SwiftUI

/// Code in its colors: the one place that colors it, for the code blocks of Markdown and the lines of a change.
/// A code block it knows no language for, a line too long to read and what is past `most` stay in the text's color.
package enum CodeColors {
    /// As much of one text as is colored, in UTF-16 units.
    package static let most = 200_000

    /// What a code block is made of, by what stands after its fence, for `CodeView`. Kept by its text. A text that goes on
    /// from one read before, as a reply being written does, costs its new lines only.
    static func runs(_ code: String, language: String) -> [CodeRun] {
        CodeLanguage.named(language).map { runs(code, $0) } ?? []
    }

    /// What is in the file at `path`, or the beginning of it.
    package static func paint(_ code: String, file path: String) -> AttributedString {
        CodeLanguage.of(file: path).map { painted(code, runs(code, $0)) } ?? AttributedString(code)
    }

    /// The lines of a change to the file at `path`, each colored by itself, without its mark (`+`, `-`, a space). Those
    /// taken out go on from the old text and those put in from the new.
    package static func diff(_ lines: [(mark: String, text: String)], file path: String) -> [AttributedString] {
        guard let language = CodeLanguage.of(file: path) else { return lines.map { AttributedString($0.text) } }
        let key = "\(path)|" + lines.lazy.map { $0.mark + $0.text }.joined(separator: "\n")
        return changes.value(key) {
            var (old, new) = (language.start, language.start)
            var left = most
            return lines.map { line in
                left -= line.text.utf16.count
                guard left > 0 else { return AttributedString(line.text) }
                if line.mark == "-" { return painted(line.text, language.read(line.text, from: &old)) }
                let runs = language.read(line.text, from: &new)
                // What did not change is in both.
                if line.mark != "+" { old = new }
                return painted(line.text, runs)
            }
        }
    }

    private static let whole = KeptByText<[CodeRun]>(count: 300)
    private static let changes = KeptByText<[AttributedString]>(count: 300)

    private static func runs(_ code: String, _ language: CodeLanguage) -> [CodeRun] {
        whole.value("\(language.name)|\(code)") {
            var text = Growing.going(on: code, language)
            let rest = code.utf8[code.utf8.index(code.startIndex, offsetBy: text.done.utf8.count)...]
            var at = rest.startIndex
            // The line being written is read again each time; the ones before it are not.
            while let end = rest[at...].firstIndex(of: UInt8(ascii: "\n")) {
                text.add(String(code[at..<end]), ended: true)
                at = rest.index(after: end)
            }
            Growing.keep(text)
            text.add(String(code[at...]), ended: false)
            return text.runs
        }
    }

    private static func painted(_ line: String, _ runs: [CodeRun]) -> AttributedString {
        guard !runs.isEmpty else { return AttributedString(line) }
        let text = line as NSString
        var out = AttributedString()
        var at = 0
        for run in runs {
            if run.location > at { out += AttributedString(text.substring(with: NSRange(location: at, length: run.location - at))) }
            out += AttributedString(text.substring(with: NSRange(location: run.location, length: run.length)), attributes: look[run.mark] ?? .init())
            at = run.location + run.length
        }
        if at < text.length { out += AttributedString(text.substring(from: at)) }
        return out
    }

    static let colors: [CodeMark: Color] = [
        .keyword: .codeKeyword, .string: .codeString, .constant: .codeConstant, .comment: .codeComment, .name: .codeName, .added: .add, .removed: .del,
    ]

    private static let look = colors.mapValues { color in
        var a = AttributeContainer()
        a.foregroundColor = color
        return a
    }

    /// The whole lines of a text that may go on, read, and where the next one starts.
    private struct Growing {
        let language: CodeLanguage
        var done = ""
        var length = 0
        var runs: [CodeRun] = []
        var place: CodeLanguage.Place

        mutating func add(_ line: String, ended: Bool) {
            let from = length
            length += line.utf16.count + (ended ? 1 : 0)
            if length <= most { runs += language.read(line, from: &place).map { CodeRun(location: from + $0.location, length: $0.length, mark: $0.mark) } }
            if ended { done += line + "\n" }
        }

        /// The few last read: as many as are likely to be written at once.
        private static let recent = Locked<[Growing]>([])

        static func going(on code: String, _ language: CodeLanguage) -> Growing {
            let known = recent.read { $0.filter { $0.language === language && code.utf8.starts(with: $0.done.utf8) } }
            return known.max { $0.length < $1.length } ?? Growing(language: language, place: language.start)
        }

        static func keep(_ text: Growing) {
            guard !text.done.isEmpty else { return }
            recent.change { kept in
                kept.removeAll { $0.language === text.language && text.done.utf8.starts(with: $0.done.utf8) }
                kept.append(text)
                if kept.count > 4 { kept.removeFirst() }
            }
        }
    }
}

/// What was made from a text, kept by it and bounded.
private final class KeptByText<Value>: @unchecked Sendable {
    private final class Box {
        let value: Value
        init(_ value: Value) { self.value = value }
    }

    private let cache = NSCache<NSString, Box>()

    init(count: Int) {
        cache.countLimit = count
        cache.totalCostLimit = 4 << 20
    }

    func value(_ key: String, make: () -> Value) -> Value {
        if let hit = cache.object(forKey: key as NSString) { return hit.value }
        let made = make()
        cache.setObject(Box(made), forKey: key as NSString, cost: key.utf16.count)
        return made
    }
}

private final class Locked<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Value
    init(_ value: Value) { self.value = value }
    func read<T>(_ body: (Value) -> T) -> T { lock.withLock { body(value) } }
    func change(_ body: (inout Value) -> Void) { lock.withLock { body(&value) } }
}
