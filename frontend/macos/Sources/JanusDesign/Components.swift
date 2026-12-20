import AppKit
import JanusBase
import SwiftUI

/// `@State` is a macro in recent SDKs whose plugin ships only with Xcode; the property wrapper it
/// expands to builds everywhere (Command Line Tools included), so views use this name.
package typealias Local = SwiftUI.State

extension Color {
    package init(hex: String) {
        var s = hex.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        if s.count == 3 { s = s.map { "\($0)\($0)" }.joined() }
        let v = UInt64(s, radix: 16) ?? 0x64748b
        self.init(red: Double((v >> 16) & 0xff) / 255, green: Double((v >> 8) & 0xff) / 255, blue: Double(v & 0xff) / 255)
    }

    /// A color with its own light and dark value, so text keeps its contrast in both appearances.
    init(light: String, dark: String) {
        self.init(nsColor: NSColor(name: nil) { a in
            let v = a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(Color(hex: v))
        })
    }

    // The Janus palette: cool slate surfaces in light, and in dark the neutral grays and soft
    // blue accent of Zed's One Dark; near-black (or near-white) for primary actions. Depth comes
    // from tone and hairlines, not from tinted panels and shadows
    // (docs/architecture/20261206-macos_ui_conventions.md#design_tokens).

    /// Signal blue: links, the current stage, "now", work in progress.
    package static let accent = Color(light: "#0757c2", dark: "#61afef")
    /// Primary actions: ink on the page, and the text on it.
    static let ink = Color(light: "#15181d", dark: "#e5e9f0")
    package static let onInk = Color(light: "#ffffff", dark: "#1e2227")
    /// The content area behind the cards.
    package static let page = Color(light: "#f3f5f8", dark: "#1e2227")
    package static let card = Color(light: "#ffffff", dark: "#282c34")
    package static let soft = Color(light: "#eef1f5", dark: "#1b1f24")
    package static let line = Color(light: "#e1e6ec", dark: "#3a3f4a")
    /// The sidebar: one step off the page, in the same family as the cards.
    package static let sidebar = Color(light: "#e9edf2", dark: "#21252b")
    /// Team memory's own mark (One Dark's cyan): apart from the shared context's blue and the
    /// Loops' violet, which sit on the same page.
    package static let memory = Color(light: "#0b7285", dark: "#56b6c2")
    /// WeChat's own green, on what came from or went to the person's WeChat.
    package static let wechat = Color(light: "#07a35a", dark: "#3ad37f")
    /// What an agent says along the way, under the reply that ends its turn (`NSColor.aside`).
    package static let aside = Color(nsColor: .aside)
}

extension NSColor {
    /// See `Color.aside`. In light it is the system's secondary label. In dark that one (white at
    /// 55%) stands on a card almost as bright as the reply, so it is One Dark's muted text, which
    /// keeps the contrast the secondary label has in light (about 4:1 on the card).
    static let aside = NSColor(name: nil) { a in
        a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? NSColor(Color(hex: "#838994")) : .secondaryLabelColor
    }
}

/// The corner radii, small and few (docs/architecture/20261206-macos_ui_conventions.md#design_tokens).
/// Something drawn inside a rounded shape takes the outer radius less the gap between them
/// (`inside`), so the two curves stay concentric.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#design_tokens
package enum Radius {
    /// What floats over a page: the settings panel, a toast, a problem card, the floating inspector.
    package static let panel: CGFloat = 12
    /// `Card`.
    package static let card: CGFloat = 10
    /// Fields, buttons, notes, code, a block or a highlighted row inside a card.
    package static let control: CGFloat = 6
    /// `.chip`, a tag, the smallest marks.
    package static let chip: CGFloat = 4

    /// The radius of a shape `gap` inside one of radius `outer`; never sharper than a chip's.
    static func inside(_ outer: CGFloat, gap: CGFloat) -> CGFloat { max(outer - gap, chip) }
}

extension Font {
    /// Page and section titles: the system serif (New York; Songti for Chinese), the one place
    /// the type has a voice. Everything else stays in the system sans.
    package static func display(_ style: Font.TextStyle) -> Font { .system(style, design: .serif).weight(.semibold) }
}

/// The primary action: ink-filled, so it is the darkest (or brightest) thing on the screen
/// without spending the accent color. Disabled, it falls back to a flat grey ground with grey
/// text, so it no longer looks like something to press.
package struct PrimaryButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.controlSize) private var size
    package func makeBody(configuration: Configuration) -> some View {
        let small = size == .small || size == .mini
        configuration.label
            .font(small ? .callout.weight(.medium) : .body.weight(.medium))
            .foregroundStyle(enabled ? Color.onInk : Color(nsColor: .tertiaryLabelColor))
            .padding(.horizontal, small ? 9 : 12).padding(.vertical, small ? 3 : 5)
            .background(enabled ? Color.ink.opacity(configuration.isPressed ? 0.78 : 1) : Color.secondary.opacity(0.12),
                        in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(RoundedRectangle(cornerRadius: Radius.control))
    }
}

extension ButtonStyle where Self == PrimaryButtonStyle {
    package static var primary: PrimaryButtonStyle { PrimaryButtonStyle() }
}

extension Tone {
    package var color: Color {
        switch self {
        case .gray: return Color(nsColor: .secondaryLabelColor)
        case .blue: return .accent
        case .green: return Color(light: "#087049", dark: "#98c379")
        case .amber: return Color(light: "#8a5800", dark: "#e5c07b")
        case .red: return Color(light: "#c0283f", dark: "#ef8089")
        case .violet: return Color(light: "#6a42d6", dark: "#c678dd")
        }
    }
}

/// A status or a short label. A status is a small dot in its tone and neutral text, with no
/// ground, so a screen of them reads as information, not as a field of colors; a plain label
/// (`.gray`) sits on a quiet neutral capsule.
package struct Pill: View {
    let text: String
    var tone: Tone = .gray
    package init(_ text: String, _ tone: Tone = .gray) { self.text = text; self.tone = tone }
    package var body: some View {
        HStack(spacing: 5) {
            if tone != .gray { Dot(tone: tone) }
            Text(text)
        }
        .font(.system(size: 11, weight: .medium).monospacedDigit())
        .lineLimit(1)
        .padding(.horizontal, tone == .gray ? 7 : 0).padding(.vertical, 2.5)
        .foregroundStyle(Color.primary.opacity(0.75))
        .background(tone == .gray ? Color.secondary.opacity(0.1) : .clear, in: Capsule())
        .fixedSize()
    }
}

/// How a thing stands, as a small dot in its tone (a quiet grey while idle), with the words beside
/// it when given; without them, the words are in the place it sits in or in its help.
package struct Dot: View {
    let tone: Tone
    var text = ""
    package init(tone: Tone, text: String = "") {
        self.tone = tone
        self.text = text
    }
    package var body: some View {
        if text.isEmpty {
            mark
        } else {
            HStack(spacing: 6) {
                mark
                Text(text).font(.callout)
            }
        }
    }

    private var mark: some View {
        Circle().fill(tone == .gray ? Color.secondary.opacity(0.5) : tone.color).frame(width: 6, height: 6).accessibilityHidden(true)
    }
}

/// What a thing is, as a glyph on a tile of its tint (a group's source, a server's transport, the
/// shared context, a Loop); `neutral` keeps the tile grey so only the glyph carries the tint (the
/// kinds in the inbox).
package struct IconTile: View {
    let symbol: String
    var tint: Color = .accent
    var size: CGFloat = 28
    var neutral = false
    package init(symbol: String, tint: Color = .accent, size: CGFloat = 28, neutral: Bool = false) {
        self.symbol = symbol
        self.tint = tint
        self.size = size
        self.neutral = neutral
    }

    package var body: some View {
        Image(systemName: symbol)
            .font(.system(size: size * 0.5, weight: .medium))
            .foregroundStyle(tint)
            .frame(width: size, height: size)
            .background((neutral ? Color.secondary : tint).opacity(0.12), in: RoundedRectangle(cornerRadius: size * 0.25))
            .accessibilityHidden(true)
    }
}

package struct Avatar: View {
    let initials: String
    let color: String
    var size: CGFloat = 22
    /// The digital employee shown: its own picture replaces the initials when it has one.
    var employee = ""
    /// A picture to show instead, such as one chosen in the editor and not saved yet.
    var picture: NSImage?
    package init(initials: String, color: String, size: CGFloat = 22, employee: String = "", picture: NSImage? = nil) {
        self.initials = initials
        self.color = color
        self.size = size
        self.employee = employee
        self.picture = picture
    }
    @Environment(\.avatarImage) private var avatarImage

    /// The slate an employee gets when it has no color of its own.
    package static let neutral: Set<String> = ["", "#64748b", "#94a3b8"]
    package static let slate = "#5b6675"
    /// The lead's tile when its employee has no color: the one colored member of a run.
    package static let lead = "#0b6bcb"

    /// The corner of a tile `size` across; a ring drawn round it uses the same.
    package static func radius(_ size: CGFloat) -> CGFloat { size * 0.3 }

    package var body: some View {
        if let picture = picture ?? (employee.isEmpty ? nil : avatarImage(employee)) {
            Image(nsImage: picture).resizable().interpolation(.high).scaledToFill()
                .frame(width: size, height: size)
                .clipShape(RoundedRectangle(cornerRadius: Self.radius(size)))
                .accessibilityHidden(true)
        } else {
            tile
        }
    }

    private var tile: some View {
        let base = Color(hex: Self.neutral.contains(color.lowercased()) ? Self.slate : color)
        // Two CJK characters crowd a small tile; one reads at a glance.
        let cjk = initials.unicodeScalars.first.map { $0.value >= 0x2E80 } ?? false
        let text = cjk && size < 34 ? String(initials.prefix(1)) : initials
        return Text(text)
            .font(.system(size: size * (text.count == 1 ? 0.5 : 0.4), weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(base, in: RoundedRectangle(cornerRadius: Self.radius(size)))
            .accessibilityHidden(true)
    }
}

/// The one card: a neutral surface, `Radius.card` and one hairline round it
/// (docs/architecture/20261206-macos_ui_conventions.md#design_tokens). Its parts stack `spacing` apart inside
/// `padding`; a list of rows that bring their own insets and dividers uses `padding: 0, spacing: 0`
/// (or `padding: 4` for rows that highlight on hover), and what is drawn inside is clipped to it.
package struct Card<Content: View>: View {
    var padding: CGFloat = 14
    var spacing: CGFloat = 10
    var tint: Color?
    @ViewBuilder var content: Content
    package init(padding: CGFloat = 14, spacing: CGFloat = 10, tint: Color? = nil, @ViewBuilder content: () -> Content) {
        self.padding = padding
        self.spacing = spacing
        self.tint = tint
        self.content = content()
    }
    package var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.card)
        VStack(alignment: .leading, spacing: spacing) { content }
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            // A card that needs attention says so with its outline only; its surface stays neutral.
            .background(Color.card)
            .clipShape(shape)
            .overlay(shape.strokeBorder(tint.map { $0.opacity(0.5) } ?? Color.line))
    }
}

/// Labelled values, one under another: the labels in a column of their own, the values to select.
package struct KV: View {
    let rows: [(String, String)]
    var mono = false
    package init(rows: [(String, String)], mono: Bool = false) {
        self.rows = rows
        self.mono = mono
    }
    package var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(rows.indices, id: \.self) { i in KVRow(label: rows[i].0, value: rows[i].1, mono: mono) }
        }
    }
}

/// One row of `KV`, for a list that puts something on each row (its own help). Read by VoiceOver as
/// 「label：value」.
package struct KVRow: View {
    let label: String
    let value: String
    var mono = false
    package init(label: String, value: String, mono: Bool = false) {
        self.label = label
        self.value = value
        self.mono = mono
    }
    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(label).foregroundStyle(.secondary).font(.callout).frame(width: 72, alignment: .leading)
            Text(value).font(mono ? .system(.callout, design: .monospaced) : .callout).selectable()
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(L.text("\(label)：\(value)"))
    }
}

/// A word to the person on a quiet ground of its tone: what happened, what to know. When it can be
/// acted on, the actions sit at the trailing end of its line (a banner: 「全部更新」, 「从中断处继续」),
/// and what there is to read before acting goes under it (`detail`).
package struct Note<Detail: View, Actions: View>: View {
    let text: String
    var tone: Tone = .gray
    @ViewBuilder var detail: Detail
    @ViewBuilder var actions: Actions
    package init(text: String, tone: Tone = .gray, @ViewBuilder detail: () -> Detail, @ViewBuilder actions: () -> Actions) {
        self.text = text
        self.tone = tone
        self.detail = detail()
        self.actions = actions()
    }

    package var body: some View {
        let color = tone == .gray ? Color.secondary : tone.color
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .center, spacing: 10) {
                Text(text)
                    .font(.callout)
                    .foregroundStyle(color)
                    .fixedSize(horizontal: false, vertical: true)
                if Actions.self != EmptyView.self {
                    Spacer(minLength: 8)
                    actions
                }
            }
            detail
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(color.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
    }
}

extension Note where Detail == EmptyView, Actions == EmptyView {
    package init(text: String, tone: Tone = .gray) {
        self.init(text: text, tone: tone, detail: { EmptyView() }, actions: { EmptyView() })
    }
}

extension Note where Detail == EmptyView {
    package init(text: String, tone: Tone = .gray, @ViewBuilder actions: () -> Actions) {
        self.init(text: text, tone: tone, detail: { EmptyView() }, actions: actions)
    }
}

/// Text to read as the machine wrote it (a command, its output, a log, an event's JSON): monospaced,
/// selectable, on a quiet ground, scrolling inside past `maxHeight` (`nil`: as tall as it is).
/// Markdown's code blocks and a running command's last lines are drawn by their own views.
package struct CodeBlock: View {
    let text: String
    var maxHeight: CGFloat? = 240
    package init(text: String, maxHeight: CGFloat? = 240) {
        self.text = text
        self.maxHeight = maxHeight
    }
    package var body: some View {
        Group {
            if let maxHeight {
                ScrollView { content }
                    .frame(maxHeight: maxHeight)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                content
            }
        }
        .background(Color.secondary.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
    }

    private var content: some View {
        Text(verbatim: text)
            .font(.system(size: 11.5, design: .monospaced))
            .selectable()
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(10)
    }
}

/// Pointer feedback for custom clickable surfaces (cards, rows, chips): a light tint while hovered.
struct Hoverable: ViewModifier {
    var cornerRadius: CGFloat = Radius.control
    @Local private var on = false
    func body(content: Content) -> some View {
        content
            .overlay(RoundedRectangle(cornerRadius: cornerRadius).fill(Color.primary.opacity(on ? 0.05 : 0)).allowsHitTesting(false))
            .onHover { on = $0 }
    }
}

extension View {
    package func hoverable(_ cornerRadius: CGFloat = Radius.control) -> some View { modifier(Hoverable(cornerRadius: cornerRadius)) }

    /// A short label inline with text (an event's number, a subtask's id, an evidence method, a file
    /// name): on a ground of its tint, in that tint unless `text` says otherwise. The label keeps
    /// its own font; the shape and the strength of the tint are the same everywhere.
    package func chip(_ tint: Color = .secondary, text: Color? = nil) -> some View {
        padding(.horizontal, 5).padding(.vertical, 1)
            .foregroundStyle(text ?? tint)
            .background(tint.opacity(0.1), in: RoundedRectangle(cornerRadius: Radius.chip))
    }

    /// Text the person can select, once the pointer has come over it. Selectable text lays out
    /// about three times slower than plain text (a long reply: 37 ms against 12), and a run page
    /// is mostly text: drawn plain, it opens in a fraction of the time, and the first time the
    /// pointer reaches it, it turns selectable for good.
    package func selectable() -> some View { modifier(Selectable()) }
}

/// See `View.selectable()`.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#constraints
private struct Selectable: ViewModifier {
    @Local private var on = false

    func body(content: Content) -> some View {
        Group {
            if on { content.textSelection(.enabled) } else { content }
        }
        .onHover { inside in if inside && !on { on = true } }
    }
}

/// A small action beside a heading or an item (add, edit, remove): a glyph, not a word, in grey,
/// so the accent stays with the one action that matters on the page. What it does is its hover
/// help and its VoiceOver label, so the page shows a button and not a link.
package struct IconButton: View {
    let symbol: String
    let label: String
    var size: CGFloat = 13
    var color: Color = .secondary
    var help: String?
    let action: () -> Void
    package init(symbol: String, label: String, size: CGFloat = 13, color: Color = .secondary, help: String? = nil, action: @escaping () -> Void) {
        self.symbol = symbol
        self.label = label
        self.size = size
        self.color = color
        self.help = help
        self.action = action
    }

    package var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: size, weight: .medium))
                .frame(width: size + 11, height: size + 11)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(color)
        .hoverable(Radius.control)
        .help(help ?? label)
        .accessibilityLabel(label)
    }
}

/// A 「?」 beside a card's title: how that part works, shown only when asked for, so the card
/// itself holds only its content.
package struct HowItWorks: View {
    let title: String
    let lines: [String]
    package init(title: String, lines: [String]) {
        self.title = title
        self.lines = lines
    }
    @Local private var shown = false

    package var body: some View {
        IconButton(symbol: "questionmark.circle", label: L.text("\(title)怎么工作"), size: 12) { shown.toggle() }
            .popover(isPresented: $shown, width: Popover.width) {
                VStack(alignment: .leading, spacing: 8) {
                    Text(L.text("\(title)怎么工作")).font(.headline)
                    ForEach(lines, id: \.self) { line in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text(verbatim: "·").foregroundStyle(.secondary)
                            Text(line).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                .font(.callout)
            }
    }
}

/// A transient notice at the top right of the window, shaped like the system's notifications: a
/// card of the system material, so it reads in both appearances, and VoiceOver announces it. A
/// click puts it away.
package struct Toast: View {
    let text: String
    let dismiss: () -> Void
    package init(text: String, dismiss: @escaping () -> Void) {
        self.text = text
        self.dismiss = dismiss
    }
    package var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.panel)
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "bell.fill").foregroundStyle(Color.accent).accessibilityHidden(true)
            Text(text).font(.callout).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .frame(width: 320, alignment: .leading)
        .background(.regularMaterial, in: shape)
        .overlay(shape.strokeBorder(Color.line))
        .shadow(color: .black.opacity(0.12), radius: 8, y: 2)
        .contentShape(shape)
        .onTapGesture(perform: dismiss)
            .accessibilityAddTraits(.isStaticText)
            .onAppear { AccessibilityNotification.Announcement(text).post() }
            .onChange(of: text) { AccessibilityNotification.Announcement(text).post() }
    }
}

/// A light rounded ground while the pointer is over it, for a menu drawn as plain text.
struct HoverGround: ViewModifier {
    var radius: CGFloat = Radius.control
    @Local private var over = false

    func body(content: Content) -> some View {
        content
            .background(over ? Color.primary.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: radius))
            .contentShape(RoundedRectangle(cornerRadius: radius))
            .onHover { over = $0 }
    }
}

extension View {
    package func hoverGround(_ radius: CGFloat = Radius.control) -> some View { modifier(HoverGround(radius: radius)) }
}

private struct AvatarImageKey: EnvironmentKey {
    static let defaultValue: @MainActor (String) -> NSImage? = { _ in nil }
}

private struct CopyKey: EnvironmentKey {
    static let defaultValue: @MainActor (String) -> Void = { copyText($0) }
}

private struct RevealKey: EnvironmentKey {
    static let defaultValue: @MainActor (URL) -> Void = { _ in }
}

private struct OpenWithAppKey: EnvironmentKey {
    static let defaultValue: @MainActor (URL, String) -> Void = { _, _ in }
}

extension EnvironmentValues {
    /// Shows a file or folder selected in Finder, as every 「在 Finder 中显示」 does: the app's
    /// effects, given by each window's root (`SystemEffects.reveal`).
    package var reveal: @MainActor (URL) -> Void {
        get { self[RevealKey.self] }
        set { self[RevealKey.self] = newValue }
    }

    /// Opens a file in the app with the bundle id given (a picture in Preview): the app's effects,
    /// given by each window's root (`SystemEffects.open(_:withApp:)`).
    package var openWithApp: @MainActor (URL, String) -> Void {
        get { self[OpenWithAppKey.self] }
        set { self[OpenWithAppKey.self] = newValue }
    }

    /// Puts text on the clipboard, as every 「复制」 button does: the app's effects, given by each
    /// window's root (`SystemEffects.copy`), so a test driving the app leaves the person's clipboard alone.
    package var copy: @MainActor (String) -> Void {
        get { self[CopyKey.self] }
        set { self[CopyKey.self] = newValue }
    }

    /// An employee's own picture by its id, as `Avatar` shows it; given by each window's root
    /// (`AvatarImages`). Without it, avatars show initials.
    package var avatarImage: @MainActor (String) -> NSImage? {
        get { self[AvatarImageKey.self] }
        set { self[AvatarImageKey.self] = newValue }
    }
}
