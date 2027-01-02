import AppKit
import JanusBase
import SwiftUI

/// How strong the words and marks of a thing that cannot be pressed now are, over its ground: quieter
/// than one that can, and still at least 3:1 against what is under them, in both looks. Fading a
/// whole button takes its words and its ground towards each other instead, until neither is seen.
/// The system's `.plain` fades what it disables by more than half; a button here is `.bare`.
private let offStrength = 0.78

/// A button that is only what its label draws. Under keyboard navigation the ring round it has corners of `radius`,
/// those of the ground it is lit on.
package struct BareStyle: ButtonStyle {
    let radius: CGFloat
    @Environment(\.isEnabled) private var enabled

    package func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(!enabled || configuration.isPressed ? offStrength : 1).focusRing(radius)
    }
}

extension ButtonStyle where Self == BareStyle {
    package static var bare: BareStyle { BareStyle(radius: Radius.control) }
    package static func bare(_ radius: CGFloat) -> BareStyle { BareStyle(radius: radius) }
}

extension View {
    /// Rounds the ring of the button this is the label of, which is square otherwise. It counts inside the button
    /// alone, and last: what is laid over it after has a shape of its own.
    package func focusRing(_ radius: CGFloat = Radius.control) -> some View { contentShape(.focusEffect, RoundedRectangle(cornerRadius: radius)) }
}

/// Every button with a ground: `fill`, the one a page's actions use; `line` for the quieter ones
/// beside it; `primary` for the one thing the place is for. `.controlSize(.small)` in a row.
package struct FilledButtonStyle: ButtonStyle {
    package enum Look { case fill, line, primary }
    let look: Look
    @Environment(\.isEnabled) private var enabled
    @Environment(\.controlSize) private var size

    package func makeBody(configuration: Configuration) -> some View {
        let small = size == .small || size == .mini
        let shape = RoundedRectangle(cornerRadius: Radius.control)
        configuration.label
            .font(small ? .note.weight(.medium) : .text.weight(.medium))
            .lineLimit(1)
            .foregroundStyle(words(configuration.role))
            .padding(.horizontal, small ? 9 : 12)
            .frame(minHeight: small ? 24 : 30)
            .background(ground, in: shape)
            .overlay { if look == .line { shape.strokeBorder(Color.line2) } }
            .hoverable(Radius.control)
            .opacity(configuration.isPressed ? 0.75 : 1)
            .contentShape(shape)
    }

    private func words(_ role: ButtonRole?) -> Color {
        if !enabled { return .faint }
        if look == .primary { return .onAccent }
        return role == .destructive ? .del : .ink
    }

    private var ground: Color {
        switch look {
        case .fill: enabled ? .up2 : .up2.opacity(0.5)
        case .line: .clear
        case .primary: enabled ? .accent : .up2
        }
    }
}

extension ButtonStyle where Self == FilledButtonStyle {
    package static var fill: FilledButtonStyle { FilledButtonStyle(look: .fill) }
    package static var line: FilledButtonStyle { FilledButtonStyle(look: .line) }
    package static var primary: FilledButtonStyle { FilledButtonStyle(look: .primary) }
}

/// An action written into the text around it: its words underlined, the line darker under the pointer.
package struct TextLinkStyle: ButtonStyle {
    @Local private var over = false
    @Environment(\.isEnabled) private var enabled

    package func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .underline(true, color: over ? Color.dim : Color.line2)
            .opacity(!enabled ? offStrength : configuration.isPressed ? 0.6 : 1)
            .contentShape(Rectangle())
            .onPointer { over = $0 }
            .focusRing(Radius.chip)
    }
}

extension ButtonStyle where Self == TextLinkStyle {
    package static var textLink: TextLinkStyle { TextLinkStyle() }
}

/// An option of a composer or a bar: grey words with a picture, lit under the pointer.
package struct OptionStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    package func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .labelStyle(OptionLabel())
            .optionShape()
            .opacity(!enabled ? offStrength : configuration.isPressed ? 0.6 : 1)
            .focusRing()
    }
}

private struct OptionLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 5) {
            configuration.icon.font(.icon(.small)).frame(width: 14)
            configuration.title
        }
    }
}

/// A button that opens a list to pick from, drawn as a form's field: what is chosen, and the sign
/// that a list opens under it.
package struct FieldChoiceStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    package init() {}

    package func makeBody(configuration: Configuration) -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.field)
        HStack(spacing: 8) {
            configuration.label.lineLimit(1)
            Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).foregroundStyle(Color.faint)
        }
        .padding(.horizontal, 11).frame(minHeight: 34)
        .background(configuration.isPressed ? Color.up2 : .up, in: shape)
        .overlay(shape.strokeBorder(Color.line2))
        .contentShape(shape)
        .opacity(enabled ? 1 : offStrength)
    }
}

extension ButtonStyle where Self == FieldChoiceStyle {
    package static var fieldChoice: FieldChoiceStyle { FieldChoiceStyle() }
}

extension ButtonStyle where Self == OptionStyle {
    package static var option: OptionStyle { OptionStyle() }
}

extension View {
    fileprivate func optionShape() -> some View {
        font(.note)
            .lineLimit(1)
            .foregroundStyle(Color.dim)
            .padding(.horizontal, 8)
            .frame(minHeight: 26)
            .contentShape(RoundedRectangle(cornerRadius: Radius.control))
            .hoverable(Radius.control)
    }
}

/// What is chosen of an option, with the list it is chosen from: a model, a level, a permission mode.
package struct OptionMenu<Items: View>: View {
    let title: String
    var symbol: String?
    /// How wide what is chosen gets before its middle is left out.
    var widest: CGFloat
    var help: String
    @ViewBuilder var items: Items
    package init(_ title: String, symbol: String? = nil, widest: CGFloat = .infinity, help: String = "", @ViewBuilder items: () -> Items) {
        self.title = title
        self.symbol = symbol
        self.widest = widest
        self.help = help
        self.items = items()
    }

    package var body: some View {
        Menu { items } label: {
            HStack(spacing: 5) {
                if let symbol { Image(systemName: symbol).font(.icon(.small)).frame(width: 14) }
                Text(title).truncationMode(.middle).frame(maxWidth: widest)
                Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).opacity(0.8)
            }
            .optionShape()
        }
        .menuStyle(.button).buttonStyle(.bare).menuIndicator(.hidden).fixedSize()
        .help(help)
    }
}

/// On or off, as a row's trailing control: the row says what it is, so the switch's own label is
/// only for VoiceOver.
package struct JanusToggleStyle: ToggleStyle {
    @Environment(\.isEnabled) private var enabled

    package func makeBody(configuration: Configuration) -> some View {
        // One that cannot be changed is grey where it would be the accent, and has no ground when off.
        Capsule().fill(configuration.isOn ? (enabled ? Color.accent : .faint.opacity(offStrength)) : enabled ? .up2 : .clear)
            .overlay { Capsule().strokeBorder(configuration.isOn ? .clear : Color.line2) }
            .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                Circle().fill(configuration.isOn ? Color.onAccent : enabled ? .faint : .faint.opacity(offStrength)).padding(3)
            }
            .frame(width: 36, height: 21)
            .animation(Motion.quick, value: configuration.isOn)
        .contentShape(Rectangle())
        .contentShape(.focusEffect, Capsule())
        .onTapGesture { if enabled { configuration.isOn.toggle() } }
        // As the system's own switch: reached with Tab under keyboard navigation alone. Focusable outright, it would
        // be picked as soon as a popover opened.
        .focusable(interactions: .activate)
        .onKeyPress(.space) { configuration.isOn.toggle(); return .handled }
        .accessibilityRepresentation { Toggle(isOn: configuration.$isOn) { configuration.label }.toggleStyle(.switch) }
    }
}

extension ToggleStyle where Self == JanusToggleStyle {
    package static var janus: JanusToggleStyle { JanusToggleStyle() }
}

/// How one of a few stands, before its words: a dot, and what it means for who does not see it.
package struct SegmentMark {
    let tone: Tone
    let label: String
    package init(_ tone: Tone, _ label: String) {
        self.tone = tone
        self.label = label
    }
}

/// One of a few, side by side: the parts of a page, the ways a thing can be. The chosen one stands
/// on its own ground.
package struct Segmented<T: Hashable>: View {
    let items: [T]
    @Binding var selection: T
    let label: String
    let title: (T) -> String
    let mark: (T) -> SegmentMark?
    package init(_ items: [T], selection: Binding<T>, label: String, mark: @escaping (T) -> SegmentMark? = { _ in nil }, title: @escaping (T) -> String) {
        self.items = items
        _selection = selection
        self.label = label
        self.mark = mark
        self.title = title
    }

    package var body: some View {
        HStack(spacing: 0) {
            ForEach(items, id: \.self) { item in
                Segment(title: title(item), mark: mark(item), on: item == selection) { selection = item }
            }
        }
        .padding(2)
        .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
        .fixedSize()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }
}

private struct Segment: View {
    let title: String
    let mark: SegmentMark?
    let on: Bool
    let pick: () -> Void
    @Local private var id = UUID()

    var body: some View {
        Button(action: pick) {
            HStack(spacing: 7) {
                if let mark { Circle().fill(mark.tone.color).frame(width: 7, height: 7) }
                Text(title)
                    .font(on ? .text.weight(.medium) : .text)
                    .foregroundStyle(on ? Color.ink : .dim)
            }
                .padding(.horizontal, 12).frame(minHeight: 28)
                .background(on ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.inside(Radius.field, gap: 2)))
                .contentShape(Rectangle())
        }
        .buttonStyle(.bare(Radius.inside(Radius.field, gap: 2)))
        .accessibilityLabel(title)
        .accessibilityValue(mark?.label ?? "")
        .accessibilityAddTraits(on ? .isSelected : [])
        .probedButton(title, id: id, action: pick)
    }
}

extension View {
    /// A one-line text field on its own ground, with a line round it.
    package func field(invalid: Bool = false) -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.field)
        return textFieldStyle(.plain)
            .padding(.horizontal, 11).frame(minHeight: 34)
            .background(Color.up, in: shape)
            .overlay(shape.strokeBorder(invalid ? Color.del : .line2))
    }
}

/// How many of someone work at once: a minus, the number, a plus.
package struct CloneStepper: View {
    @Binding var count: Int
    let most: Int
    let name: String
    package init(count: Binding<Int>, most: Int, name: String) {
        _count = count
        self.most = most
        self.name = name
    }

    package var body: some View {
        HStack(spacing: 2) {
            button("−", L.text("\(name)减一个分身")) { count -= 1 }.disabled(count < 2)
            Text(verbatim: "×\(count)").font(.mono).foregroundStyle(Color.dim)
            button("+", L.text("\(name)加一个分身")) { count += 1 }.disabled(count >= most)
        }
        .help(L.text("同时开几个"))
        .accessibilityElement(children: .contain)
    }

    private func button(_ sign: String, _ label: String, _ act: @escaping () -> Void) -> some View {
        Button(action: act) {
            Text(verbatim: sign).font(.note).foregroundStyle(Color.dim).frame(width: 24, height: 24).contentShape(Rectangle())
        }
        .buttonStyle(.bare(Radius.chip)).hoverable(Radius.chip).accessibilityLabel(label)
    }
}

/// The send button of a composer: an arrow on the accent, and a spinner in its place while it goes.
/// With nothing to send the arrow is grey on a quiet ground: seen at a glance, and not to be pressed.
package struct SendButton: View {
    let label: String
    let enabled: Bool
    let busy: Bool
    let action: () -> Void
    package init(label: String, enabled: Bool, busy: Bool = false, action: @escaping () -> Void) {
        self.label = label
        self.enabled = enabled
        self.busy = busy
        self.action = action
    }

    package var body: some View {
        let live = enabled || busy
        Button(action: action) {
            Group {
                // The system's spinner is half clear, and is lost on the accent.
                if busy {
                    Image(systemName: "progress.indicator").font(.icon(.large, .semibold))
                        .symbolEffect(.variableColor.iterative.dimInactiveLayers, options: .repeat(.continuous))
                } else {
                    Image(systemName: "arrow.up").font(.icon(.large, .semibold))
                }
            }
            .foregroundStyle(live ? Color.onAccent : .faint)
            .frame(width: 32, height: 32)
            .background(live ? Color.accent : .up2, in: RoundedRectangle(cornerRadius: Radius.field))
            .contentShape(Rectangle())
            .focusRing(Radius.field)
        }
        .buttonStyle(SendStyle())
        .disabled(!enabled)
        .help(label)
        .accessibilityLabel(label)
    }
}

/// Draws the button as it is, whether it can be pressed or not: its label already says which.
private struct SendStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.75 : 1)
    }
}
