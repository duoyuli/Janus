import JanusBase
import SwiftUI

// What folds is there or gone at once, and so is what follows it: a row that fades where the next one
// already slides in draws its words over that one's. Only the arrow turns (`turns`).

extension View {
    /// The arrow of something that folds, turned by `degrees` when that is one way and back when it is the other.
    package func turns(_ degrees: Double, when turned: Bool) -> some View {
        rotationEffect(.degrees(turned ? degrees : 0)).animation(Motion.quick, value: turned)
    }
}

/// The fold mark every collapsible row uses: a chevron on a small neutral plate, so it reads as a
/// control and not as a stray glyph, turning down when open.
package struct DisclosureChevron: View {
    let open: Bool
    package init(open: Bool) {
        self.open = open
    }

    package var body: some View {
        Image(systemName: "chevron.right")
            .font(.icon(.mini, .bold))
            .foregroundStyle(.secondary)
            .turns(90, when: open)
            .frame(width: 18, height: 18)
            .background(Color.ink.opacity(0.09), in: RoundedRectangle(cornerRadius: Radius.control))
            .accessibilityHidden(true)
    }
}

/// A button that folds what follows it: the chevron, then `label`, on one row that is clickable as
/// a whole. `accent` draws it like a link (the accent colour, a little room around it); a row that
/// is `hoverable` lights up under the pointer. The help and what VoiceOver reads are the caller's.
package struct FoldButton<Label: View>: View {
    let open: Bool
    var spacing: CGFloat = 6
    var accent = false
    var hoverable = true
    let action: () -> Void
    @ViewBuilder let label: () -> Label
    package init(open: Bool, spacing: CGFloat = 6, accent: Bool = false, hoverable: Bool = true, action: @escaping () -> Void, @ViewBuilder label: @escaping () -> Label) {
        self.open = open
        self.spacing = spacing
        self.accent = accent
        self.hoverable = hoverable
        self.action = action
        self.label = label
    }

    package var body: some View {
        Button(action: action) {
            if hoverable { row.contentShape(Rectangle()).hoverable(Radius.control) } else { row.contentShape(Rectangle()) }
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder private var row: some View {
        let row = HStack(spacing: spacing) {
            DisclosureChevron(open: open)
            label()
        }
        if accent { row.foregroundStyle(Color.ink).padding(.vertical, 2).padding(.trailing, 6) } else { row }
    }
}

/// Every `DisclosureGroup` in the app: the whole label row folds and unfolds, not only the
/// system's small triangle, and it lights up under the pointer like other clickable rows.
package struct RowDisclosureStyle: DisclosureGroupStyle {
    package func makeBody(configuration: Configuration) -> some View {
        let open = configuration.isExpanded
        VStack(alignment: .leading, spacing: 0) {
            Button { configuration.isExpanded.toggle() } label: {
                HStack(spacing: 8) {
                    DisclosureChevron(open: open)
                    configuration.label
                    Spacer(minLength: 0)
                }
                .padding(.vertical, 3).padding(.trailing, 4)
                .contentShape(Rectangle())
                .hoverable(Radius.control)
            }
            .buttonStyle(.plain)
            .help(open ? L.text("收起") : L.text("展开"))
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            if open {
                configuration.content.padding(.leading, 26)
            }
        }
    }
}

extension DisclosureGroupStyle where Self == RowDisclosureStyle {
    package static var row: RowDisclosureStyle { RowDisclosureStyle() }
}
