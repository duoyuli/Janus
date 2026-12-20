import Foundation
import Testing

/// The convention 「开发和生产分开」: what the installed app says names only what its own screens
/// do. A text naming a `just` command or a `JANUS_` variable is shown only from source: its
/// line chooses it by `fromSource`.
@Test func devCommandsAreShownOnlyFromSource() throws {
    var found: [String] = []
    for file in try sources() {
        for (n, line) in file.lines.enumerated() {
            guard let at = line.range(of: "L.text(\"") else { continue }
            let said = line[at.lowerBound...]
            if (said.contains("just ") || said.contains("JANUS_")) && !line.contains("fromSource") { found.append("\(file.path):\(n + 1)") }
        }
    }
    #expect(found.isEmpty, "show development commands only when fromSource: \(found)")
}

/// What went wrong reaches the person as a problem (docs/architecture/20261206-macos_ui_conventions.md#errors):
/// what happened, what to do and the details, from the server's words (`AppStore.fail`,
/// `Problem.of`). An error's bare description on screen says neither what to do nor where.
@Test func errorsAreShownAsProblems() throws {
    var found: [String] = []
    for file in try sources() {
        for (n, code) in file.code.enumerated() {
            // An error's own words: the system's description, or a raw `error` field the server
            // has since worded as a `problem`.
            let raw = ["localizedDescription", "[\"error\"]", "run.error"].contains(where: code.contains)
            if (code.contains("show(") || code.contains("Note(text:")) && raw { found.append("\(file.path):\(n + 1)") }
        }
    }
    #expect(found.isEmpty, "show an error with fail(error) or ProblemNote, not its bare words: \(found)")
}

/// The convention that keeps text that sizes to its content from making a window tall
/// (docs/architecture/20261206-macos_ui_conventions.md#constraints): every view that roots a
/// window, a sheet or a popover is made in one of a few places, each of which gives it its own
/// smallest size, and `PageLayoutTests` measures each of those at zero width. A window but the
/// main one goes through `AppWindows`, a form sheet through `SheetRouter`, a popover through the
/// `popover(isPresented:width:)` of `Sheet.swift`, a split view's columns through `detailPage` or a
/// width of their own.
@Test func windowRootsAreMadeInOnePlace() throws {
    let split = "a split view's columns measure at zero width: give each its own smallest size (detailPage, a minWidth)"
    let window = "open a window with AppWindows"
    let one = "the app has one main window; others go through AppWindows"
    let places: [(name: String, allowed: [String], fix: String)] = [
        ("NSHostingView(", ["JanusKit/Design/Layout.swift"], window),
        ("NSHostingController(", ["JanusKit/Design/Layout.swift"], window),
        ("NSWindow(", ["JanusKit/Design/Layout.swift"], window),
        ("NSPanel(", ["JanusKit/Design/Layout.swift"], window),
        ("Window(", ["JanusKit/App.swift"], one),
        ("WindowGroup", ["JanusKit/App.swift"], one),
        (".sheet(", ["JanusKit/Shell/MainView.swift", "JanusKit/Shell/RootView.swift"], "make the sheet a kind of AppSheet, shown by SheetRouter"),
        ("NavigationSplitView", ["JanusKit/Shell/MainView.swift"], split),
        ("HSplitView", ["JanusKit/Session/DiffReview.swift"], split),
        ("VSplitView", [], split),
        (".inspector(", [], split),
    ]
    var found: [String] = []
    for file in try sources() {
        let code = file.code.joined(separator: "\n")
        let line = { (at: String.Index) in code[..<at].split(separator: "\n", omittingEmptySubsequences: false).count }
        for place in places where !place.allowed.contains(file.path) {
            for at in calls(of: place.name, in: code) { found.append("\(file.path):\(line(at)): \(place.fix)") }
        }
        // A popover says its width; only the helper and the picture shown large (sized by the
        // picture) call SwiftUI's own.
        for at in calls(of: ".popover(", in: code) where !["JanusKit/Design/Sheet.swift", "JanusKit/Design/ZoomImage.swift"].contains(file.path) {
            var depth = 1
            let end = code[at...].indices.first { i in
                depth += code[i] == "(" ? 1 : code[i] == ")" ? -1 : 0
                return depth == 0
            } ?? code.endIndex
            if !code[at..<end].contains("width:") { found.append("\(file.path):\(line(at)): give the popover a width: popover(isPresented:width:)") }
        }
    }
    let files = Dictionary(uniqueKeysWithValues: try sources().map { ($0.path, $0.text) })
    if !(files["JanusKit/App.swift"] ?? "").contains(".windowRoot(least:") {
        found.append("JanusKit/App.swift: the main window's root goes through windowRoot(least:)")
    }
    if !(files["JanusKit/Shell/MainView.swift"] ?? "").contains(".detailPage()") {
        found.append("JanusKit/Shell/MainView.swift: the detail column goes through detailPage()")
    }
    #expect(found.isEmpty, "make windows, sheets and popovers where they get their own smallest size: \(found)")
}

/// Where `name` is called in `code`: the index just past each `name` that is not the end of a
/// longer name (`Window(` is not `NSWindow(`).
private func calls(of name: String, in code: String) -> [String.Index] {
    let ident = { (c: Character) in c.isLetter || c.isNumber || c == "_" }
    var found: [String.Index] = []
    var from = code.startIndex
    while let r = code.range(of: name, range: from..<code.endIndex) {
        let longer = name.first.map(ident) == true && r.lowerBound > code.startIndex && ident(code[code.index(before: r.lowerBound)])
        if !longer { found.append(r.upperBound) }
        from = r.upperBound
    }
    return found
}

/// The end-to-end driver reaches the app only through its seams (docs/operations/20261217-macos_tests.md#seams):
/// `SystemEffects`, `Probes` and `ResponseTap`, handed in by the composition root (`App.swift`).
/// A product file that names the driver had come to branch on it (`Snapshots.active`), eight of them.
@Test func onlyTheCompositionRootNamesTheDriver() throws {
    let driver = ["Snapshots", "QuietWindows", "DriverEffects", "DriverProbes", "TourRecorder", "MemoryLoginItem"]
    var found: [String] = []
    for file in try sources("JanusKit") where !file.path.hasPrefix("JanusKit/Driver/") && file.path != "JanusKit/App.swift" {
        for (n, code) in file.code.enumerated() {
            for name in driver where code.range(of: "\\b\(name)\\b", options: .regularExpression) != nil {
                found.append("\(file.path):\(n + 1) \(name)")
            }
        }
    }
    #expect(found.isEmpty, "reach the driver through a seam: \(found)")
}
