import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusDriver
@testable import JanusSession
@testable import JanusState
@testable import JanusWire
import SwiftUI
import Testing

private final class Window: NSWindow {
    override var canBecomeKey: Bool { true }
}

extension RealWindow {
    /// With keyboard navigation on, Tab gets from a text field to the foot of a reply, which shows for it alone, and Return
    /// copies that reply; once the keyboard is elsewhere it is gone again. One step of Tab is all there is in a process that
    /// is not the app in front.
    @MainActor @Test(.enabled(if: KeyboardNavigation.inVM)) func aReplyIsCopiedByTheKeyboard() async throws {
        let before = KeyboardNavigation.read()
        defer { KeyboardNavigation.write(before) }
        try await KeyboardNavigation.turn(true)
        let run = RecordModel(id: "foot", owner: .solo, store: testStore), probes = DriverProbes(), heard = Heard()
        func reply(_ n: Int) -> some View {
            Text(verbatim: "第 \(n) 条").modifier(ReplyFoot(run: run, said: "今天 18:0\(n)", events: [Event(["seq": JSON(n), "type": "member.message", "actor": "lead", "data": ["text": JSON("第 \(n) 条的原文\n")]])]))
        }
        let window = Window(contentRect: NSRect(x: 200, y: 400, width: 320, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: VStack(alignment: .leading) {
            TextField("", text: .constant(""))
            ScrollView { VStack(alignment: .leading) { ForEach(0..<3, id: \.self, content: reply) } }
        }.frame(width: 320, height: 200).environment(\.probes, probes).environment(\.copy) { heard.said.append($0) }.janusLook())
        window.makeKeyAndOrderFront(nil)
        defer { window.close() }
        try await Task.sleep(for: .milliseconds(300))
        let content = try #require(window.contentView), field = try #require(find(NSTextField.self, in: content).first)
        func press(_ characters: String, _ code: UInt16) async throws {
            window.sendEvent(try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                                           context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)))
            try await Task.sleep(for: .milliseconds(200))
        }
        window.makeFirstResponder(field)
        try await Task.sleep(for: .milliseconds(200))
        #expect(probes.clickable.isEmpty, "nothing is there before the keyboard gets to it")
        try await press("\t", 48)
        #expect(probes.clickable == [L.text("复制")])
        try await press("\r", 36)
        #expect(heard.taken == ["第 0 条的原文"])
        window.makeFirstResponder(field)
        try await Task.sleep(for: .milliseconds(200))
        #expect(probes.clickable.isEmpty, "the keyboard is elsewhere")
    }
}
