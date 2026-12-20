import SwiftUI

/// The red dot that closes what floats over the window as a window of its own (the settings panel),
/// drawn the way the system draws a window's close button: a red dot in a fine outline, its ✕ only
/// while the pointer is on it, a darker red while pressed. Drawn rather than taken from AppKit: the
/// system's button out of a title bar shows its ✕ on hover by private means, and turns grey with
/// the app in the background, where the end-to-end test's windows always are.
package struct WindowCloseButton: View {
    let label: String
    let help: String
    let action: () -> Void
    package init(label: String, help: String, action: @escaping () -> Void) {
        self.label = label
        self.help = help
        self.action = action
    }
    @Local private var place = UUID()

    package var body: some View {
        Button(action: action) { EmptyView() }
            .buttonStyle(CloseDotStyle())
            .help(help)
            .accessibilityLabel(label)
            .probedButton(label, id: place, action: action)
    }
}

private struct CloseDotStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Hovered { CloseDot(hovering: $0, pressed: configuration.isPressed) }
    }

    private struct Hovered<Content: View>: View {
        @ViewBuilder let content: (Bool) -> Content
        @Local private var on = false
        var body: some View { content(on).onHover { on = $0 } }
    }
}

/// The dot itself, sized and coloured as the system's (macOS 26 made the window buttons 14 points
/// across, from 12).
struct CloseDot: View {
    let hovering: Bool
    let pressed: Bool

    static var diameter: CGFloat {
        if #available(macOS 26, *) { 14 } else { 12 }
    }

    var body: some View {
        let d = Self.diameter
        ZStack {
            Circle().fill(LinearGradient(colors: [Self.top, Self.bottom], startPoint: .top, endPoint: .bottom))
            if pressed { Circle().fill(Color.black.opacity(0.2)) }
            // A lighter rim inside a fine dark outline, as the system's glass has.
            Circle().strokeBorder(Color.white.opacity(0.2), lineWidth: 1)
            Circle().strokeBorder(Color.black.opacity(0.15), lineWidth: 0.5)
            if hovering || pressed {
                Path { p in
                    let a = d * 0.28, b = d * 0.72
                    p.move(to: CGPoint(x: a, y: a)); p.addLine(to: CGPoint(x: b, y: b))
                    p.move(to: CGPoint(x: b, y: a)); p.addLine(to: CGPoint(x: a, y: b))
                }
                .stroke(Self.glyph, style: StrokeStyle(lineWidth: d * 0.16, lineCap: .butt))
            }
        }
        .frame(width: d, height: d)
        .contentShape(Circle())
    }

    // The system's colours, the same in light and dark: a red a shade lighter at the top, and a
    // dark red ✕.
    private static let top = Color(red: 0.98, green: 0.47, blue: 0.40)
    private static let bottom = Color(red: 0.96, green: 0.40, blue: 0.33)
    private static let glyph = Color(red: 0.66, green: 0.08, blue: 0.0)
}
