@testable import JanusState
import Testing

/// 设置 › 通用 › 全部快捷键 shows every shortcut once, each with keys of its own.
@Test func theListHasEveryShortcutOnce() {
    let lines = Shortcut.Part.allCases.flatMap(Shortcut.lines)
    #expect(lines.flatMap(\.keys).count == Shortcut.allCases.count)
    #expect(Set(lines.flatMap(\.keys)) == Set(Shortcut.allCases))
    #expect(Set(Shortcut.allCases.map(\.caps)).count == Shortcut.allCases.count, "no two take the same keys")
    #expect(Shortcut.Part.allCases.allSatisfy { !Shortcut.lines($0).isEmpty })
}

/// Keys are written in macOS's order, and those that do a part of one thing each share a line.
@Test func aLineSaysItsKeys() throws {
    #expect(Shortcut.newLoose.caps == ["⌥", "⌘", "N"])
    #expect(Shortcut.fillPage.caps == ["⌃", "⌘", "P"])
    #expect(Shortcut.answer.caps == ["⌘", "↩"])
    #expect(Shortcut.replayBack.caps == ["←"])
    let zoom = try #require(Shortcut.lines(.look).first { $0.keys.contains(.zoomIn) })
    #expect(zoom.keys == [.zoomIn, .zoomOut, .wholePicture] && !zoom.when.isEmpty)
    #expect(Shortcut.lines(.work).filter { $0.keys.contains(.answer) || $0.keys.contains(.decline) }.map(\.when).allSatisfy { $0 == Shortcut.answer.when }, "each says when in full")
}
