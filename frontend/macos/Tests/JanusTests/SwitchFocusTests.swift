import AppKit
import Combine
@testable import JanusDesign
import SwiftUI
import Testing

private final class Window: NSWindow {
    override var canBecomeKey: Bool { true }
}

@MainActor private final class Shown: ObservableObject {
    @Published var open = false
    @Published var on = false
    var frame = CGRect.zero
}

private struct Opens: View {
    @ObservedObject var shown: Shown

    var body: some View {
        Color.clear.frame(width: 300, height: 100)
            .popover(isPresented: $shown.open, width: 200) {
                Toggle("", isOn: $shown.on).toggleStyle(.janus)
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { shown.frame = $0 }
            }
            .onAppear { shown.open = true }
    }
}

/// 「键盘导航」 of System Settings, for this whole Mac, which is why the test that turns it runs in the VM alone.
private enum KeyboardNavigation {
    private static let key = "AppleKeyboardUIMode" as CFString

    static func read() -> CFPropertyList? { CFPreferencesCopyValue(key, kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost) }

    static func write(_ value: CFPropertyList?) {
        CFPreferencesSetValue(key, value, kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost)
        CFPreferencesSynchronize(kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost)
        let changed = Notification.Name("com.apple.KeyboardUIModeDidChange")
        DistributedNotificationCenter.default().postNotificationName(changed, object: nil, userInfo: nil, deliverImmediately: true)
    }

    @MainActor static func turn(_ on: Bool) async throws {
        write((on ? 2 : 0) as CFNumber)
        for _ in 0..<50 where NSApplication.shared.isFullKeyboardAccessEnabled != on { try await Task.sleep(for: .milliseconds(20)) }
        try #require(NSApp.isFullKeyboardAccessEnabled == on)
    }

    static var inVM: Bool {
        var is_ = Int32(0), size = MemoryLayout<Int32>.size
        return sysctlbyname("kern.hv_vmm_present", &is_, &size, nil, 0) == 0 && is_ == 1
    }
}

extension RealWindow {
    /// As the system's own: a popover opens with its switch left alone and a click only turns it, until the person has
    /// keyboard navigation on; then Tab gets to it and the space bar turns it. What the space bar does tells whether it
    /// is picked: the focus itself is only reported in the app in front.
    @MainActor @Test(.enabled(if: KeyboardNavigation.inVM)) func aSwitchIsPickedByKeyboardNavigationAlone() async throws {
        let before = KeyboardNavigation.read()
        defer { KeyboardNavigation.write(before) }

        for navigation in [true, false] {
            try await KeyboardNavigation.turn(navigation)
            let shown = Shown()
            let window = Window(contentRect: NSRect(x: 200, y: 400, width: 320, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = NSHostingView(rootView: Opens(shown: shown))
            window.makeKeyAndOrderFront(nil)
            defer { window.close() }
            var found: NSWindow?
            for _ in 0..<100 where found == nil || shown.frame == .zero {
                try await Task.sleep(for: .milliseconds(20))
                found = window.childWindows?.first { String(describing: type(of: $0)).contains("Popover") }
            }
            let popover = try #require(found)
            // Long enough for what opens by itself to have been picked.
            try await Task.sleep(for: .milliseconds(400))

            func press(_ characters: String, _ code: UInt16) async throws {
                let key = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                        windowNumber: popover.windowNumber, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code))
                popover.sendEvent(key)
                try await Task.sleep(for: .milliseconds(150))
            }

            if navigation {
                try await press(" ", 49)
                if !shown.on {
                    try await press("\t", 48)
                    try await press(" ", 49)
                }
                #expect(shown.on, "Tab gets to it and the space bar turns it")
            } else {
                try await press(" ", 49)
                #expect(!shown.on, "picked as the popover opened")
                let view = try #require(popover.contentViewController?.view ?? popover.contentView)
                let at = view.convert(NSPoint(x: shown.frame.midX, y: view.isFlipped ? shown.frame.midY : view.bounds.height - shown.frame.midY), to: nil)
                for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                    popover.sendEvent(try #require(NSEvent.mouseEvent(with: type, location: at, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: popover.windowNumber,
                                                                      context: nil, eventNumber: 0, clickCount: 1, pressure: 1)))
                    try await Task.sleep(for: .milliseconds(50))
                }
                try await Task.sleep(for: .milliseconds(150))
                #expect(shown.on, "a click turns it")
                try await press(" ", 49)
                #expect(shown.on, "picked by the click")
            }
        }
    }
}
