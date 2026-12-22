import JanusBase
import JanusDesign
import JanusPeople
import SwiftUI

// What the steward's page and its settings are put together from.

/// The steward's face, wherever it speaks or is named: the same squares as anyone's, in the grey of
/// what is not a person, always this one pattern.
package struct StewardFace: View {
    let size: CGFloat
    package init(size: CGFloat) { self.size = size }

    private static let pattern = "1101111011101011101111011"

    package var body: some View {
        Canvas { context, area in
            context.fill(Path(CGRect(origin: .zero, size: area)), with: .color(Hue.grey.color.opacity(0.24)))
            let unit = area.width / 9
            var squares = Path()
            for (i, on) in Self.pattern.enumerated() where on == "1" {
                squares.addRect(CGRect(x: unit * CGFloat(2 + i % 5), y: unit * CGFloat(2 + i / 5), width: unit * 1.02, height: unit * 1.02))
            }
            context.fill(squares, with: .color(Hue.grey.color))
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: Face.radius(size)))
        .accessibilityHidden(true)
    }
}

/// One of a few choices in the server's words, picked from a list under it: how often an account is
/// read, how hard the model thinks.
struct Choice: View {
    enum Look { case option, field }

    let label: String
    let choices: [(id: String, title: String)]
    let picked: String
    /// Said while what is picked is none of them.
    var none = L.text("选一个")
    var look = Look.option
    var width: CGFloat = 200
    let pick: (String) -> Void
    @Local private var open = false

    var body: some View {
        let title = choices.first { $0.id == picked }?.title ?? none
        Group {
            if look == .option {
                Button { open = true } label: { Picked(title) }.buttonStyle(.option)
            } else {
                Button { open = true } label: { Picked(title) }.buttonStyle(FieldButtonStyle())
            }
        }
        .fixedSize()
        .accessibilityLabel(label)
        .accessibilityValue(title)
        .picker(isPresented: $open, width: width) {
            ForEach(choices, id: \.id) { c in
                PickRow(title: c.title, on: c.id == picked) {
                    open = false
                    if c.id != picked { pick(c.id) }
                }
            }
        }
    }
}

/// What is chosen, with the sign that a list opens under it.
struct Picked: View {
    let title: String
    init(_ title: String) { self.title = title }

    var body: some View {
        HStack(spacing: 6) {
            Text(title).lineLimit(1)
            Image(systemName: "chevron.down").font(.system(size: 8.5, weight: .semibold)).opacity(0.8)
        }
    }
}

/// A choice that stands among fields, drawn as one.
struct FieldButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, 11).frame(minHeight: 34)
            .background(configuration.isPressed ? Color.up2 : .up, in: RoundedRectangle(cornerRadius: Radius.field))
            .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(Color.line2))
            .contentShape(Rectangle())
    }
}

/// A name inside a sentence that can be changed where it stands: the project a draft goes to, who
/// does it.
struct NameToken<Lead: View>: View {
    let name: String
    let label: String
    let action: () -> Void
    @ViewBuilder let lead: Lead

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                lead
                Text(name).fontWeight(.semibold).lineLimit(1)
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold)).opacity(0.6)
            }
            .padding(.leading, 8).padding(.trailing, 6).padding(.vertical, 2)
            .background(Color.up2, in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .accessibilityLabel(label)
    }
}

/// A box to tick at the start of a row.
struct CheckBox: View {
    let on: Bool
    let label: String
    let action: () -> Void

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.chip)
        Button(action: action) {
            shape.fill(on ? Color.faint : .clear)
                .overlay { shape.strokeBorder(Color.faint, lineWidth: on ? 0 : 1.5) }
                .overlay { if on { Image(systemName: "checkmark").font(.system(size: 9.5, weight: .bold)).foregroundStyle(Color.pane) } }
                .frame(width: 18, height: 18)
                .contentShape(Rectangle().inset(by: -4))
        }
        .buttonStyle(.plain)
        .accessibilityRepresentation { Toggle(label, isOn: Binding(get: { on }, set: { _ in action() })).toggleStyle(.checkbox) }
        .help(label)
    }
}

/// One setting of the steward's pane: what it is, one line on what it does, its control at the end.
struct SettingLine<Control: View>: View {
    let title: String
    var detail = ""
    @ViewBuilder var control: Control

    var body: some View {
        HStack(alignment: .center, spacing: 20) {
            TwoLines(title, detail)
            Spacer(minLength: 0)
            control
        }
        .settingLine()
        .accessibilityElement(children: .contain)
    }
}

extension View {
    /// The room of a setting, with the hairline under it.
    func settingLine() -> some View {
        padding(.horizontal, 8).padding(.vertical, 13)
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
    }

    /// A quiet mark hanging under a message, with a line round it: something the steward noted,
    /// where it looked.
    func mark() -> some View {
        font(.note).foregroundStyle(Color.dim)
            .padding(.horizontal, 10).padding(.vertical, 3)
            .overlay(RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.line2))
    }
}

/// Labelled words of a card: the person's own, what the steward added.
struct Labelled: View {
    let rows: [(label: String, text: String)]

    var body: some View {
        Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 7) {
            ForEach(rows, id: \.label) { row in
                GridRow {
                    Text(row.label).foregroundStyle(Color.faint).fixedSize()
                    Text(row.text).selectable().fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
    }
}
