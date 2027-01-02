import AppKit
import CoreText
import JanusBase
import SwiftUI

// The look of Janus, light and dark. Both are quiet: greys, and color for people, a digital
// employee's face, their row of the timeline, the dots of who is at work. Light is warm paper with
// soft dark grey on it, never black on white, and one calm blue (`accent`) for what to press; dark
// draws the same in `ink`. In both, what waits on the person (`you`) and a diff (`add`, `del`) have a
// color of their own.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#design_tokens
extension Color {
    /// The window behind the panes: the sidebar, the bar over a page.
    package static let base = Color(light: "#f3f1ea", dark: "#18191b")
    /// A page's own surface, on the base.
    package static let pane = Color(light: "#fbfaf7", dark: "#212225")
    /// What stands on a pane: a composer, a card, a field.
    package static let up = Color(light: "#ffffff", dark: "#2a2b2f")
    /// What stands on `up`, and what is picked: a button, a tag, the chosen segment, code.
    package static let up2 = Color(light: "#ece9e0", dark: "#35363b")
    /// A hairline.
    package static let line = Color(light: "#35332e1a", dark: "#ffffff14")
    /// A line that has to be seen: round a composer, a field, a floating panel.
    package static let line2 = Color(light: "#35332e2e", dark: "#ffffff26")
    /// The line round the composer being typed in.
    package static let lineOn = Color(light: "#35332e66", dark: "#ffffff26")
    /// Text.
    package static let ink = Color(light: "#35332e", dark: "#eeeef0")
    /// Text beside the main text.
    package static let dim = Color(light: "#625f57", dark: "#a9aab1")
    /// Text that is there when looked for: times, hints, placeholders. On the window, a pane and what
    /// stands on it; the darker grounds (`up2`, `picked`, `said`, a changed line) take `faint(on:)`.
    package static let faint = Color(light: "#706c63", dark: "#8b8c94")
    /// The same in a row that may be lit: on the ground of the picked one, `faint` is too weak to read.
    package static func faint(on lit: Bool) -> Color { lit ? dim : faint }
    /// The ground of the main action, a switch that is on, the present on a timeline.
    package static let accent = Color(light: "#356eb6", dark: "#eeeef0")
    /// Text on `accent`.
    package static let onAccent = Color(light: "#ffffff", dark: "#18191b")
    /// The row of the page one is on, on the window.
    package static let picked = Color(light: "#e5e1d6", dark: "#eeeef01c")
    /// What the person said.
    package static let said = Color(light: "#eeebe2", dark: "#35363b")
    /// What waits on the person, or went wrong and needs them.
    package static let you = Color(light: "#b5472c", dark: "#ff7a5c")
    /// The ground under what waits on the person.
    package static let youGround = Color(light: "#c8502a14", dark: "#ff7a5c1f")
    /// Lines added and removed.
    package static let add = Color(light: "#38794f", dark: "#4fc98a")
    package static let del = Color(light: "#b0414b", dark: "#ff7f8c")
    /// Code (`CodeColors`): each reads on a code block's ground and on that of a changed line.
    static let codeKeyword = Color(light: "#8a4fa3", dark: "#c9a0e6")
    static let codeString = Color(light: "#356b4b", dark: "#8fd0a5")
    static let codeConstant = Color(light: "#8f4f1d", dark: "#e5ae7c")
    static let codeName = Color(light: "#2f62a3", dark: "#8fb8ec")
    static let codeComment = Color(light: "#625f57", dark: "#a9aab1")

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

extension Hue {
    /// How it looks, light and dark: each stands out on the page in both.
    package var color: Color { Self.colors[self] ?? .faint }

    private static let colors: [Hue: Color] = [
        .grey: Color(light: "#77736a", dark: "#b9bac1"),
        .blue: Color(light: "#4e78cc", dark: "#6fa8ff"),
        .green: Color(light: "#3e9470", dark: "#55cf92"),
        .orange: Color(light: "#d18243", dark: "#f29b52"),
        .violet: Color(light: "#8967c7", dark: "#b795ff"),
        .cyan: Color(light: "#3c919e", dark: "#4cc9da"),
        .pink: Color(light: "#c76792", dark: "#f388b5"),
        .yellow: Color(light: "#9e9133", dark: "#d0c455"),
    ]
}

/// The corner radii, small and few. Something drawn inside a rounded shape takes the outer radius
/// less the gap between them (`inside`), so the two curves stay concentric.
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
    /// What a draft or a document is headed with.
    package static let heading = ui(17, .semibold)
    /// A section's title.
    package static let section = ui(15, .semibold)
    /// The text of the interface, and what is read: an agent's reply, a goal.
    package static let text = ui(14)
    package static let strong = ui(14, .semibold)
    /// What stands beside the text: a second line, an option, a description.
    package static let note = ui(13)
    /// The smallest: a tag, a time at the end of a row.
    package static let fine = ui(12)
    /// The one large number of a page.
    package static let figure = ui(34, .semibold)
    /// Paths, branches, times, commands, code.
    package static let mono = mono(12.5)
    /// The same beside `fine`: a time at the end of a row, a line's number.
    package static let monoFine = mono(11.5)

    /// Funnel Sans, with the system's Chinese (PingFang) where it has no glyph. Kept to this file,
    /// as is `mono(_:)`: a page picks a step above and does not write a size.
    fileprivate static func ui(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        Typeface.register()
        return .custom(Typeface.sans, fixedSize: size).weight(weight)
    }

    fileprivate static func mono(_ size: CGFloat) -> Font {
        Typeface.register()
        return .custom(Typeface.mono, fixedSize: size)
    }

    /// A symbol, at one of its own sizes.
    package static func icon(_ size: IconSize, _ weight: Font.Weight = .regular) -> Font { .system(size: size.rawValue, weight: weight) }
    /// A symbol that fills a box as a logo beside it does.
    package static func icon(filling box: CGFloat) -> Font { .system(size: box * 0.88) }
    /// The letter in the place of a logo.
    package static func letter(filling box: CGFloat) -> Font { .system(size: box * 0.7, weight: .semibold) }
}

/// The sizes of symbols. Apart from the steps of text: a symbol of a text's size looks larger than it.
package enum IconSize: CGFloat {
    /// A chevron or a check inside a control.
    case mini = 9
    /// Beside a line of text, and the small buttons of a row.
    case small = 11
    /// A button of its own, the mark of a row.
    case regular = 13
    /// The places of the sidebar, the send button.
    case large = 14
}

/// The fonts of Markdown, a step each: the text, its bold words, and the code inside it, a little smaller, as the
/// monospaced face looks larger at the same size.
struct ReadingFont: Hashable {
    let font: Font
    let strong: Font
    let code: Font

    private init(_ size: CGFloat, _ weight: NSFont.Weight) {
        font = Typeface.simplified(Typeface.sans, size, weight)
        strong = weight == .regular ? Typeface.simplified(Typeface.sans, size, .bold) : font
        code = Typeface.simplified(Typeface.mono, size - 1.5, weight)
    }

    static let text = ReadingFont(14, .regular)
    /// A document's own title; what is said in a conversation starts at the next one.
    static let title = ReadingFont(22, .semibold)
    static let first = ReadingFont(17, .semibold)
    static let second = ReadingFont(15, .semibold)
    /// The size of the text, told from it by its weight.
    static let third = ReadingFont(14, .semibold)
}

/// The measures of text that is read rather than glanced at: a reply, a brief, a document. For
/// Chinese, whose characters fill their squares: more between the lines than Latin text asks for.
package enum Reading {
    /// The longest line, some 45 Chinese characters. Tables, code and pictures may be wider.
    package static let measure: CGFloat = 640
    /// Added to the line's own height, about 18 at the text's size: 22 from line to line.
    package static let lineSpacing: CGFloat = 4
    /// Between two blocks.
    static let block: CGFloat = 10
    /// Between the items of a list, and the blocks of one item.
    static let item: CGFloat = 6
    /// A heading stands away from what it follows, and close to what it heads.
    static let overHeading: CGFloat = 20
    static let underHeading: CGFloat = 6
}

extension View {
    /// Words of the reading size that are not Markdown (a delivery's conclusion), on the same lines
    /// as the Markdown beside them.
    package func readingLines() -> some View {
        lineSpacing(Reading.lineSpacing).fixedSize(horizontal: false, vertical: true).frame(maxWidth: Reading.measure, alignment: .leading)
    }
}

/// The two typefaces Janus carries, both under the SIL Open Font License (`Fonts/*-OFL.txt`).
package enum Typeface {
    static let sans = "Funnel Sans"
    static let mono = "Geist Mono"

    /// Makes the typefaces known to this process. Called where each font is made: one used before is the system's, whose
    /// lines are lower, until SwiftUI looks for it again, and what is drawn with it grows then.
    fileprivate static func register() { _ = registered }

    private static let registered: Void = {
        for file in ["FunnelSans", "GeistMono"] {
            guard let url = DesignResources.folder("Fonts")?.appendingPathComponent("\(file).ttf") else { continue }
            CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        }
    }()

    /// `Font.text`, `Font.note` and `Font.mono` for AppKit's own views and layers.
    package static let text = ui(14)
    package static let note = ui(13)
    /// `Font.mono`.
    package static let code = made(mono, 12.5)

    private static func ui(_ size: CGFloat) -> NSFont { made(sans, size) }

    /// Chinese comes from the system's simplified
    /// face, named here: left to itself, a text view on a Mac set to English drew the comma of the
    /// traditional one, in the middle of its square.
    private static func made(_ name: String, _ size: CGFloat) -> NSFont {
        register()
        let chinese = NSFontDescriptor(fontAttributes: [.name: "PingFangSC-Regular"])
        let own = NSFontDescriptor(fontAttributes: [.name: name, .cascadeList: [chinese]])
        return NSFont(descriptor: own, size: size) ?? .systemFont(ofSize: size)
    }

    /// A font for text marked as simplified Chinese (`View.simplified`), with the faces the system turns to in that language
    /// written down in it. Without them, SwiftUI has the system look for those faces again for every piece of text: seven
    /// times what the rest of laying it out takes.
    static func simplified(_ name: String, _ size: CGFloat, _ weight: NSFont.Weight) -> Font {
        register()
        let own = NSFontDescriptor(fontAttributes: [.family: name, .traits: [NSFontDescriptor.TraitKey.weight: weight.rawValue]])
        guard let font = NSFont(descriptor: own, size: size), let others = CTFontCopyDefaultCascadeListForLanguages(font, ["zh-Hans"] as CFArray),
              let whole = NSFont(descriptor: font.fontDescriptor.addingAttributes([.cascadeList: others]), size: size) else { return .custom(name, fixedSize: size) }
        return Font(whole as CTFont)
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
    /// say, as a popover takes the one line of the bar it opens from. The pointer is tracked here for all of it.
    package func janusLook() -> some View {
        font(.text)
            .lineLimit(nil)
            .foregroundStyle(Color.ink, Color.dim, Color.faint)
            .buttonStyle(.fill)
            .toggleStyle(.janus)
            .tint(Color.accent)
            .hearsPointer()
    }
}
