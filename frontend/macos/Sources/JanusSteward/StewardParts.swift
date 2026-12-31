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
    /// How wide the field is; as wide as what is picked when nothing is said.
    var width: CGFloat?
    let pick: (String) -> Void
    @Local private var open = false
    @Local private var id = UUID()

    var body: some View {
        let title = choices.first { $0.id == picked }?.title ?? none
        Group {
            if look == .option {
                Button { open = true } label: { Picked(title) }.buttonStyle(.option)
            } else {
                Button { open = true } label: {
                    if width == nil { Text(title) } else { Text(title).frame(maxWidth: .infinity, alignment: .leading) }
                }
                .buttonStyle(.fieldChoice)
            }
        }
        .fixedSize(horizontal: width == nil, vertical: true)
        .frame(width: width)
        .accessibilityLabel(label)
        .accessibilityValue(title)
        .probedButton(label, id: id) { open = true }
        .picker(isPresented: $open, width: max(200, width ?? 0), upTo: 480) {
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
            Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).opacity(0.8)
        }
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
                Image(systemName: "chevron.down").font(.icon(.mini, .semibold)).opacity(0.6)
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

/// A list to pick from, and what is picked beside it: the wiki's pages, what the steward writes.
struct ListBeside<Items: View, Content: View>: View {
    @ViewBuilder let list: Items
    @ViewBuilder let content: Content

    var body: some View {
        HStack(alignment: .top, spacing: 18) {
            list.frame(width: 184)
            content.frame(maxWidth: .infinity, alignment: .leading)
        }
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
                .overlay { if on { Image(systemName: "checkmark").font(.icon(.mini, .bold)).foregroundStyle(Color.pane) } }
                .frame(width: 18, height: 18)
                .contentShape(Rectangle().inset(by: -4))
        }
        .buttonStyle(.plain)
        .accessibilityRepresentation { Toggle(label, isOn: Binding(get: { on }, set: { _ in action() })).toggleStyle(.checkbox) }
        .help(label)
    }
}

extension View {
    /// A row of such a list, on a ground of its own while it is the one picked; the whole of it is clickable.
    func pickedRow(_ picked: Bool) -> some View {
        contentShape(Rectangle()).background(picked ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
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
