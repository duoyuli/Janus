import JanusBase
import SwiftUI

// What every page of the settings is made of, the steward's too: the page with its bar, a part of
// one, a row. Everything on a page starts on one line, its edge, titles and what is under them alike:
// some parts have no title, so an indent under the titles would leave a page with two lines. A title
// is told apart by its size, its weight and the room over it.

/// One page of the settings: its bar, and the page under it.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#settings
package struct SettingsPage<Trail: View, Content: View>: View {
    let title: String
    let width: CGFloat
    @ViewBuilder var trail: Trail
    @ViewBuilder var content: Content

    package init(_ title: String, width: CGFloat = 720, @ViewBuilder trail: () -> Trail, @ViewBuilder content: () -> Content) {
        self.title = title
        self.width = width
        self.trail = trail()
        self.content = content()
    }

    package var body: some View {
        VStack(spacing: 6) {
            Bar { Text(title).font(.strong).accessibilityAddTraits(.isHeader) } trail: { trail }
            ScrollPage(width: width) { content }
        }
    }
}

extension SettingsPage where Trail == EmptyView {
    package init(_ title: String, width: CGFloat = 720, @ViewBuilder content: () -> Content) {
        self.init(title, width: width, trail: { EmptyView() }, content: content)
    }
}

/// A part of a page: its title, larger than any row's, with how many things are in it and its own
/// actions; what it is about; then its rows. The first part of a page has no room over it. One that
/// folds has the mark after its title, where a row's or a group's is before or at the end of its
/// words; the caller leaves out what is folded away.
package struct SettingsBlock<Actions: View, Content: View>: View {
    let title: String
    let count: Int?
    let note: String
    let first: Bool
    let open: Binding<Bool>?
    @ViewBuilder var actions: Actions
    @ViewBuilder var content: Content
    @Local private var id = UUID()

    package init(_ title: String, count: Int? = nil, note: String = "", first: Bool = false, open: Binding<Bool>? = nil,
                 @ViewBuilder actions: () -> Actions, @ViewBuilder content: () -> Content) {
        self.title = title
        self.count = count
        self.note = note
        self.first = first
        self.open = open
        self.actions = actions()
        self.content = content()
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                if let open {
                    let toggle = { open.wrappedValue.toggle() }
                    Button(action: toggle) {
                        HStack(spacing: 8) {
                            heading
                            DisclosureChevron(open: open.wrappedValue)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(open.wrappedValue ? L.text("收起") : L.text("展开"))
                    .accessibilityValue(open.wrappedValue ? L.text("已展开") : L.text("已收起"))
                    .probedButton(title, id: id, action: toggle)
                } else {
                    heading
                }
                Spacer(minLength: 8)
                actions
            }
            .frame(minHeight: 26)
            if !note.isEmpty { Intro(note).padding(.top, 3).padding(.bottom, 6) }
            content
        }
        .padding(.top, first ? 0 : 44)
    }

    private var heading: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(title).font(.paneTitle).lineLimit(1).truncationMode(.middle).accessibilityAddTraits(.isHeader)
            if let count { Text(verbatim: "\(count)").font(.note).foregroundStyle(Color.faint).monospacedDigit() }
        }
    }
}

extension SettingsBlock where Actions == EmptyView {
    package init(_ title: String, count: Int? = nil, note: String = "", first: Bool = false, open: Binding<Bool>? = nil,
                 @ViewBuilder content: () -> Content) {
        self.init(title, count: count, note: note, first: first, open: open, actions: { EmptyView() }, content: content)
    }
}

/// What a page or a part of it is about, in a sentence over its rows.
package struct Intro: View {
    let text: String
    package init(_ text: String) { self.text = text }

    package var body: some View {
        Text(text).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
    }
}

/// One setting: what it is, a quieter line on it, and its control at the end, over a hairline unless
/// it is the `last` of a part that ends without one.
package struct SettingsRow<Control: View>: View {
    let title: String
    let detail: String
    /// A path, a name used in code.
    let mono: Bool
    let inset: CGFloat
    let last: Bool
    @ViewBuilder var control: Control

    package init(_ title: String, _ detail: String = "", mono: Bool = false, inset: CGFloat = 0, last: Bool = false, @ViewBuilder control: () -> Control) {
        self.title = title
        self.detail = detail
        self.mono = mono
        self.inset = inset
        self.last = last
        self.control = control()
    }

    package var body: some View {
        HStack(spacing: 20) {
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(mono ? .mono : .text).fixedSize(horizontal: false, vertical: true)
                if !detail.isEmpty {
                    Text(detail).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: 520, alignment: .leading)
            Spacer(minLength: 0)
            control
        }
        .rowGround(inset: inset, line: !last)
        .accessibilityElement(children: .contain)
    }
}

/// A setting that is on or off.
package struct SwitchRow: View {
    let title: String
    let detail: String
    @Binding var isOn: Bool

    package init(_ title: String, _ detail: String = "", isOn: Binding<Bool>) {
        self.title = title
        self.detail = detail
        _isOn = isOn
    }

    package var body: some View {
        SettingsRow(title, detail) { Toggle(title, isOn: $isOn) }
    }
}

/// A row that goes somewhere, or unfolds what is under it (`open`), at a click anywhere on it.
package struct WayRow: View {
    let title: String
    let help: String
    let open: Bool?
    let last: Bool
    let action: () -> Void
    @Local private var id = UUID()

    package init(_ title: String, help: String, open: Bool? = nil, last: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.help = help
        self.open = open
        self.last = last
        self.action = action
    }

    package var body: some View {
        let button = Button(action: action) {
            HStack(spacing: 20) {
                Text(title).frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: open == nil ? "chevron.right" : "chevron.down").font(.icon(.small, .semibold)).foregroundStyle(Color.faint)
                    .rotationEffect(.degrees(open == false ? -90 : 0)).frame(width: 12).accessibilityHidden(true)
            }
            .rowGround(line: !last)
            .rowButton()
        }
        .buttonStyle(.plain)
        .help(help)
        .probedButton(title, id: id, action: action)
        if let open { button.accessibilityValue(open ? L.text("已展开") : L.text("已收起")) } else { button }
    }
}

extension View {
    /// The room and the hairline of one row of a page. The words start where the hairline does;
    /// outside the settings a list may keep them in from it (`inset`).
    package func rowGround(inset: CGFloat = 0, line: Bool = true) -> some View {
        padding(.horizontal, inset).padding(.vertical, 13)
            .frame(maxWidth: .infinity, alignment: .leading)
            .overlay(alignment: .bottom) { if line { Color.line.frame(height: 1) } }
    }

    /// A row that is a button, lit under the pointer a little past its words on both sides, which
    /// stay on the page's line.
    package func rowButton() -> some View {
        padding(.horizontal, 8).contentShape(Rectangle()).hoverable(0).padding(.horizontal, -8)
    }

    /// An icon that ends a row or a title (`IconButton`, `MoreMenu`): what is seen of it ends where
    /// the page does, as a button or a switch there, and the ground it is lit on goes past that.
    package func atRowEnd() -> some View { padding(.trailing, -6) }
}
