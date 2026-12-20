import JanusBase
import SwiftUI

/// The fold mark every collapsible row uses: a chevron on a small neutral plate, so it reads as a
/// control and not as a stray glyph, turning down when open.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#interaction_display
package struct DisclosureChevron: View {
    let open: Bool
    package init(open: Bool) {
        self.open = open
    }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    package var body: some View {
        Image(systemName: "chevron.right")
            .font(.system(size: 9, weight: .bold))
            .foregroundStyle(.secondary)
            .rotationEffect(.degrees(open ? 90 : 0))
            .animation(Motion.quick(reduceMotion), value: open)
            .frame(width: 18, height: 18)
            .background(Color.primary.opacity(0.09), in: RoundedRectangle(cornerRadius: Radius.control))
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
        if accent { row.foregroundStyle(Color.accent).padding(.vertical, 2).padding(.trailing, 6) } else { row }
    }
}

/// Every `DisclosureGroup` in the app: the whole label row folds and unfolds, not only the
/// system's small triangle, and it lights up under the pointer like other clickable rows.
package struct RowDisclosureStyle: DisclosureGroupStyle {
    package func makeBody(configuration: Configuration) -> some View {
        let open = configuration.isExpanded
        VStack(alignment: .leading, spacing: 0) {
            // The content folds open in the app's quick motion, so the eye follows where it went.
            Button { withAnimation(Motion.quick) { configuration.isExpanded.toggle() } } label: {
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
                    .transition(.opacity.combined(with: .move(edge: .top)))
            }
        }
    }
}

extension DisclosureGroupStyle where Self == RowDisclosureStyle {
    package static var row: RowDisclosureStyle { RowDisclosureStyle() }
}
