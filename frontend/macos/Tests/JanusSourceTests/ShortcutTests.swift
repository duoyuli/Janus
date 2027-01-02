import Foundation
import Testing

/// A key of Janus's own is a case of `Shortcut`, which Settings › 通用 › 全部快捷键 lists: written on a page, it would
/// work and never be listed. Not in the list, and so free to be written where they are: ↩ and Esc, which say
/// the same in any app, and what works only inside a menu or a popover of its own (the quit of the menu bar icon's menu).
@Test func everyShortcutIsInTheList() throws {
    let generic = [".keyboardShortcut(.cancelAction)", ".keyboardShortcut(.defaultAction)", ".keyboardShortcut(.escape, modifiers: [])"]
    let written = try lines(containing: ".keyboardShortcut(", except: ["Shortcuts.swift", "MenuBar.swift"])
    let free = try generic.flatMap { try lines(containing: $0) }
    #expect(!free.isEmpty)
    #expect(Set(written).subtracting(free).isEmpty, "add a case to Shortcut and use .shortcut(_:): \(Set(written).subtracting(free).sorted())")
}

/// Keys a view listens for itself. Each file named here takes only keys the list leaves out.
@Test func keysListenedForAreInTheList() throws {
    let free: Set = [
        "Composer.swift",  // the send key, a setting over the list; the arrows, Tab, ↩ and Esc of its suggestions
        "Controls.swift",  // space on a switch
        "Dialogs.swift",  // Esc as the No of a question
        "DiffLines.swift",  // the arrows from line to line of a diff, ↩ and space on one as on any button
        "ProjectDrag.swift",  // Esc lets go of what is dragged
        "ReplyFoot.swift",  // ↩ and space at the foot of a reply, as on the button it stands for
        "ZoomImage.swift",  // the picture's keys of the list, while its popover has the keyboard
    ]
    let ways = [".onKeyPress(", "func performKeyEquivalent(", "func keyDown(", ".keyDown)", ".keyEquivalent = ", ".onMoveCommand", ".onDeleteCommand"]
    let heard = try sources().filter { !$0.path.hasPrefix("JanusDriver/") }.flatMap { file in
        file.code.enumerated().filter { line in ways.contains { line.element.contains($0) } && !line.element.contains("Shortcut.") }.map { (file.name, $0.offset + 1) }
    }
    #expect(free == Set(heard.map(\.0)).intersection(free), "no longer listens: \(free.subtracting(heard.map(\.0)))")
    let found = heard.filter { !free.contains($0.0) }.map { "\($0.0):\($0.1)" }
    #expect(found.isEmpty, "add a case to Shortcut and read its key from there: \(found)")
}

/// The list says what works: every one of its keys is taken somewhere.
@Test func everyListedShortcutIsUsed() throws {
    let list = try #require(try sources("JanusState").first { $0.name == "Shortcuts.swift" })
    let cases = list.code.prefix { !$0.contains("enum Part") }.filter { $0.hasPrefix("    case ") }
        .flatMap { $0.dropFirst(9).components(separatedBy: ", ").map { $0.trimmingCharacters(in: .whitespaces) } }
    #expect(cases.count > 20)
    let code = try sources().filter { $0.name != "Shortcuts.swift" }.flatMap(\.code)
    let unused = cases.filter { one in !code.contains { $0.contains(".shortcut(.\(one))") || $0.contains("Shortcut.\(one).key") } }
    #expect(unused.isEmpty, "nothing takes the keys of \(unused)")
}
