import AppKit
@testable import JanusBase
@testable import JanusDesign
@testable import JanusState
import SwiftUI
import Testing

/// A composer field holding an input method's composition of `text`.
@MainActor
private func composing(_ text: String) -> ComposerField.TextView {
    let tv = ComposerField.TextView(frame: NSRect(x: 0, y: 0, width: 240, height: 60))
    tv.string = ""
    tv.setMarkedText(text, selectedRange: NSRange(location: (text as NSString).length, length: 0),
                     replacementRange: NSRange(location: NSNotFound, length: 0))
    return tv
}

/// While a pinyin composition is in progress, the bindings still hold the last committed
/// text. A SwiftUI redraw must not write that back over the composition.
@Test @MainActor func aStateUpdateDoesNotSwallowAnInputMethodComposition() {
    let tv = composing("ni")
    #expect(tv.hasMarkedText())

    tv.syncText("")
    #expect(tv.string == "ni")
    #expect(tv.hasMarkedText())

    // Committing replaces the marked text; from then on the bindings are in charge again.
    tv.insertText("你", replacementRange: NSRange(location: NSNotFound, length: 0))
    #expect(!tv.hasMarkedText() && tv.string == "你")
    tv.syncText("你好")
    #expect(tv.string == "你好")
}

/// While an input method is composing, what it shows is not in the draft, so the field says so for
/// the grey text to make way; committing it, or giving it up, ends that.
@Test @MainActor func aCompositionIsToldFromAnEmptyField() {
    var text = "", composing = false
    let field = ComposerField(text: Binding { text } set: { text = $0 }, height: .constant(0), composing: Binding { composing } set: { composing = $0 },
                              disabled: false, sendKey: .standard) {}
    let coordinator = field.makeCoordinator(), tv = ComposerField.TextView(frame: NSRect(x: 0, y: 0, width: 240, height: 60))
    tv.delegate = coordinator
    let nowhere = NSRange(location: NSNotFound, length: 0)
    tv.setMarkedText("d'fa's", selectedRange: NSRange(location: 6, length: 0), replacementRange: nowhere)
    #expect(composing && text.isEmpty)
    tv.insertText("的发生", replacementRange: nowhere)
    #expect(!composing && text == "的发生")
    tv.string = ""
    tv.setMarkedText("d", selectedRange: NSRange(location: 1, length: 0), replacementRange: nowhere)
    #expect(composing)
    tv.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: nowhere)
    #expect(!composing)
}

extension RealWindow {
    /// The same in a form's box: its grey text goes while composing and is back once that is given up.
    @Test @MainActor func aFormsBoxHidesItsGreyTextWhileComposing() async throws {
        // The typefaces first: another test making them known between two drawings changes the grey text.
        Typeface.register()
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 300, height: 120), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.ignoresMouseEvents = true
        window.alphaValue = 0
        let host = NSHostingView(rootView: TextArea(text: .constant(""), placeholder: "占位文字").frame(width: 300, height: 120))
        window.contentView = host
        window.orderFrontRegardless()
        defer { window.close() }
        func find(_ v: NSView) -> NSTextView? { v as? NSTextView ?? v.subviews.lazy.compactMap(find).first }
        host.layoutSubtreeIfNeeded()
        let field = try #require(find(host))
        window.makeFirstResponder(field)
        field.insertionPointColor = .clear
        func drawn() async throws -> Data {
            for _ in 0..<8 { host.layoutSubtreeIfNeeded(); try await Task.sleep(for: .milliseconds(30)) }
            let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
            host.cacheDisplay(in: host.bounds, to: rep)
            return try #require(rep.tiffRepresentation)
        }
        let nowhere = NSRange(location: NSNotFound, length: 0)
        let empty = try await drawn()
        // A blank stands for what is composed: with nothing else drawn, only the grey text is gone.
        field.setMarkedText(" ", selectedRange: NSRange(location: 1, length: 0), replacementRange: nowhere)
        #expect(try await drawn() != empty)
        field.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: nowhere)
        #expect(try await drawn() == empty)
    }
}

/// Text that really changes from outside replaces the field's text but keeps the caret in it.
@Test @MainActor func externalTextKeepsTheCaretInsideTheText() {
    let tv = ComposerField.TextView(frame: NSRect(x: 0, y: 0, width: 240, height: 60))
    tv.string = "hello world"
    tv.setSelectedRange(NSRange(location: 5, length: 0))

    tv.syncText("hello brave world")
    #expect(tv.selectedRange() == NSRange(location: 5, length: 0))

    tv.setSelectedRange(NSRange(location: 17, length: 0))
    tv.syncText("hi")
    #expect(tv.selectedRange() == NSRange(location: 2, length: 0))
}

/// A file picked for the word being written is written into the field: the caret goes after it, at the end as in
/// the middle, and typing goes on there.
@Test @MainActor func theCaretGoesOnAfterWhatWasPicked() {
    var text = "", caret: DraftCaret?
    let field = ComposerField(text: Binding { text } set: { text = $0 }, height: .constant(0), disabled: false, sendKey: .standard,
                              caret: Binding { caret } set: { caret = $0 }) {}
    let coordinator = field.makeCoordinator(), tv = ComposerField.TextView(frame: NSRect(x: 0, y: 0, width: 240, height: 60))
    tv.delegate = coordinator
    let here = NSRange(location: NSNotFound, length: 0)
    tv.insertText("看一下@ma", replacementRange: here)
    #expect(text == "看一下@ma" && caret == DraftCaret("看一下@ma", at: 6))
    tv.syncText("看一下@main.rs ")
    tv.insertText("的", replacementRange: here)
    #expect(tv.string == "看一下@main.rs 的", "nobody said where: at the end, as before")

    tv.setSelectedRange(NSRange(location: 3, length: 0))
    #expect(caret == DraftCaret("看一下@main.rs 的", at: 3), "moved without writing")
    tv.syncText("看一下@a.md @main.rs 的", caret: DraftCaret("看一下@a.md @main.rs 的", at: 9))
    tv.insertText("和", replacementRange: here)
    #expect(tv.string == "看一下@a.md 和@main.rs 的")
}

/// ⌘↩ must wait until the input method commits; otherwise it sends a draft without the
/// characters still being composed.
@Test @MainActor func commandReturnWaitsForTheInputMethod() throws {
    let tv = composing("ni")
    var sends = 0
    tv.onSubmit = { sends += 1 }
    let event = try #require(NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0,
        windowNumber: 0, context: nil, characters: "\r", charactersIgnoringModifiers: "\r",
        isARepeat: false, keyCode: 36))

    tv.keyDown(with: event)
    #expect(sends == 0)

    tv.unmarkText()
    tv.keyDown(with: event)
    #expect(sends == 1)
}

/// A Return key press with the given modifiers.
private func returnKey(_ flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
    try #require(NSEvent.keyEvent(
        with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0,
        windowNumber: 0, context: nil, characters: "\r", charactersIgnoringModifiers: "\r",
        isARepeat: false, keyCode: 36))
}

/// Which presses send under each choice in Settings › 通用: ⌘↩ always does; a bare ↩ only
/// when ↩ is the send key, and then ⇧, ⌥ or ⌃ with it starts a new line instead.
@Test func theSendKeyDecidesWhichPressesSend() {
    let enter: UInt16 = 76, letter: UInt16 = 0
    #expect(SendKey.standard == .returnKey)
    #expect(SendKey.commandReturn.sends(keyCode: 36, modifiers: .command))
    #expect(SendKey.commandReturn.sends(keyCode: enter, modifiers: .command))
    #expect(!SendKey.commandReturn.sends(keyCode: 36, modifiers: []))
    #expect(!SendKey.commandReturn.sends(keyCode: 36, modifiers: .shift))

    #expect(SendKey.returnKey.sends(keyCode: 36, modifiers: []))
    #expect(SendKey.returnKey.sends(keyCode: enter, modifiers: .numericPad))
    #expect(SendKey.returnKey.sends(keyCode: 36, modifiers: .command))
    for flags: NSEvent.ModifierFlags in [.shift, .option, .control] {
        #expect(!SendKey.returnKey.sends(keyCode: 36, modifiers: flags))
    }
    #expect(!SendKey.returnKey.sends(keyCode: letter, modifiers: []))
}

/// ↩ is the send key until changed: ↩ sends and ⇧↩ starts a new line in the field. With ⌘↩
/// chosen, a bare ↩ starts a new line too.
@Test @MainActor func returnSendsWhenItIsTheSendKey() throws {
    let tv = ComposerField.TextView(frame: NSRect(x: 0, y: 0, width: 240, height: 60))
    tv.string = "hello"
    tv.setSelectedRange(NSRange(location: 5, length: 0))
    var sends = 0
    tv.onSubmit = { sends += 1 }

    tv.keyDown(with: try returnKey(.shift))
    #expect(sends == 0 && tv.string == "hello\n")
    tv.keyDown(with: try returnKey())
    #expect(sends == 1 && tv.string == "hello\n", "↩ is the send key until changed")
    tv.keyDown(with: try returnKey(.command))
    #expect(sends == 2)

    tv.sendKey = .commandReturn
    tv.keyDown(with: try returnKey())
    #expect(sends == 2 && tv.string == "hello\n\n")
}

/// A bare ↩ during an input method's composition commits the composition; it does not send.
@Test @MainActor func returnCommitsACompositionInsteadOfSending() throws {
    let tv = composing("ni")
    tv.sendKey = .returnKey
    var sends = 0
    tv.onSubmit = { sends += 1 }
    tv.keyDown(with: try returnKey())
    #expect(sends == 0)
}

/// The choice is kept on this Mac: a new setting over the same defaults reads it back.
@Test @MainActor func theSendKeyChoiceIsRemembered() throws {
    let suite = "janus-test-send-key-\(UUID().uuidString)"
    let defaults = try #require(UserDefaults(suiteName: suite))
    defer { defaults.removePersistentDomain(forName: suite) }
    #expect(SendKeySetting(defaults: defaults).value == .returnKey)
    SendKeySetting(defaults: defaults).value = .commandReturn
    #expect(SendKeySetting(defaults: defaults).value == .commandReturn)
}

/// A panel whose tabs need more room gets it (the steward's, in English), as long as the conversation
/// keeps enough of its own.
@Test func aPanelIsAsWideAsItsTabsNeed() {
    #expect(PanelRoom.side(1006) == 1006 * 0.44 && PanelRoom.side(1006, fits: 500) == 500)
    #expect(PanelRoom.side(1006, fits: 300) == PanelRoom.side(1006), "no narrower for short words")
    #expect(PanelRoom.side(1006, fits: 900) == 526, "the conversation keeps 480")
    #expect(PanelRoom.side(820, fits: 500) == PanelRoom.side(820), "and all it had in a small page")
    #expect(PanelRoom.side(700, fits: 500) == 500 && PanelRoom.side(400, fits: 500) == 400, "over the conversation, no wider than the page")
}

/// Covered by the panel beside it (`PanelBeside`), the box lets go of the cursor and cannot get it
/// back: what is typed would go where nobody sees it.
@Test @MainActor func aCoveredBoxHasNoCursor() throws {
    func page(covered: Bool) -> some View {
        PanelBeside(width: 900, open: true, full: covered) {
            ComposerField(text: .constant("写了一半"), height: .constant(40), disabled: false, sendKey: .returnKey, onSubmit: {})
        } panel: { Color.clear }
    }
    let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 900, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
    let host = NSHostingView(rootView: page(covered: false))
    window.contentView = host
    host.layoutSubtreeIfNeeded()
    func box(in view: NSView) -> ComposerField.TextView? { view as? ComposerField.TextView ?? view.subviews.lazy.compactMap(box).first }
    let tv = try #require(box(in: host))
    #expect(window.makeFirstResponder(tv) && window.firstResponder === tv)
    host.rootView = page(covered: true)
    host.layoutSubtreeIfNeeded()
    #expect(window.firstResponder !== tv)
    window.makeFirstResponder(tv)
    #expect(window.firstResponder !== tv, "nor when something asks for it")
    host.rootView = page(covered: false)
    host.layoutSubtreeIfNeeded()
    #expect(window.makeFirstResponder(tv) && window.firstResponder === tv && tv.string == "写了一半")
}

extension RealWindow {
    /// With the panel over the whole page, Esc reaches the page whatever has the cursor: nothing, since
    /// the covered box let go of it, or the panel's own box. The covered one hears no key. A 「取消」 in the panel takes it first.
    @Test(arguments: [false, true], [false, true]) @MainActor func escLeavesTheFullPage(typingInThePanel: Bool, cancels: Bool) async throws {
        @MainActor final class Heard { var closed = 0; var left = 0, covered = 0, cancelled = 0 }
        let heard = Heard()
        func page(full: Bool) -> some View {
            PanelBeside(width: 900, open: true, full: full) {
                ComposerField(text: .constant(""), height: .constant(40), disabled: false, sendKey: .returnKey, onNavigate: { _ in heard.covered += 1; return true }, onSubmit: {})
            } panel: {
                ComposerField(text: .constant(""), height: .constant(40), disabled: false, sendKey: .returnKey, onNavigate: { _ in false }, onSubmit: {})
                if cancels { Button("取消") { heard.cancelled += 1 }.keyboardShortcut(.cancelAction) }
            }
            .onEsc(perform: full ? { heard.left += 1 } : { heard.closed += 1 })
        }
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 900, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.alphaValue = 0
        let host = NSHostingView(rootView: page(full: false))
        window.contentView = host
        window.makeKeyAndOrderFront(nil)
        defer { window.close() }
        host.layoutSubtreeIfNeeded()
        func boxes(in view: NSView) -> [ComposerField.TextView] { (view as? ComposerField.TextView).map { [$0] } ?? view.subviews.flatMap(boxes) }
        let found = boxes(in: host)
        try #require(found.count == 2)
        window.makeFirstResponder(found[0])
        host.rootView = page(full: true)
        for _ in 0..<5 { host.layoutSubtreeIfNeeded(); try await Task.sleep(for: .milliseconds(30)) }
        if typingInThePanel { try #require(window.makeFirstResponder(found[1])) }
        let esc = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                                characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53))
        window.sendEvent(esc)
        try await Task.sleep(for: .milliseconds(50))
        if !cancels {
            // Out of the full page, the next one closes the panel.
            host.rootView = page(full: false)
            for _ in 0..<5 { host.layoutSubtreeIfNeeded(); try await Task.sleep(for: .milliseconds(30)) }
            window.sendEvent(esc)
            try await Task.sleep(for: .milliseconds(50))
        }
        #expect(heard.closed == (cancels ? 0 : 1) && heard.left == (cancels ? 0 : 1) && heard.cancelled == (cancels ? 1 : 0) && heard.covered == 0, "closed \(heard.closed), left \(heard.left), cancelled \(heard.cancelled), first responder: \(String(describing: window.firstResponder))")
    }
}

/// Whether a small panel is open over the page, and how often Esc left the page.
@Observable @MainActor private final class EscPage {
    var popover = false
    @ObservationIgnored var left = 0
}

private struct EscPageView: View {
    @Bindable var page: EscPage
    var body: some View {
        PanelBeside(width: 900, open: true, full: false) {
            ComposerField(text: .constant(""), height: .constant(40), disabled: false, sendKey: .returnKey, onNavigate: { _ in false }, onSubmit: {})
        } panel: {
            ComposerField(text: .constant(""), height: .constant(40), disabled: false, sendKey: .returnKey, onNavigate: { _ in false }, onSubmit: {})
                .popover(isPresented: $page.popover, width: 200) { Text(verbatim: "选一个") }
        }
        .onEsc { page.left += 1 }
    }
}

extension RealWindow {
    /// What Esc puts away first is what is over the box: words an input method is composing (in the
    /// conversation's box or the panel's), the suggestions the box has open, a small panel over the page.
    /// The page and its panel stay for that one; the next Esc is theirs.
    @Test(arguments: ["composing 0", "composing 1", "suggestions", "popover"]) @MainActor func escFirstPutsAwayWhatIsOverTheBox(what: String) async throws {
        let page = EscPage()
        let window = NSWindow(contentRect: CGRect(x: 0, y: 0, width: 900, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let host = NSHostingView(rootView: EscPageView(page: page))
        window.contentView = host
        window.makeKeyAndOrderFront(nil)
        defer { window.close() }
        try await Task.sleep(for: .milliseconds(300))
        host.layoutSubtreeIfNeeded()
        func boxes(in view: NSView) -> [ComposerField.TextView] { (view as? ComposerField.TextView).map { [$0] } ?? view.subviews.flatMap(boxes) }
        let found = boxes(in: host)
        try #require(found.count == 2)
        let box = found[what == "composing 1" ? 1 : 0]
        try #require(window.makeFirstResponder(box))
        func esc() async throws {
            let e = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                                  context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53))
            window.sendEvent(e)
            try await Task.sleep(for: .milliseconds(400))
        }
        var closedSuggestions = 0
        switch what {
        case "suggestions": box.onNavigate = { _ in closedSuggestions += 1; return closedSuggestions == 1 }
        case "popover":
            page.popover = true
            try await Task.sleep(for: .milliseconds(600))
        default: box.setMarkedText("ni", selectedRange: NSRange(location: 2, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
        }
        try await esc()
        #expect(page.left == 0 && !page.popover && !box.hasMarkedText() && box.string.isEmpty, "\(what): left \(page.left), popover \(page.popover), text \(box.string)")
        try await esc()
        #expect(page.left == 1, "\(what): the next one is the page's")
    }
}
