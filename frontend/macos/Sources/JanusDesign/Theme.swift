import AppKit
import CoreText
import JanusBase
import SwiftUI

// The look of Janus, light and dark (docs/architecture/20261206-macos_ui_conventions.md#design_tokens).
// Dark is quiet: greys, and color only for people, a digital employee's face, their row of the
// timeline, the dots of who is at work. Light is clear and bright: its greys lean blue, and one
// electric blue (`accent`) marks what to press and where one is; dark draws the same in `ink`.
// In both, what waits on the person (`you`) and a diff (`add`, `del`) have a color of their own.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#design_tokens
extension Color {
    /// The window behind the panes: the sidebar, the bar over a page (`WindowGround`).
    package static let base = Color(light: "#e9eefc", dark: "#18191b")
    /// A page's own surface, on the base.
    package static let pane = Color(light: "#ffffff", dark: "#212225")
    /// What stands on a pane: a composer, a card, a field.
    package static let up = Color(light: "#f4f7ff", dark: "#2a2b2f")
    /// What stands on `up`, and what is picked: a button, a tag, the chosen segment, code.
    package static let up2 = Color(light: "#e6ecfd", dark: "#35363b")
    /// A hairline.
    package static let line = Color(light: "#2a409a1f", dark: "#ffffff14")
    /// A line that has to be seen: round a composer, a field, a floating panel.
    package static let line2 = Color(light: "#2a409a3d", dark: "#ffffff26")
    /// The line round the composer being typed in.
    package static let lineOn = Color(light: "#2f5bffb3", dark: "#ffffff26")
    /// Text.
    package static let ink = Color(light: "#0f1530", dark: "#eeeef0")
    /// Text beside the main text.
    package static let dim = Color(light: "#46507a", dark: "#a9aab1")
    /// Text that is there when looked for: times, hints, placeholders.
    package static let faint = Color(light: "#5a6485", dark: "#8b8c94")
    /// The ground of the main action, a switch that is on, the present on a timeline.
    package static let accent = Color(light: "#2f5bff", dark: "#eeeef0")
    /// Text on `accent`.
    package static let onAccent = Color(light: "#ffffff", dark: "#18191b")
    /// The row of the page one is on, on the window.
    package static let picked = Color(light: "#ffffff", dark: "#eeeef01c")
    /// What the person said.
    package static let said = Color(light: "#dfe7ff", dark: "#35363b")
    /// What waits on the person, or went wrong and needs them.
    package static let you = Color(light: "#c7330f", dark: "#ff7a5c")
    /// The ground under what waits on the person.
    package static let youGround = Color(light: "#ff5a2a17", dark: "#ff7a5c1f")
    /// Lines added and removed.
    package static let add = Color(light: "#067a47", dark: "#4fc98a")
    package static let del = Color(light: "#cc2238", dark: "#ff7f8c")

    package init(hex: String) {
        self.init(nsColor: NSColor(hex: hex))
    }

    /// A color with its own light and dark value, so text keeps its contrast in both appearances.
    package init(light: String, dark: String) {
        let (light, dark) = (NSColor(hex: light), NSColor(hex: dark))
        self.init(nsColor: NSColor(name: nil) { a in
            a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
        })
    }
}

extension NSColor {
    /// `#rgb`, `#rrggbb` or `#rrggbbaa`; anything else is a grey.
    package convenience init(hex: String) {
        var s = hex.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        if s.count == 3 { s = s.map { "\($0)\($0)" }.joined() }
        if s.count == 6 { s += "ff" }
        let v = (s.count == 8 ? UInt64(s, radix: 16) : nil) ?? 0x64748bff
        self.init(srgbRed: CGFloat((v >> 24) & 0xff) / 255, green: CGFloat((v >> 16) & 0xff) / 255,
                  blue: CGFloat((v >> 8) & 0xff) / 255, alpha: CGFloat(v & 0xff) / 255)
    }
}

/// The seven colors people come in, and the grey of an Agent itself. A digital employee's own color
/// (`Person.color`, any hex) is drawn as the nearest of them, so every face stands out in both
/// appearances; one never given a color gets its own by its id.
package enum Hue: Int, CaseIterable {
    case grey, blue, green, orange, violet, cyan, pink, yellow

    package var color: Color { Self.colors[rawValue] }

    private static let light = ["#56608a", "#1f6bff", "#06965a", "#e06a0c", "#7d3cf5", "#0594ab", "#dd3a82", "#a89400"]
    private static let dark = ["#b9bac1", "#6fa8ff", "#55cf92", "#f29b52", "#b795ff", "#4cc9da", "#f388b5", "#d0c455"]
    private static let colors = zip(light, dark).map { Color(light: $0, dark: $1) }

    /// The hex a digital employee is saved with when this color is picked for them.
    package var hex: String { Self.light[rawValue] }

    package static func of(_ p: Person) -> Hue {
        if p.agentKind != nil { return .grey }
        let c = NSColor(hex: p.color)
        // A grey, or no color at all: theirs by their id.
        guard !p.color.isEmpty, c.saturationComponent > 0.25 else { return allCases[1 + Int(seed(p.id) % 7)] }
        return allCases.dropFirst().min { apart($0, c.hueComponent) < apart($1, c.hueComponent) } ?? .blue
    }

    private static func apart(_ h: Hue, _ hue: CGFloat) -> CGFloat {
        let d = abs(NSColor(hex: h.hex).hueComponent - hue)
        return min(d, 1 - d)
    }

    /// FNV-1a: the same id gives the same face and color on every Mac and in every run.
    static func seed(_ text: String) -> UInt32 {
        text.utf8.reduce(2_166_136_261) { ($0 ^ UInt32($1)) &* 16_777_619 }
    }
}

/// The corner radii, small and few (docs/architecture/20261206-macos_ui_conventions.md#design_tokens).
/// Something drawn inside a rounded shape takes the outer radius less the gap between them
/// (`inside`), so the two curves stay concentric.
package enum Radius {
    /// A composer, a delivery, a sheet.
    package static let box: CGFloat = 14
    /// A pane, a popover, a card, a message.
    package static let pane: CGFloat = 12
    /// Fields, notes, code.
    package static let field: CGFloat = 8
    /// Buttons, rows, options.
    package static let control: CGFloat = 7
    /// A tag, a block of the timeline, inline code.
    package static let chip: CGFloat = 5

    /// The radius of a shape `gap` inside one of radius `outer`; never sharper than a chip's.
    package static func inside(_ outer: CGFloat, gap: CGFloat) -> CGFloat { max(outer - gap, chip) }
}

extension Font {
    /// A page's title.
    package static let display = ui(28, .semibold)
    /// A sheet's or a pane's title.
    package static let paneTitle = ui(19, .semibold)
    /// A delivery's or a document's title.
    package static let heading = ui(16, .semibold)
    /// A section's title.
    package static let section = ui(15, .semibold)
    /// The text of the interface, and what is read: an agent's reply, a goal.
    package static let text = ui(14)
    package static let strong = ui(14, .semibold)
    /// What stands beside the text: a second line, an option, a description.
    package static let note = ui(13)
    /// The smallest: a tag, a time at the end of a row.
    package static let fine = ui(12)
    /// Paths, branches, times, commands, code.
    package static let mono = mono(12.5)

    /// Funnel Sans, with the system's Chinese (PingFang) where it has no glyph.
    package static func ui(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        .custom(Typeface.sans, fixedSize: size).weight(weight)
    }

    package static func mono(_ size: CGFloat) -> Font { .custom(Typeface.mono, fixedSize: size) }
}

/// The two typefaces Janus carries, both under the SIL Open Font License (`Fonts/*-OFL.txt`).
package enum Typeface {
    static let sans = "Funnel Sans"
    static let mono = "Geist Mono"

    /// Makes the typefaces known to this process. Before the first window; again is harmless.
    package static func register() { _ = registered }

    private static let registered: Void = {
        for file in ["FunnelSans", "GeistMono"] {
            guard let url = DesignResources.folder("Fonts")?.appendingPathComponent("\(file).ttf") else { continue }
            CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        }
    }()

    /// The text font for AppKit's own views and layers. Chinese comes from the system's simplified
    /// face, named here: left to itself, a text view on a Mac set to English drew the comma of the
    /// traditional one, in the middle of its square.
    package static func ui(_ size: CGFloat) -> NSFont {
        let chinese = NSFontDescriptor(fontAttributes: [.name: "PingFangSC-Regular"])
        let own = NSFontDescriptor(fontAttributes: [.name: sans, .cascadeList: [chinese]])
        return NSFont(descriptor: own, size: size) ?? .systemFont(ofSize: size)
    }
}

/// The folders JanusDesign brings: in Janus.app's Resources (package.sh copies them there), or in
/// the package's resource bundle when run from source: an app bundle has none, and `Bundle.module`
/// would stop the app looking for it.
enum DesignResources {
    static func folder(_ name: String) -> URL? {
        let bundle = Bundle.main.bundleURL.pathExtension == "app" ? Bundle.main : Bundle.module
        return bundle.url(forResource: name, withExtension: nil)
    }
}

extension View {
    /// What everything Janus draws starts from, given to each window, sheet and popover: the text
    /// font and its three greys, the buttons, switches and fields; and lines enough for what they
    /// say, as a popover takes the one line of the bar it opens from.
    package func janusLook() -> some View {
        font(.text)
            .lineLimit(nil)
            .foregroundStyle(Color.ink, Color.dim, Color.faint)
            .buttonStyle(.fill)
            .toggleStyle(.janus)
            .tint(Color.accent)
    }
}
