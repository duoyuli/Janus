import Foundation
import Testing
@testable import Janus

/// Every request says the app's language, after whatever the path already asks.
@Test func everyRequestSaysTheAppsLanguage() {
    let api = API(base: URL(string: "http://127.0.0.1:7878")!)
    let lang = L.serverLanguage
    #expect(api.url("/api/setup").absoluteString == "http://127.0.0.1:7878/api/setup?lang=\(lang)")
    #expect(api.url("/api/runs?kind=chat&limit=50").absoluteString == "http://127.0.0.1:7878/api/runs?kind=chat&limit=50&lang=\(lang)")
}

/// `API.url` is the one place a request names its language: no screen writes `lang=` itself, so
/// none can forget it or write it twice.
@Test func noRequestWritesItsLanguageByHand() throws {
    let src = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources/Janus").standardizedFileURL
    let files = FileManager.default.enumerator(at: src, includingPropertiesForKeys: nil)?
        .compactMap { $0 as? URL }.filter { $0.pathExtension == "swift" && $0.lastPathComponent != "API.swift" } ?? []
    var found: [String] = []
    for file in files {
        for (i, line) in try String(contentsOf: file, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let code = line.components(separatedBy: "//").first ?? ""
            if code.contains("lang=") { found.append("\(file.lastPathComponent):\(i + 1)") }
        }
    }
    #expect(found.isEmpty, "let API.url add the language: \(found)")
}
