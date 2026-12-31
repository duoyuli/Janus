import Foundation
import Testing

// The shared pieces of the interface have one home each: these checks keep a page from drawing its
// own copy again, which is how the copies drifted apart (card borders at three strengths and four
// radii, popovers at five widths).

/// The interface's sources: the shared components and every page.
private let ui = ["JanusDesign", "JanusPeople", "JanusSession", "JanusProjects", "JanusRuns", "JanusSolos", "JanusSteward", "JanusSettings", "JanusShell"]

/// The pages among them: the features' stores beside them left out.
private func pages() throws -> [Source] { try ui.flatMap(sources).filter { !$0.isStore } }

/// The lines of the pages that contain `text`, comments left out, as `File:line`.
private func pageLines(containing text: String) throws -> [String] {
    try pages().flatMap { file in file.code.enumerated().filter { $0.element.contains(text) }.map { "\(file.name):\($0.offset + 1)" } }
}

/// A card is `Card`: one radius, one hairline. The floating panels over the run page (with their
/// shadow) and the router guide's picture of its nodes are not cards.
@Test func cardsAreDrawnByCard() throws {
    // The scan reads the sources: it finds the one card there is.
    #expect(try lines(containing: "struct Card<").count == 1)
    let found = try lines(containing: ".background(Color.card, in: RoundedRectangle", except: ["Components.swift"])
    #expect(found.isEmpty, "use Card: \(found)")
}

/// What folds is there or gone at once (`Disclosure.swift`), and so are the rows of a list: moved, the words of
/// one that goes were drawn over those of the next. Only scrolling is moved by hand, and what stands out for a
/// moment fades.
@Test func whatFoldsIsNotMoved() throws {
    let moved = try pages().flatMap { file in
        file.code.enumerated().filter { $0.element.contains("withAnimation") && !$0.element.contains("scrollTo(") && !$0.element.contains("draftSought = nil") }.map { "\(file.name):\($0.offset + 1)" }
    }
    #expect(moved.isEmpty, "fold without withAnimation: \(moved)")
    // The faces on the start page are pictures, each in a place of its own.
    let lists = try pages().flatMap { file in
        file.code.enumerated().filter { $0.element.contains(".animation(") && $0.element.contains(".map(") }.map { _ in file.name }
    }
    #expect(lists == ["StartView.swift"], "a list's rows are there at once: \(lists)")
}

/// A short inline label is a `Tag`: one shape, one ground.
@Test func labelsAreDrawnByTag() throws {
    let found = try lines(containing: "in: RoundedRectangle(cornerRadius: Radius.chip)", except: ["Surfaces.swift"])
    #expect(found.isEmpty, "use Tag: \(found)")
}

/// Text is one of `Font`'s own steps and a symbol one of `IconSize`'s (docs/architecture/20261206-macos_ui_conventions.md#design_tokens):
/// a system style is another face at another size, and sizes written on the pages had come to a
/// dozen, half a point apart. Only `Theme.swift` writes one.
@Test(arguments: [
    #"\.font\((.*[ (])?\.(largeTitle|title[23]?|headline|subheadline|body|callout|caption2?|footnote)\b"#,
    #"\.system\((size:|\.)"#,
    #"\.custom\("#,
    #"\.ui\("#,
    #"\bmono\("#,
    #"[sS]ystemFont\(ofSize: *[0-9]"#,
    #"\bNSFont\((name|descriptor):"#,
])
func fontsComeFromTheTheme(_ written: String) throws {
    let pattern = try Regex(written)
    let found = try sources().filter { $0.name != "Theme.swift" }.flatMap { file in
        file.code.enumerated().filter { $0.element.contains(pattern) }.map { "\(file.name):\($0.offset + 1)" }
    }
    #expect(found.isEmpty, "use Font.text, .note, .fine and the like, or .icon(_:) for a symbol: \(found)")
}

/// A corner is one of `Radius`'s few sizes, or follows from one (`inside`, `Avatar.radius`): the
/// pages had come to nineteen of them, and a block inside another no longer followed its curve.
@Test func radiiComeFromRadius() throws {
    var found: [String] = []
    for digit in 0...9 {
        found += try lines(containing: "cornerRadius: \(digit)", except: ["Components.swift"])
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
/// window's display list.
@Test func noFrameByFrameAnimation() throws {
    #expect(try lines(containing: "TimelineView(.animation").isEmpty)
    #expect(try lines(containing: "repeatForever").isEmpty)
}

/// Copying goes through the app's effects (`SystemEffects.copy`), so a test sees what was copied
/// instead of the pasteboard changing: a view copies with `@Environment(\.copy)`, a store with
/// `services.effects.copy`. Only `Clipboard.swift` touches the pasteboard, and only the effects and
/// the environment value's default call it. Sizes go through `L.bytes`, which writes them in the
/// app's language rather than the system's.
@Test func copyingAndSizesGoThroughTheirHelpers() throws {
    #expect(try lines(containing: "NSPasteboard.general", except: ["Clipboard.swift"]).isEmpty, "use copyText")
    let copies = try lines(containing: "copyText(", except: ["Clipboard.swift", "SystemEffects.swift", "Components.swift"])
    #expect(copies.isEmpty, "copy with @Environment(\\.copy) or services.effects.copy: \(copies)")
    #expect(try lines(containing: "ByteCountFormatter").isEmpty, "use L.bytes")
}

/// Opening a page, a file or a folder and showing one in Finder go through the app's effects too
/// (`SystemEffects.open`, `.reveal`), so a test driving the app sees what was opened instead of the
/// browser or Finder coming up: a view with `@Environment(\.openURL)`, `\.reveal` or
/// `\.openWithApp`, a store with `services.effects`. Only the effects call `NSWorkspace` for it, and
/// the Mac permissions' own system calls, which open System Settings; `janus-apple` is a program of
/// its own.
@Test func openingGoesThroughTheEffects() throws {
    let calls = ["NSWorkspace.shared.open(", "NSWorkspace.shared.openApplication(", "activateFileViewerSelecting"]
    let found = try sources().filter { !$0.path.hasPrefix("JanusApple/") && !["SystemEffects.swift", "MacPermissions.swift"].contains($0.name) }.flatMap { file in
        file.code.enumerated().filter { line in calls.contains { line.element.contains($0) } }.map { "\(file.name):\($0.offset + 1)" }
    }
    #expect(found.isEmpty, "open with @Environment(\\.openURL), \\.reveal, \\.openWithApp or services.effects: \(found)")
}

/// A page asks the store or the run model, which sends the request: requests written in the views
/// had drifted from escaping their ids (`API.q`). Pictures and documents are read through them too
/// (`AppStore.picture`, `DocSource`).
@Test func pagesDoNotSendRequests() throws {
    let found = try pageLines(containing: "api.")
    #expect(found.isEmpty, "move into the store: \(found)")
}

/// A page's busy flag goes up before the task starts (`Binding.run`, `AsyncButton`): raised
/// inside the task, a second click before it ran sent the same thing twice.
@Test func busyFlagsGoUpBeforeTheTask() throws {
    let found = try ["busy = true", "saving = true"].flatMap(pageLines)
    #expect(found.isEmpty, "use $flag.run { … }: \(found)")
}

/// Sheets open through the window's one router (`AppSheet`, shown by `MainView`): a page that
/// presents its own sheet can ask for the window while another is up. The macOS permissions
/// review comes before the pages (`RootView`).
@Test func sheetsOpenThroughTheRouter() throws {
    let found = try lines(containing: ".sheet(", except: ["MainView.swift", "RootView.swift"])
    #expect(found.isEmpty, "add a case to AppSheet: \(found)")
}

/// A wait in the interface stops when its task is cancelled: a `try? await Task.sleep` goes on
/// at once when cancelled, so what follows it checks (or `task(id:debounce:)` does the wait).
@Test func sleepsCheckForCancellation() throws {
    var found: [String] = []
    for file in try pages() {
        let lines = file.lines
        for (n, line) in lines.enumerated() where line.contains("try? await Task.sleep") {
            if !lines[(n + 1)...min(n + 2, lines.count - 1)].contains(where: { $0.contains("isCancelled") }) { found.append("\(file.name):\(n + 1)") }
        }
    }
    #expect(found.isEmpty, "check Task.isCancelled after the wait: \(found)")
}
