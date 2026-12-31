import Foundation
import Testing

/// Every English string has a Chinese key still written somewhere: in the app (`L.text`), in the
/// Windows app, which reads the same file (`L.Text` in `frontend/windows/src`), or in
/// the backend, whose Chinese text the app translates when it shows it (`L.catalogText`). A key whose text left them all is
/// dead weight that keeps a removed screen's wording around.
///
/// The backend's catalog is written as a Mac has it, and on Windows reaches the app as Windows says it
/// (`catalog::to_json`): 「这台 Mac」 is 「这台电脑」 there, and the key is that. So its sources are read both ways.
///
/// A key matches when its literal pieces appear in that order on one source line. Format
/// specifiers (`%@`, `%lld`) stand for Swift's `\(…)`; numbers stand for the backend's `{CONST}`.
@Test func everyTranslatedStringIsStillUsed() throws {
    var sources: [String] = []
    var ofAMac: [Substring] = []
    // The backend's Rust: the service's and its packages' sources.
    let crates = try FileManager.default.contentsOfDirectory(atPath: repo.appendingPathComponent("backend/crates").path)
        .map { ("backend/crates/\($0)/src", "rs") }
    for (dir, ext) in [("frontend/macos/Sources", "swift"), ("frontend/windows/src", "cs"), ("backend/src", "rs")] + crates {
        let base = repo.appendingPathComponent(dir)
        for case let url as URL in FileManager.default.enumerator(at: base, includingPropertiesForKeys: nil)! where url.pathExtension == ext {
            let source = try String(contentsOf: url, encoding: .utf8)
            sources.append(source)
            if ext == "rs" { ofAMac += source.split(separator: "\n").filter { $0.contains("Mac") } }
        }
    }
    sources.append(try saidOnWindows(ofAMac.joined(separator: "\n")))
    let strings = try String(contentsOf: repo.appendingPathComponent("frontend/macos/Sources/JanusBase/en.lproj/Localizable.strings"), encoding: .utf8)
    let unused = try unusedKeys(of: strings, in: sources.joined(separator: "\n"))
    #expect(unused.isEmpty, "no source uses: \(unused)")
}

/// Punctuation between values is text too: 「甲：乙」 is "A: B" in English.
@Test func punctuationBetweenValuesIsTranslated() throws {
    let bare = try NSRegularExpression(pattern: #"(?<!text\()"\\\((?:[^："]|\["\w+"\])*\)：\\\("#)
    let counts = { (line: String) in bare.firstMatch(in: line, range: NSRange(line.startIndex..., in: line)) != nil }
    #expect(counts(#""\(title)：\(fix)""#) && counts(#""\(clock) · \(row["who"]["name"].str)：\(said)""#))
    #expect(!counts(#"L.text("\(title)：\(fix)")"#) && !counts(#""\(clock) · \(L.text("\(name)：\(said)"))""#))
    let found = try sources().flatMap { file in file.code.enumerated().filter { counts($0.element) }.map { "\(file.path):\($0.offset + 1)" } }
    #expect(found.isEmpty, "put it through L.text: \(found)")
}

/// 「林一开始」 and 「Codex 开始」 come of one sentence only where something looks at the name: `L.text` does, a Swift
/// string does not. A sentence the app puts a value in goes through it, whatever is written beside the value.
@Test func aValueInAChineseSentenceIsPutInByLText() throws {
    let counts = { (line: String) in setByHand(line) }
    #expect(counts(#""\(who) 开始""#) && counts(#"Text("发给\(names["a"].str)")"#) && counts(#"Text("在 \(L.text("\(x)打开")) 里")"#))
    #expect(!counts(#"L.text("\(who["name"].str) 开始 \(id) 了")"#) && !counts(#""\(clock) · \(L.text("打开 \(name)"))""#))
    #expect(!counts(#""「\(name)」不在了""#) && !counts(#""\(who) starts""#) && !counts(#"on ? L.text("选了 \(on) 项") : g["line"].str"#))
    #expect(counts(#""\(label) \(title)""#) && counts(#"L.text("删掉。") + " " + revoke"#) && !counts(#"L.text("\(label)「\(title)」")"#) && !counts(#""\(id) \(title)""#))
    let found = try sources().flatMap { file in file.code.enumerated().filter { counts($0.element) }.map { "\(file.path):\($0.offset + 1)" } }
    #expect(found.isEmpty, "put it through L.text: \(found)")
}

/// Whether a string in `line` that is not `L.text`'s has a value right beside a Chinese character, or one space off.
private func setByHand(_ line: String) -> Bool {
    let line = Array(line)
    var found = false
    var i = 0
    /// Reads the code at `i` up to the `)` that closes it.
    func code() {
        var depth = 0
        while i < line.count {
            let c = line[i]
            if c == "\"" {
                string(translated: String(line[..<i]).hasSuffix("L.text("))
                continue
            }
            depth += c == "(" ? 1 : c == ")" ? -1 : 0
            i += 1
            if depth < 0 { return }
        }
    }
    /// Reads the string at `i`, each value in it as one mark.
    func string(translated: Bool) {
        var text = ""
        i += 1
        while i < line.count, line[i] != "\"" {
            if line[i] == "\\", i + 1 < line.count {
                i += 2
                if line[i - 1] == "(" {
                    code()
                    text += "\u{F8D0}"
                }
            } else {
                text.append(line[i])
                i += 1
            }
        }
        i += 1
        found = found || !translated && text.range(of: "[\u{4e00}-\u{9fff}] ?\u{F8D0}|\u{F8D0} ?[\u{4e00}-\u{9fff}]", options: .regularExpression) != nil
    }
    while i < line.count { code() }
    // The words of a button and what it is for: 「停止 修正合计」. `L.text("\(words)「\(name)」")` says that.
    let apart = #""\\\((?:label|words|turn|L\.text\("[^"]*"\))\) \\\(|L\.text\("[^"]*"\) \+ " " \+"#
    return found || String(line).range(of: apart, options: .regularExpression) != nil
}

/// The words for Windows count only while the backend still has the Mac's.
@Test func aKeyForWindowsIsUsedWhileTheBackendSaysTheSameOfAMac() throws {
    let strings = """
    "使用这台电脑上 %@ 的账号，电脑要开着。" = "a";
    "使用这台 Mac 上 %@ 的账号，Mac 要开着。" = "b";
    "使用这台电脑上的旧账号。" = "c";
    """
    let backend = #"desc: "使用这台 Mac 上 {name} 的账号，Mac 要开着。", old: "macOS 和 Macs 上的旧账号。""#
    let corpus = try backend + "\n" + saidOnWindows(backend)
    #expect(try unusedKeys(of: strings, in: corpus) == ["使用这台电脑上的旧账号。"])
    #expect(try unusedKeys(of: strings, in: backend).count == 2)
    #expect(try saidOnWindows("macOS、Macs 和 MacBook") == "macOS、Macs 和 MacBook")
}

/// `text` as the backend says it on Windows, for its Chinese: what `lang::says` (backend/crates/janus-base/src/lang.rs)
/// does to 「Mac」 and the spaces that set it off. The phrases that change otherwise are written out there.
private func saidOnWindows(_ text: String) throws -> String {
    let chinese = #"[\u3000-\u303f\u4e00-\u9fff\uff00-\uffef]"#
    let mac = try NSRegularExpression(pattern: "(?:(?<=\(chinese)) )?(?<![A-Za-z0-9])Mac(?![A-Za-z0-9])(?: (?=\(chinese)))?")
    return mac.stringByReplacingMatches(in: text, range: NSRange(location: 0, length: (text as NSString).length), withTemplate: "电脑")
}

/// The keys of `strings` that no line of `sources` has.
private func unusedKeys(of strings: String, in sources: String) throws -> [String] {
    let corpus = sources as NSString
    let key = try Regex(#"^"((?:[^"\\]|\\.)*)" = "#)
    let gap = try Regex(#"%(?:\d+\$)?(?:lld|ld|d|@|\.\d+f|f)|[0-9]+"#)
    var unused: [String] = []
    for line in strings.split(separator: "\n") {
        guard let m = line.firstMatch(of: key), let k = m.output[1].substring else { continue }
        let pieces = k.split(separator: gap).map { $0.replacingOccurrences(of: "%%", with: "%") }.filter { !$0.isEmpty }
        guard let longest = pieces.max(by: { $0.count < $1.count }) else { continue }
        // Each line holding the longest piece, until one holds them all in order.
        var used = false
        var from = 0
        while !used {
            let hit = corpus.range(of: longest, options: .literal, range: NSRange(location: from, length: corpus.length - from))
            if hit.location == NSNotFound { break }
            var rest = Substring(corpus.substring(with: corpus.lineRange(for: hit)))
            used = pieces.allSatisfy { p in
                guard let r = rest.range(of: p) else { return false }
                rest = rest[r.upperBound...]
                return true
            }
            from = hit.location + hit.length
        }
        if !used { unused.append(String(k)) }
    }
    return unused
}
