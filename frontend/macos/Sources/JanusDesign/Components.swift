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

/// The one card: a neutral surface, `Radius.pane` and one hairline round it. Its parts stack
/// `spacing` apart inside `padding`; a list of rows that bring their own insets and dividers uses
/// `padding: 0, spacing: 0` (or `padding: 4` for rows that highlight on hover), and what is drawn
/// inside is clipped to it.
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
            .font(.mono)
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
            .onPointer { on = $0 }
    }
}

extension View {
    package func hoverable(_ cornerRadius: CGFloat = Radius.control) -> some View { modifier(Hoverable(cornerRadius: cornerRadius)) }

    /// Text the person can select, once the pointer has come over it. Selectable text lays out
    /// about three times slower than plain text (a long reply: 37 ms against 12), and a run page
    /// is mostly text: drawn plain, it opens in a fraction of the time, and the first time the
    /// pointer reaches it, it turns selectable for good. Turning replaces the view it is on, so it
    /// goes on text that keeps no state of its own: anything open or typed inside would be lost.
    package func selectable() -> some View { modifier(Selectable()) }
}

/// See `View.selectable()`.
private struct Selectable: ViewModifier {
    @Local private var on = false

    func body(content: Content) -> some View {
        Group {
            if on { content.textSelection(.enabled) } else { content }
        }
        .onPointer { inside in if inside && !on { on = true } }
    }
}

/// A small action beside a heading or an item (add, edit, remove): a glyph, not a word, in grey,
/// so the accent stays with the one action that matters on the page. What it does is its hover
/// help and its VoiceOver label, so the page shows a button and not a link.
package struct IconButton: View {
    let symbol: String
    let label: String
    var size: IconSize = .regular
    var color: Color = .secondary
    var help: String?
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled
    package init(symbol: String, label: String, size: IconSize = .regular, color: Color = .secondary, help: String? = nil, action: @escaping () -> Void) {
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
                .font(.icon(size, .medium))
                .frame(width: size.rawValue + 11, height: size.rawValue + 11)
                .contentShape(Rectangle())
        }
        .buttonStyle(.bare)
        .foregroundStyle(enabled ? color : .faint)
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
        IconButton(symbol: "questionmark.circle", label: L.text("\(title)怎么工作"), size: .regular) { shown.toggle() }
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
/// card of the system material, so it reads in both appearances, and VoiceOver announces it. It goes
/// by itself; its ×, or a click anywhere on it, puts it away sooner. 「撤销」 is on it where what it says
/// was done can be taken back.
struct Toast: View {
    let text: String
    let store: any ProblemHost
    @Local private var undoId = UUID()

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.pane)
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "bell.fill").foregroundStyle(Color.ink).accessibilityHidden(true)
            Text(text).font(.note).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isStaticText)
            Spacer(minLength: 0)
            if store.toastUndoes {
                Button(L.text("撤销"), action: undo).buttonStyle(.textLink).font(.note)
                    .probedButton(L.text("撤销"), id: undoId, action: undo)
            }
            CloseNotice(action: store.hideToast).padding(.vertical, -4).padding(.trailing, -6)
        }
        .padding(.horizontal, 14).padding(.vertical, 12)
        .frame(width: 320, alignment: .leading)
        .background(Color.pane, in: shape)
        .overlay(shape.strokeBorder(Color.line2))
        .shadow(color: .black.opacity(0.12), radius: 8, y: 2)
        .contentShape(shape)
        .overOthers()
        .onTapGesture(perform: store.hideToast)
        .onAppear(perform: announce)
        .onChange(of: text, announce)
    }

    private func undo() { Task { await store.undoToast() } }

    /// The notice is gone before VoiceOver gets to its button, so the key that does the same is said.
    private func announce() {
        AccessibilityNotification.Announcement(store.toastUndoes ? L.text("\(text)，按 ⌘Z 撤销") : text).post()
    }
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
    /// (`AvatarImages`). Without it, avatars are silhouettes.
    package var avatarImage: @MainActor (String) -> NSImage? {
        get { self[AvatarImageKey.self] }
        set { self[AvatarImageKey.self] = newValue }
    }
}

/// How far something is, as a bar as wide as there is room for.
package struct ProgressBar: View {
    let value: Double
    let label: String
    let height: CGFloat
    package init(_ value: Double, label: String, height: CGFloat = 6) {
        self.value = value
        self.label = label
        self.height = height
    }

    package var body: some View {
        Capsule().fill(Color.up2)
            .overlay(alignment: .leading) {
                GeometryReader { g in Capsule().fill(Color.accent).frame(width: max(g.size.width * min(max(value, 0), 1), value > 0 ? height : 0)) }
            }
            .frame(height: height)
            .accessibilityRepresentation { ProgressView(value: min(max(value, 0), 1)) { Text(label) } }
    }
}
