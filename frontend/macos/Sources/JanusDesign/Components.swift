import AppKit
import JanusBase
import SwiftUI

/// `@State` is a macro in recent SDKs whose plugin ships only with Xcode; the property wrapper it
/// expands to builds everywhere (Command Line Tools included), so views use this name.
package typealias Local = SwiftUI.State

extension Tone {
    /// The interface has no colors but for what needs the person: a tone is a grey, louder while
    /// something goes on, or `you`.
    package var color: Color {
        switch self {
        case .gray, .green, .violet: .dim
        case .blue: .ink
        case .amber, .red: .you
        }
    }
}

/// A status or a short label: a status is a small dot and its words, a plain label (`.gray`) sits
/// on a quiet ground (`Tag`). What waits on the person is said in `you`.
package struct Pill: View {
    let text: String
    var tone: Tone = .gray
    package init(_ text: String, _ tone: Tone = .gray) { self.text = text; self.tone = tone }
    package var body: some View {
        if tone == .gray {
            Tag(text)
        } else {
            HStack(spacing: 5) {
                Dot(tone: tone)
                Text(text)
            }
            .font(.fine.monospacedDigit())
            .lineLimit(1)
            .foregroundStyle(tone.color)
            .fixedSize()
        }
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
                Text(text).font(.note)
            }
        }
    }

    private var mark: some View {
        Circle().fill(tone == .gray ? Color.line2 : tone.color).frame(width: 7, height: 7).accessibilityHidden(true)
    }
}

/// What a thing is, as a glyph on a tile of its tint (a group's source, a server's transport, the
/// shared context, a Loop); `neutral` keeps the tile grey so only the glyph carries the tint (the
/// kinds in the inbox).
package struct IconTile: View {
    let symbol: String
    var tint: Color = .dim
    var size: CGFloat = 28
    var neutral = false
    package init(symbol: String, tint: Color = .dim, size: CGFloat = 28, neutral: Bool = false) {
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
            .background((neutral ? Color.dim : tint).opacity(0.12), in: RoundedRectangle(cornerRadius: size * 0.25))
            .accessibilityHidden(true)
    }
}

/// The one card: a neutral surface, `Radius.pane` and one hairline round it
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
        let shape = RoundedRectangle(cornerRadius: Radius.pane)
        VStack(alignment: .leading, spacing: spacing) { content }
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            // One that needs the person says so with its ground.
            .background(tint == nil ? Color.up : .youGround)
            .clipShape(shape)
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
            Text(label).foregroundStyle(.secondary).font(.note).frame(width: 72, alignment: .leading)
            Text(value).font(mono ? .mono : .note).selectable()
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
        let color = tone == .gray ? Color.dim : tone.color
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .center, spacing: 10) {
                Text(text)
                    .font(.note)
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
        .background(Color.dim.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.control))
    }

    private var content: some View {
        Text(verbatim: text)
            .font(.mono(12))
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
            .overlay(RoundedRectangle(cornerRadius: cornerRadius).fill(Color.ink.opacity(on ? 0.05 : 0)).allowsHitTesting(false))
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
                    Text(L.text("\(title)怎么工作")).font(.strong)
                    ForEach(lines, id: \.self) { line in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text(verbatim: "·").foregroundStyle(.secondary)
                            Text(line).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                .font(.note)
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
        let shape = RoundedRectangle(cornerRadius: Radius.pane)
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "bell.fill").foregroundStyle(Color.ink).accessibilityHidden(true)
            Text(text).font(.note).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .frame(width: 320, alignment: .leading)
        .background(Color.pane, in: shape)
        .overlay(shape.strokeBorder(Color.line2))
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
            .background(over ? Color.ink.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: radius))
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
