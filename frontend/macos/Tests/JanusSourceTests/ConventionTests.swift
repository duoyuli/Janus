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
    // An empty window, to measure what a step of a scroll costs at least: what AppWindows puts in would be measured too.
    let empty = "JanusDriver/Snapshots+Smooth.swift"
    let places: [(name: String, allowed: [String], fix: String)] = [
        ("NSHostingView(", ["JanusDesign/Layout.swift", empty], window),
        ("NSHostingController(", ["JanusDesign/Layout.swift"], window),
        ("NSWindow(", ["JanusDesign/Layout.swift", empty], window),
        ("NSPanel(", ["JanusDesign/Layout.swift"], window),
        ("Window(", ["Janus/App.swift"], one),
        ("WindowGroup", ["Janus/App.swift"], one),
        (".sheet(", ["JanusShell/MainView.swift", "JanusShell/RootView.swift"], "make the sheet a kind of AppSheet, shown by SheetRouter"),
        ("NavigationSplitView", [], split),
        ("HSplitView", ["JanusSession/DiffReview.swift"], split),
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
        for at in calls(of: ".popover(", in: code) where !["JanusDesign/Sheet.swift", "JanusDesign/ZoomImage.swift"].contains(file.path) {
            var depth = 1
            let end = code[at...].indices.first { i in
                depth += code[i] == "(" ? 1 : code[i] == ")" ? -1 : 0
                return depth == 0
            } ?? code.endIndex
            if !code[at..<end].contains("width:") { found.append("\(file.path):\(line(at)): give the popover a width: popover(isPresented:width:)") }
        }
    }
    let files = Dictionary(uniqueKeysWithValues: try sources().map { ($0.path, $0.text) })
    if !(files["Janus/App.swift"] ?? "").contains(".windowRoot(least:") {
        found.append("Janus/App.swift: the main window's root goes through windowRoot(least:)")
    }
    if !(files["JanusShell/MainView.swift"] ?? "").contains(".detailPage()") {
        found.append("JanusShell/MainView.swift: the detail column goes through detailPage()")
    }
    #expect(found.isEmpty, "make windows, sheets and popovers where they get their own smallest size: \(found)")
}

/// The pointer is heard by `onPointer`. One `onHover` of SwiftUI's in a window makes every step of a scroll in it ask
/// all its views again what lies under the pointer (`Pointer.swift`).
@Test func thePointerIsHeardByOnPointer() throws {
    var found: [String] = []
    for file in try sources() {
        for (n, code) in file.code.enumerated() where code.contains(".onHover") || code.contains(".onContinuousHover") || code.contains(".hoverEffect") {
            found.append("\(file.path):\(n + 1)")
        }
    }
    #expect(found.isEmpty, "use onPointer: \(found)")
}

/// A test that puts a window on the screen belongs to `RealWindow`: `just test-mac-window` runs only
/// that suite, so one elsewhere would be missed there.
@Test func testsThatShowAWindowAreInRealWindow() throws {
    let tests = repo.appendingPathComponent("frontend/macos/Tests/JanusTests")
    var found: [String] = [], inside = 0
    for name in try FileManager.default.contentsOfDirectory(atPath: tests.path) where name.hasSuffix(".swift") {
        var declared = ""
        let text = try String(contentsOf: tests.appendingPathComponent(name), encoding: .utf8)
        for (n, line) in text.split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            if let first = line.first, first.isLetter || first == "@" { declared = String(line) }
            guard ["orderFront", "orderBack", "makeKeyAndOrderFront", ".order("].contains(where: line.contains) else { continue }
            if declared.hasPrefix("extension RealWindow") { inside += 1 } else { found.append("\(name):\(n + 1)") }
        }
    }
    #expect(found.isEmpty, "put a test that orders a window in into `extension RealWindow`: \(found)")
    #expect(inside > 0, "no test shows a window any more, or this check no longer finds them")
}

/// Plain `swift test` opens windows on the desktop of whoever runs it: the recipe runs the tests in the virtual machine.
@Test func appTestsRunInTheVirtualMachine() throws {
    let just = try String(contentsOf: repo.appendingPathComponent("justfile"), encoding: .utf8)
    #expect(just.contains("\ntest-mac *args:\n    python3 -I frontend/macos/e2e/window_tests.py \"$@\"\n"))
    #expect(!just.contains("swift test"))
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
