import Foundation

/// What a piece of code is, as far as its color goes. What it says nothing of is the text's own color.
package enum CodeMark: String, Sendable {
    case keyword, string, constant, comment
    /// What something is called where that stands out: a function, a type, a tag, a key.
    case name
    /// Lines of a diff.
    case added, removed
}

/// A stretch of one line that is `mark`, in UTF-16 units.
package struct CodeRun: Equatable, Sendable {
    package var location: Int
    package var length: Int
    package let mark: CodeMark
}

/// A language as `languages.json` has it, read a line at a time: what a line is depends on it and on where the one
/// before left off (`Place`), so what is added at the end costs its own lines only. Both apps read that one file,
/// with an engine of their own (`frontend/windows/src/Janus.Markdown/CodeLanguage.cs`); `backend/testdata/code_marks.txt`
/// keeps them the same.
///
/// The file is a list of languages, each with its names in a code block, its files (an extension, or a whole
/// name), its `words` and its states, `start` first. A state has the mark of what none of its rules takes (`rest`) and its rules:
/// the first that matches where no earlier text does is taken. A rule is a pattern, the mark of what it matches (`word:name` looks the word
/// up first, and is `name` if it is not there), and where that leads: `+x` into a state, `-` back out, `=x` to
/// another in its place, `~x` into it from the next line until one that is only the last word of what was matched
/// (a heredoc). `@css.start` stands for the rules of another state. A pattern has no group that captures, and means the same to ICU and .NET.
package final class CodeLanguage: @unchecked Sendable {
    /// Where a line starts: the states it is inside of, the outermost first.
    package struct Place: @unchecked Sendable {
        fileprivate struct Inside {
            let state: State
            /// The line it ends with.
            var stop: String?
        }

        fileprivate var inside: [Inside]
    }

    /// The first of its names.
    package let name: String
    private let written: Written
    private let words: [String: CodeMark]
    private var states: [String: State] = [:]

    package var start: Place { Place(inside: [.init(state: state("start"))]) }

    /// A line longer than this is no code anyone reads (a bundle, a data URL), and stays as it is.
    package static let longest = 2000
    /// Deeper than anyone writes: what is past it is read as what it is in.
    private static let deepest = 64

    /// What `line` is made of, in order, without what has no mark; `place` is then where the next line starts.
    package func read(_ line: String, from place: inout Place) -> [CodeRun] {
        let text = line as NSString
        var runs: [CodeRun] = []
        func add(_ from: Int, _ to: Int, _ mark: CodeMark?) {
            guard let mark, to > from else { return }
            if let last = runs.last, last.mark == mark, last.location + last.length == from {
                runs[runs.count - 1].length += to - from
            } else {
                runs.append(CodeRun(location: from, length: to - from, mark: mark))
            }
        }
        guard text.length <= Self.longest else { return [] }
        if let here = place.inside.last, let stop = here.stop {
            add(0, text.length, here.state.rest)
            if line.trimmingCharacters(in: .whitespaces) == stop { place.inside.removeLast() }
            return runs
        }
        var at = 0
        var after: Place.Inside?
        while at < text.length, let state = place.inside.last?.state {
            guard let match = state.match(text, from: at) else {
                add(at, text.length, state.rest)
                break
            }
            let (range, rule) = match
            add(at, range.location, state.rest)
            add(range.location, NSMaxRange(range), rule.mark(text, range))
            at = NSMaxRange(range)
            switch rule.leads {
            case .nowhere: if range.length == 0 { add(at, at + 1, state.rest); at += 1 }
            case .out: if place.inside.count > 1 { place.inside.removeLast() } else if range.length == 0 { at += 1 }
            case .into(let name): if place.inside.count < Self.deepest { place.inside.append(.init(state: rule.of.state(name))) }
            case .instead(let name): place.inside[place.inside.count - 1] = .init(state: rule.of.state(name))
            case .below(let name):
                let word = text.substring(with: range).split { !$0.isLetter && !$0.isNumber && $0 != "_" }.last
                after = word.map { .init(state: rule.of.state(name), stop: String($0)) }
            }
        }
        if let after, place.inside.count < Self.deepest { place.inside.append(after) }
        return runs
    }

    // MARK: Finding one

    /// The language a code block names, by what is written after its fence (`python`, `js{1,3}`, `src/app.ts`).
    package static func named(_ written: String) -> CodeLanguage? {
        let word = written.lowercased().prefix { $0.isLetter || $0.isNumber || "+#-_./".contains($0) }
        guard !word.isEmpty else { return nil }
        return all.names[String(word)] ?? of(file: String(written.prefix(word.count)))
    }

    /// The language of a file, by its whole name or its extension.
    package static func of(file path: String) -> CodeLanguage? {
        let name = path.split { $0 == "/" || $0 == "\\" }.last.map(String.init) ?? ""
        if let whole = all.files[name] { return whole }
        let parts = name.split(separator: ".").map(String.init)
        // `app.ts`, and what has a name before its dot: `Dockerfile.dev`.
        guard parts.count > 1, let first = parts.first, let last = parts.last else { return nil }
        return all.files[last.lowercased()] ?? all.files[first].flatMap { first.first?.isUppercase == true ? $0 : nil }
    }

    private static let all: (names: [String: CodeLanguage], files: [String: CodeLanguage]) = {
        guard let url = DesignResources.folder("CodeLanguages")?.appendingPathComponent("languages.json"), let data = try? Data(contentsOf: url),
              let list = try? JSONDecoder().decode([Written].self, from: data) else { return ([:], [:]) }
        var names: [String: CodeLanguage] = [:], files: [String: CodeLanguage] = [:]
        for written in list {
            let language = CodeLanguage(written)
            for name in written.names.split(separator: " ") { names[String(name)] = language }
            for file in (written.files ?? "").split(separator: " ") { files[String(file)] = language }
        }
        return (names, files)
    }()

    // MARK: What is in the file

    private struct Written: Decodable {
        struct State: Decodable {
            let rest: String
            let rules: [[String]]
        }

        let names: String
        let files: String?
        let fold: Bool?
        let words: [String: String]?
        let states: [String: State]
    }

    private init(_ written: Written) {
        self.written = written
        name = written.names.split(separator: " ").first.map(String.init) ?? ""
        var words: [String: CodeMark] = [:]
        for (mark, list) in written.words ?? [:] { for word in list.split(separator: " ") { words[String(word)] = CodeMark(rawValue: mark) } }
        self.words = words
    }

    fileprivate struct Rule {
        enum Leads { case nowhere, out, into(String), instead(String), below(String) }

        /// The language it was written for: the words it looks up, the states it leads to.
        let of: CodeLanguage
        let pattern: String
        let own: CodeMark?
        let word: Bool
        let leads: Leads

        func mark(_ text: NSString, _ range: NSRange) -> CodeMark? {
            guard word else { return own }
            let said = text.substring(with: range)
            return of.words[of.written.fold == true ? said.lowercased() : said] ?? own
        }
    }

    fileprivate final class State {
        let rest: CodeMark?
        private let rules: [Rule]
        /// All the rules in one pattern, each a group: what comes first in the line is found in one look.
        private let pattern: NSRegularExpression?

        init(rest: CodeMark?, rules: [Rule]) {
            (self.rest, self.rules) = (rest, rules)
            pattern = rules.isEmpty ? nil : try? NSRegularExpression(pattern: rules.map { "(\($0.pattern))" }.joined(separator: "|"))
        }

        func match(_ text: NSString, from at: Int) -> (NSRange, Rule)? {
            let range = NSRange(location: at, length: text.length - at)
            guard let m = pattern?.firstMatch(in: text as String, options: [.withTransparentBounds, .withoutAnchoringBounds], range: range),
                  let i = rules.indices.first(where: { m.range(at: $0 + 1).location != NSNotFound }) else { return nil }
            return (m.range, rules[i])
        }
    }

    private static let lock = NSRecursiveLock()

    /// Made the first time a text needs it: most of them never are.
    private func state(_ name: String) -> State {
        Self.lock.withLock {
            if let made = states[name] { return made }
            let made = State(rest: written.states[name].flatMap { CodeMark(rawValue: $0.rest) }, rules: rules(name))
            states[name] = made
            return made
        }
    }

    private func rules(_ state: String) -> [Rule] {
        (written.states[state]?.rules ?? []).flatMap { rule -> [Rule] in
            guard let pattern = rule.first else { return [] }
            if rule.count == 1 {
                let from = pattern.dropFirst().split(separator: ".").map(String.init)
                return from.count == 1 ? rules(from[0]) : Self.all.names[from[0]]?.rules(from[1]) ?? []
            }
            let parts = rule[1].split(separator: ":", omittingEmptySubsequences: false).map(String.init)
            let leads: Rule.Leads = switch rule.count > 2 ? rule[2].first : nil {
            case "-": .out
            case "+": .into(String(rule[2].dropFirst()))
            case "=": .instead(String(rule[2].dropFirst()))
            case "~": .below(String(rule[2].dropFirst()))
            default: .nowhere
            }
            return [Rule(of: self, pattern: pattern, own: parts.last.flatMap(CodeMark.init), word: parts[0] == "word", leads: leads)]
        }
    }
}
