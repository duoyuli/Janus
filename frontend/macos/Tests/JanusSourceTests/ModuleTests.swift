import Foundation
import Testing

/// Which of the package's targets may depend on which (docs/architecture/20261031-frontend.md#source_layers):
/// a module uses only the layers below it, never one beside it. SwiftPM refuses only a cycle, so
/// nothing else stops a module from taking one beside it as a dependency; and a file can import a
/// module its target reaches only through another, so the imports are checked as well as
/// `Package.swift`. A new module gets a row here.
private let allowed: [String: Set<String>] = [
    "JanusBase": [],
    "JanusWire": lower(0),
    "JanusPlatform": lower(0),
    "JanusDesign": lower(0),
    "JanusState": lower(1),
    "JanusPeople": lower(2),
    "JanusSession": lower(3),
    "JanusProjects": lower(4),
    "JanusRuns": lower(4),
    "JanusSolos": lower(4),
    "JanusSteward": lower(4),
    "JanusSettings": lower(4),
    "JanusShell": lower(5),
    "JanusDriver": lower(5).union(["JanusShell"]),
    "Janus": lower(6).union(["JanusDriver"]),
    "janus-apple": [],
    "JanusTests": lower(6).union(["JanusDriver"]),
    "JanusSourceTests": [],
]

/// The app's layers, bottom up: a module may use those of the layers below its own.
private let layers: [Set<String>] = [
    ["JanusBase"],
    ["JanusWire", "JanusPlatform", "JanusDesign"],
    ["JanusState"],
    ["JanusPeople"],
    ["JanusSession"],
    ["JanusProjects", "JanusRuns", "JanusSolos", "JanusSteward", "JanusSettings"],
    ["JanusShell"],
]

/// The modules of layers 0 through `top`.
private func lower(_ top: Int) -> Set<String> { layers[...top].reduce([], { $0.union($1) }) }

/// A target of `Package.swift`: its name, where its files are and what it depends on.
private struct Target {
    let name: String
    let path: String
    let dependencies: [String]
}

/// The targets `Package.swift` declares, read as text: each `.target(`, `.executableTarget(` and
/// `.testTarget(` call up to its closing parenthesis.
private func targets() throws -> [Target] {
    let text = try String(contentsOf: repo.appendingPathComponent("frontend/macos/Package.swift"), encoding: .utf8)
        .split(separator: "\n", omittingEmptySubsequences: false).map { $0.components(separatedBy: "//").first ?? "" }.joined(separator: "\n")
    let first = { (pattern: String, in: String) throws -> String? in try Regex(pattern).firstMatch(in: `in`)?.output[1].substring.map(String.init) }
    var found: [Target] = []
    for call in text.matches(of: try Regex(#"\.(target|executableTarget|testTarget)\("#)) {
        var depth = 1
        let end = text[call.range.upperBound...].indices.first { i in
            depth += text[i] == "(" ? 1 : text[i] == ")" ? -1 : 0
            return depth == 0
        } ?? text.endIndex
        let args = String(text[call.range.upperBound..<end])
        let name = try #require(try first(#"name: "([^"]*)""#, args))
        let tests = call.output[1].substring == "testTarget"
        let path = try first(#"path: "([^"]*)""#, args) ?? (tests ? "Tests/\(name)" : "Sources/\(name)")
        let deps = try first(#"dependencies: \[([^\]]*)\]"#, args).map { list in
            try list.matches(of: Regex(#""([^"]*)""#)).compactMap { $0.output[1].substring.map(String.init) }
        } ?? []
        found.append(Target(name: name, path: path, dependencies: deps))
    }
    return found
}

@Test func modulesDependOnlyOnTheLayersBelow() throws {
    let all = try targets()
    #expect(all.count == allowed.count, "Package.swift's targets: \(all.map(\.name))")
    let imports = try Regex(#"^(?:@testable )?import (Janus\w*)$"#)
    var found: [String] = []
    for target in all {
        guard let may = allowed[target.name] else { found.append("\(target.name): give it a row in the table"); continue }
        for dep in target.dependencies where !may.contains(dep) { found.append("Package.swift: \(target.name) depends on \(dep)") }
        let dir = repo.appendingPathComponent("frontend/macos/\(target.path)")
        for case let url as URL in FileManager.default.enumerator(at: dir, includingPropertiesForKeys: nil)! where url.pathExtension == "swift" {
            for line in try String(contentsOf: url, encoding: .utf8).split(separator: "\n") {
                guard let module = line.wholeMatch(of: imports)?.output[1].substring.map(String.init) else { continue }
                if !may.contains(module) { found.append("\(target.path)/\(url.lastPathComponent): \(target.name) imports \(module)") }
            }
        }
    }
    #expect(found.isEmpty, "a module uses only the layers below it: \(found)")
}

/// The end-to-end driver (`JANUS_SNAPSHOT_DIR`) reaches the app only through its seams
/// (docs/operations/20261217-macos_tests.md#seams): only the composition root links it, so no
/// product module can name it. Product code that knew the driver had come to branch on it
/// (`Snapshots.active`), eight files of it.
@Test func onlyTheCompositionRootLinksTheDriver() throws {
    let linking = try targets().filter { $0.dependencies.contains("JanusDriver") }.map(\.name)
    #expect(Set(linking).isSubset(of: ["Janus", "JanusTests"]), "link the driver from the composition root only: \(linking)")
}
