import Foundation

/// The guest runs from the copied checkout. #filePath still points at the build host.
let repo = ProcessInfo.processInfo.environment["JANUS_E2E_GUEST"] == "1"
    ? URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
    : URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../..").standardizedFileURL

/// A Swift file of the app's sources.
struct Source {
    /// Its path under `frontend/macos/Sources`, such as `JanusShell/MainView.swift`.
    let path: String
    let text: String

    var name: String { (path as NSString).lastPathComponent }
    /// A feature's store (`StewardStore.swift`, `StewardStore+Connect.swift`): what its pages show
    /// and the requests they ask for, kept beside the pages but not one of them.
    var isStore: Bool { name.hasSuffix("Store.swift") || name.contains("Store+") }
    var lines: [Substring] { text.split(separator: "\n", omittingEmptySubsequences: false) }
    /// Its lines with their `//` comments left out.
    var code: [String] { lines.map { $0.components(separatedBy: "//").first ?? "" } }
}

/// The Swift files under `frontend/macos/Sources/<dir>`, in the order of their paths.
func sources(_ dir: String = "") throws -> [Source] {
    let base = repo.appendingPathComponent("frontend/macos/Sources").standardizedFileURL
    let root = dir.isEmpty ? base : base.appendingPathComponent(dir)
    var found: [Source] = []
    for case let url as URL in FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil)! where url.pathExtension == "swift" {
        let path = String(url.standardizedFileURL.path.dropFirst(base.path.count + 1))
        found.append(Source(path: path, text: try String(contentsOf: url, encoding: .utf8)))
    }
    return found.sorted { $0.path < $1.path }
}

/// The lines of code under `Sources/<dir>` that contain `text`, comments left out, as `File:line`,
/// except in the files named in `except` (the one place that may write it).
func lines(containing text: String, in dir: String = "", except: Set<String> = []) throws -> [String] {
    try sources(dir).filter { !except.contains($0.name) }.flatMap { file in
        file.code.enumerated().filter { $0.element.contains(text) }.map { "\(file.name):\($0.offset + 1)" }
    }
}
