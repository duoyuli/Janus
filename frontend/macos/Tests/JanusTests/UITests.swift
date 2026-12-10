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
    let found = try lines(containing: "in: RoundedRectangle(cornerRadius: 4)", except: ["Components.swift"])
    #expect(found.isEmpty, "use .chip(): \(found)")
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
