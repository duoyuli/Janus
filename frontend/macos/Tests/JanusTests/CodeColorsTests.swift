import Foundation
import JanusBase
@testable import JanusDesign
import SwiftUI
import Testing

/// The repository: in the virtual machine its copy, where `#filePath` is still the Mac's that built the tests.
let checkout = ProcessInfo.processInfo.environment["JANUS_E2E_GUEST"] == "1"
    ? URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
    : URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../..").standardizedFileURL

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

private func said(_ code: String, _ language: String) -> [String] {
    CodeColors.runs(code, language: language).map { (code as NSString).substring(with: NSRange(location: $0.location, length: $0.length)) }
}

struct CodeColorsTests {
    @Test("Every language is read as both apps agree it is")
    func samples() throws {
        let file = try String(contentsOf: checkout.appendingPathComponent("backend/testdata/code_marks.txt"), encoding: .utf8)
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
        for file in ["a.py", "a", "a.yaml", "a.html"] { #expect(String(CodeColors.paint(code, file: file).characters) == code) }
        #expect(said("if x: 1", "python") == ["if", "1"])
        #expect(said("if x: 1", "text").isEmpty)
        #expect(colored(CodeColors.paint("if x: 1", file: "/a/b.py")).map(\.0) == ["if", "1"])
    }

    @Test("A text that grows is at every moment as it would be at once")
    func growing() {
        let code = "def a():\n    '''one\n    two'''\n    return f\"{1}\"\n\n# end\n"
        for n in code.indices.dropFirst() {
            let now = String(code[..<n])
            // Another one, written at the same time, does not get in its way.
            _ = CodeColors.runs("x = '''" + now, language: "python")
            let whole = CodeLanguage.named("python")!
            var place = whole.start
            let lines = now.components(separatedBy: "\n").map { l in whole.read(l, from: &place).map { (l as NSString).substring(with: NSRange(location: $0.location, length: $0.length)) } }
            #expect(said(now, "python") == lines.flatMap { $0 })
        }
    }

    @Test("A letter written in another way is another text")
    @MainActor func composed() {
        Typeface.register()
        // é as one character, then as a letter with its accent after it: as long as each other to Swift, and not in units.
        let one = "# caf\u{e9}\u{e9}\u{e9}\nif 1", two = "# cafe\u{301}e\u{301}e\u{301}\nif 1 or 2"
        let grown = CodeTextView(), whole = CodeTextView()
        func colors(_ v: CodeTextView) -> [String] {
            (0..<v.string.utf16.count).map { "\(v.layoutManager!.temporaryAttribute(.foregroundColor, atCharacterIndex: $0, effectiveRange: nil) as? NSColor ?? .clear)" }
        }
        for (from, to) in [(one, two), (two, one)] {
            _ = said(from, "python")
            #expect(said(to, "python").filter { !$0.hasPrefix("#") } == (to == two ? ["if", "1", "or", "2"] : ["if", "1"]))
            grown.show(from, "python")
            grown.show(to, "python")
            whole.show(to, "python")
            #expect(Array(grown.string.utf16) == Array(to.utf16) && colors(grown) == colors(whole))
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
        #expect(said(long + "\nif", "python") == ["if"])
        let many = CodeColors.runs(String(repeating: "if 1\n", count: CodeColors.most / 5 + 1000) + "if", language: "python")
        #expect(many.count == CodeColors.most / 5 * 2)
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

    @Test("A code view is as large as the text was, and one that grew shows what one made at once does")
    @MainActor func view() {
        Typeface.register()
        let code = "let 名字 = \"一\" // 说明\n\n/* 两行\n   都是 */ func f() {}\n\tif x { 1 }\n", grown = CodeTextView()
        func colors(_ v: CodeTextView) -> [String] {
            (0..<v.string.utf16.count).map { "\(v.layoutManager!.temporaryAttribute(.foregroundColor, atCharacterIndex: $0, effectiveRange: nil) as? NSColor ?? .clear)" }
        }
        for n in [3, 10, 20, 21, 22, 30, 38, 45, code.count - 1, code.count, 12, 0, code.count] {
            let now = String(code.prefix(n)), whole = CodeTextView()
            grown.show(now, "swift")
            whole.show(now, "swift")
            #expect(grown.string == now && grown.size == whole.size && colors(grown) == colors(whole), "\(n)")
            guard n > 0 else { continue }
            let text = NSHostingView(rootView: Text(verbatim: now).font(.mono).fixedSize()).fittingSize
            #expect(abs(text.width - grown.size.width) <= 1 && abs(text.height - grown.size.height) <= 1, "\(n): \(grown.size), \(text)")
        }
        #expect(Set(colors(grown)).count > 4)
        grown.show(code, "")
        #expect(Set(colors(grown)).count == 1, "of no language")
        grown.show(code, "swift")
        // What is selected in the lines that stay stays selected.
        grown.setSelectedRange(NSRange(location: 4, length: 2))
        grown.show(code + "let b", "swift")
        #expect(grown.selectedRange() == NSRange(location: 4, length: 2))
    }
}
