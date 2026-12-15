import Foundation
import Testing

// The shared pieces of the interface have one home each (docs/architecture/20261031-frontend.md):
// these checks keep a page from drawing its own copy again, which is how the copies drifted apart
// (card borders at three strengths and four radii, popovers at five widths).

/// The lines of code in the app's sources that contain `text`, comments left out, as `File:line`,
/// except in the files named in `except` (the one place that may write it).
private func lines(containing text: String, except: Set<String> = []) throws -> [String] {
    let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources/Janus").standardizedFileURL
    var found: [String] = []
    for case let url as URL in FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil)!
    where url.pathExtension == "swift" && !except.contains(url.lastPathComponent) {
        for (n, line) in try String(contentsOf: url, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let code = line.components(separatedBy: "//").first ?? ""
            if code.contains(text) { found.append("\(url.lastPathComponent):\(n + 1)") }
        }
    }
    return found
}

/// A card is `Card`: one radius, one hairline. The floating panels over the run page (with their
/// shadow) and the router guide's picture of its nodes are not cards.
@Test func cardsAreDrawnByCard() throws {
    // The scan reads the sources: it finds the one card there is.
    #expect(try lines(containing: "struct Card<").count == 1)
    let found = try lines(containing: ".background(Color.card, in: RoundedRectangle", except: ["Components.swift", "Workbench.swift", "RouterGuide.swift"])
    #expect(found.isEmpty, "use Card: \(found)")
}

/// A short inline label on a tinted ground is `.chip`: one shape and one strength of tint.
@Test func chipsAreDrawnByChip() throws {
    let found = try lines(containing: "in: RoundedRectangle(cornerRadius: Radius.chip)", except: ["Components.swift"])
    #expect(found.isEmpty, "use .chip(): \(found)")
}

/// A corner is one of `Radius`'s few sizes, or follows from one (`inside`, `Avatar.radius`): the
/// pages had come to nineteen of them, and a block inside another no longer followed its curve.
@Test func radiiComeFromRadius() throws {
    var found: [String] = []
    for digit in 0...9 {
        found += try lines(containing: "cornerRadius: \(digit)", except: ["Components.swift"])
        found += try lines(containing: "hoverGround(\(digit)", except: ["Components.swift"])
        // `hoverable(0)`: a row flush with the list it is in.
        if digit > 0 { found += try lines(containing: "hoverable(\(digit)", except: ["Components.swift"]) }
    }
    #expect(found.isEmpty, "use Radius: \(found)")
}

/// A hairline is `Color.line` at full strength: the copies of a card had drifted to 0.6 and 0.7.
@Test func hairlinesAreOneStrength() throws {
    #expect(try lines(containing: "Color.line.opacity(").isEmpty, "use Color.line")
}

/// One motion, `Motion.quick`, which stands still under Reduce Motion; a page writing its own
/// duration ignored the setting (the library's folds did).
@Test func motionIsMotionQuick() throws {
    #expect(try lines(containing: "(duration:", except: ["Structure.swift"]).isEmpty, "use Motion.quick")
}

/// A lasting animation is not driven frame by frame through SwiftUI: every frame walks the whole
/// window's display list (docs/architecture/20261206-macos_ui_conventions.md#constraints).
@Test func noFrameByFrameAnimation() throws {
    #expect(try lines(containing: "TimelineView(.animation").isEmpty)
    #expect(try lines(containing: "repeatForever").isEmpty)
}

/// Copying goes through `copyText`, and sizes through `L.bytes`, which writes them in the app's
/// language rather than the system's.
@Test func copyingAndSizesGoThroughTheirHelpers() throws {
    #expect(try lines(containing: "NSPasteboard.general", except: ["Components.swift"]).isEmpty, "use copyText")
    #expect(try lines(containing: "ByteCountFormatter").isEmpty, "use L.bytes")
}

/// A page asks the store or the run model, which sends the request: requests written in the views
/// had drifted from escaping their ids (`API.q`). Pictures are read by the component given an `API`.
@Test func pagesDoNotSendRequests() throws {
    let ui = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources/Janus/UI").standardizedFileURL
    var found: [String] = []
    for case let url as URL in FileManager.default.enumerator(at: ui, includingPropertiesForKeys: nil)! where url.pathExtension == "swift" {
        for (n, line) in try String(contentsOf: url, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let code = line.components(separatedBy: "//").first ?? ""
            if ["api.get(", "api.post(", "api.put(", "api.delete("].contains(where: code.contains) { found.append("\(url.lastPathComponent):\(n + 1)") }
        }
    }
    #expect(found.isEmpty, "move into the store: \(found)")
}

/// The lines of the interface's sources (`UI/`) that contain `text`, comments left out.
private func uiLines(containing text: String) throws -> [String] {
    let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources/Janus/UI").standardizedFileURL
    var found: [String] = []
    for case let url as URL in FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil)! where url.pathExtension == "swift" {
        for (n, line) in try String(contentsOf: url, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false).enumerated() {
            let code = line.components(separatedBy: "//").first ?? ""
            if code.contains(text) { found.append("\(url.lastPathComponent):\(n + 1)") }
        }
    }
    return found
}

/// A page's busy flag goes up before the task starts (`Binding.run`, `AsyncButton`): raised
/// inside the task, a second click before it ran sent the same thing twice.
@Test func busyFlagsGoUpBeforeTheTask() throws {
    let found = try ["busy = true", "saving = true"].flatMap { try uiLines(containing: $0) }
    #expect(found.isEmpty, "use $flag.run { … }: \(found)")
}

/// Sheets open through the window's one router (`AppSheet`, shown by `MainView`): a page that
/// presents its own sheet can ask for the window while another is up. The macOS permissions
/// review comes before the pages (`App.swift`); connecting an account keeps its own flow's sheet.
@Test func sheetsOpenThroughTheRouter() throws {
    let found = try lines(containing: ".sheet(", except: ["MainView.swift", "App.swift", "StewardView.swift"])
    #expect(found.isEmpty, "add a case to AppSheet: \(found)")
}

/// A wait in the interface stops when its task is cancelled: a `try? await Task.sleep` goes on
/// at once when cancelled, so what follows it checks (or `task(id:debounce:)` does the wait).
@Test func sleepsCheckForCancellation() throws {
    let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../Sources/Janus/UI").standardizedFileURL
    var found: [String] = []
    for case let url as URL in FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil)! where url.pathExtension == "swift" {
        let lines = try String(contentsOf: url, encoding: .utf8).split(separator: "\n", omittingEmptySubsequences: false)
        for (n, line) in lines.enumerated() where line.contains("try? await Task.sleep") {
            if !lines[(n + 1)...min(n + 2, lines.count - 1)].contains(where: { $0.contains("isCancelled") }) { found.append("\(url.lastPathComponent):\(n + 1)") }
        }
    }
    #expect(found.isEmpty, "check Task.isCancelled after the wait: \(found)")
}
