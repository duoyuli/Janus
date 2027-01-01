import Foundation
import JanusBase
@testable import JanusDesign
import SwiftUI
import Testing

private let letters: [CodeMark: Character] = [.keyword: "k", .string: "s", .constant: "c", .comment: "/", .name: "n", .added: "+", .removed: "-"]

/// What each character of `line` is read as, as `backend/testdata/code_marks.txt` writes it.
private func marks(_ line: String, _ language: CodeLanguage, _ place: inout CodeLanguage.Place) -> String {
    var out = Array(repeating: Character(" "), count: line.utf16.count)
    for r in language.read(line, from: &place) { for i in r.location..<(r.location + r.length) { out[i] = letters[r.mark]! } }
    return String(out).replacingOccurrences(of: " +$", with: "", options: .regularExpression)
}

/// The colored pieces of a text, without those in the text's own color.
private func colored(_ text: AttributedString) -> [(String, Color)] {
    text.runs.compactMap { run in run.foregroundColor.map { (String(text[run.range].characters), $0) } }
}

struct CodeColorsTests {
    @Test("Every language is read as both apps agree it is")
    func samples() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../..").standardized
        let file = try String(contentsOf: root.appendingPathComponent("backend/testdata/code_marks.txt"), encoding: .utf8)
        var language: CodeLanguage?, place: CodeLanguage.Place?, line = "", read = 0
        for l in file.components(separatedBy: "\n") {
            if l.hasPrefix("== ") {
                language = try #require(CodeLanguage.named(String(l.dropFirst(3))), "\(l)")
                place = language?.start
            } else if l.hasPrefix("| ") {
                line = String(l.dropFirst(2))
            } else if l.hasPrefix("^"), let language, place != nil {
                #expect(marks(line, language, &place!) == String(l.dropFirst(2)), "\(language.name): \(line)")
                read += 1
            }
        }
        #expect(read > 100)
    }

    @Test("A language is found by what stands after a fence, and by a file")
    func found() {
        for (written, name) in ["Python": "python", "js{1,3}": "javascript", "tsx": "javascript", "src/app.rs": "rust", "c++": "c", "C#": "csharp", "sh": "bash"] {
            #expect(CodeLanguage.named(written)?.name == name, "\(written)")
        }
        for written in ["", "text", "mermaid", "nothing-known", "{}"] { #expect(CodeLanguage.named(written) == nil, "\(written)") }
        for (path, name) in ["/a b/x.PY": "python", "Dockerfile": "dockerfile", "Dockerfile.dev": "dockerfile", #"C:\x\a.cs"#: "csharp", ".env": "toml", "a/Makefile": "makefile", "x.test.ts": "javascript"] {
            #expect(CodeLanguage.of(file: path)?.name == name, "\(path)")
        }
        for path in ["", "LICENSE", "a.png", "notes", "env.txt"] { #expect(CodeLanguage.of(file: path) == nil, "\(path)") }
    }

    @Test("The words are as they were, whatever they are, and only what has a mark has a color")
    func painted() {
        let code = "# 排序 👩‍👩‍👧\r\nx = '''a\n\n  b''' + \"没写完\nif é: pass\n"
        for language in ["python", "", "text", "yaml", "html"] { #expect(String(CodeColors.paint(code, language: language).characters) == code) }
        #expect(colored(CodeColors.paint("if x: 1", language: "python")).map(\.0) == ["if", "1"])
        #expect(colored(CodeColors.paint("if x: 1", language: "text")).isEmpty)
        #expect(colored(CodeColors.paint("if x: 1", file: "/a/b.py")).map(\.0) == ["if", "1"])
    }

    @Test("A text that grows is at every moment as it would be at once")
    func growing() {
        let code = "def a():\n    '''one\n    two'''\n    return f\"{1}\"\n\n# end\n"
        for n in code.indices.dropFirst() {
            let now = String(code[..<n])
            // Another one, written at the same time, does not get in its way.
            _ = CodeColors.paint("x = '''" + now, language: "python")
            let whole = CodeLanguage.named("python")!
            var place = whole.start
            let lines = now.components(separatedBy: "\n").map { l in whole.read(l, from: &place).map { (l as NSString).substring(with: NSRange(location: $0.location, length: $0.length)) } }
            #expect(colored(CodeColors.paint(now, language: "python")).map(\.0).joined() == lines.flatMap { $0 }.joined())
        }
    }

    @Test("Of a change, what was taken out goes on from the old text and what was put in from the new")
    func change() {
        let lines: [(mark: String, text: String)] = [(" ", "x = 1"), ("-", "'''old"), ("+", "y = 2"), ("-", "if'''"), ("+", "if y: pass"), (" ", "if x: pass")]
        let painted = CodeColors.diff(lines, file: "a.py")
        #expect(painted.map { String($0.characters) } == lines.map(\.text))
        #expect(colored(painted[3]).map(\.0) == ["if'''"])
        #expect(colored(painted[4]).map(\.0) == ["if", "pass"])
        #expect(colored(painted[5]).map(\.0) == ["if", "pass"])
        #expect(CodeColors.diff(lines, file: "a.bin").allSatisfy { colored($0).isEmpty })
    }

    @Test("What is too long stays in the text's color: one line, and the end of a text")
    func limits() {
        let long = "if " + String(repeating: "1 ", count: CodeLanguage.longest)
        let text = CodeColors.paint(long + "\nif", language: "python")
        #expect(String(text.characters) == long + "\nif" && colored(text).map(\.0) == ["if"])
        let many = CodeColors.paint(String(repeating: "if 1\n", count: CodeColors.most / 5 + 1000) + "if", language: "python")
        #expect(colored(many).count == CodeColors.most / 5 * 2)
    }

    @Test("A text costs as much as it is long, and its next line no more than that line, also where no rule ever ends")
    func cost() {
        func seconds(_ work: () -> Void) -> Double {
            func now() -> Double { Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)) / 1e9 }
            return (0..<3).map { _ in let from = now(); work(); return now() - from }.min()!
        }
        func read(_ code: String, _ name: String) {
            let language = CodeLanguage.named(name)!
            var place = language.start
            for l in code.components(separatedBy: "\n") { _ = language.read(l, from: &place) }
        }
        // On one line, what makes a pattern look ahead again and again.
        for name in ["javascript", "css", "html", "yaml", "makefile", "bash", "sql", "rust", "markdown"] {
            for hard in ["<", "a<", "$(", "a-", "{", "\"\\", "/[", "a:", "[", " ", "`"] {
                let (short, long) = (String(repeating: hard, count: 400 / hard.count), String(repeating: hard, count: 1600 / hard.count))
                let (a, b) = (seconds { read(short, name) }, seconds { read(long, name) })
                #expect(b < max(a * 40, 0.02), "\(name) \(hard): \(a) then \(b)")
            }
        }
    }
}
