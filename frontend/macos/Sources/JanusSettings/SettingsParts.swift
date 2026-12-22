import JanusBase
import JanusDesign
import JanusPeople
import SwiftUI

// What the settings' pages are made of: the page with its bar, a part of one, a row, a choice out
// of a list, the facts about a thing.

/// One page of the settings: its bar, and the page under it.
struct SettingsPage<Trail: View, Content: View>: View {
    let title: String
    var width: CGFloat = 720
    @ViewBuilder var trail: Trail
    @ViewBuilder var content: Content

    init(_ title: String, width: CGFloat = 720, @ViewBuilder trail: () -> Trail, @ViewBuilder content: () -> Content) {
        self.title = title
        self.width = width
        self.trail = trail()
        self.content = content()
    }

    var body: some View {
        VStack(spacing: 6) {
            Bar { Text(title).font(.strong).accessibilityAddTraits(.isHeader) } trail: { trail }
            ScrollPage(width: width) { content }
        }
    }
}

extension SettingsPage where Trail == EmptyView {
    init(_ title: String, width: CGFloat = 720, @ViewBuilder content: () -> Content) {
        self.init(title, width: width, trail: { EmptyView() }, content: content)
    }
}

/// A part of a page: its title with its own actions, then its rows. The first part of a page has no
/// room over it.
struct SettingsBlock<Actions: View, Content: View>: View {
    let title: String
    var first = false
    @ViewBuilder var actions: Actions
    @ViewBuilder var content: Content

    init(_ title: String, first: Bool = false, @ViewBuilder actions: () -> Actions, @ViewBuilder content: () -> Content) {
        self.title = title
        self.first = first
        self.actions = actions()
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            BlockTitle(title) { actions }.padding(.leading, 8).padding(.bottom, 2)
            content
        }
        .padding(.top, first ? 0 : 30)
    }
}

extension SettingsBlock where Actions == EmptyView {
    init(_ title: String, first: Bool = false, @ViewBuilder content: () -> Content) {
        self.init(title, first: first, actions: { EmptyView() }, content: content)
    }
}

/// What a page or a part of it is about, in a sentence over its rows.
struct Intro: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
    }
}

/// One setting: what it is, a quieter line on it, and its control at the end, over a hairline.
struct SettingsRow<Control: View>: View {
    let title: String
    var detail = ""
    /// A path, a name used in code.
    var mono = false
    @ViewBuilder var control: Control

    init(_ title: String, _ detail: String = "", mono: Bool = false, @ViewBuilder control: () -> Control) {
        self.title = title
        self.detail = detail
        self.mono = mono
        self.control = control()
    }

    var body: some View {
        HStack(spacing: 20) {
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(mono ? .mono(13) : .text).fixedSize(horizontal: false, vertical: true)
                if !detail.isEmpty {
                    Text(detail).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: 520, alignment: .leading)
            Spacer(minLength: 0)
            control
        }
        .rowGround()
    }
}

extension SettingsRow where Control == EmptyView {
    init(_ title: String, _ detail: String = "", mono: Bool = false) {
        self.init(title, detail, mono: mono, control: { EmptyView() })
    }
}

/// A setting that is on or off.
struct SwitchRow: View {
    let title: String
    let detail: String
    @Binding var isOn: Bool

    init(_ title: String, _ detail: String = "", isOn: Binding<Bool>) {
        self.title = title
        self.detail = detail
        _isOn = isOn
    }

    var body: some View {
        SettingsRow(title, detail) { Toggle(title, isOn: $isOn) }
    }
}

extension View {
    /// The room and the hairline of one row of a page.
    func rowGround() -> some View {
        padding(.horizontal, 8).padding(.vertical, 13)
            .overlay(alignment: .bottom) { Color.line.frame(height: 1) }
    }

    /// What unfolds under a row, or a sheet's group of things that belong together.
    func inset() -> some View {
        padding(12).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
    }
}

/// A choice in a `ChoiceField`: what it stands for, what it is called and a quieter line on it; an
/// Agent's comes with its kind, for its mark.
struct Choice: Identifiable, Hashable {
    let id: String
    let title: String
    var detail = ""
    var agentKind: String?
}

/// One of many, as a form's field: what is chosen, and the list it is chosen from under it.
struct ChoiceField: View {
    let label: String
    let choices: [Choice]
    let chosen: String
    /// What the field says while nothing in the list is chosen.
    var placeholder = ""
    let pick: (String) -> Void
    @Local private var open = false
    @Environment(\.isEnabled) private var enabled

    init(_ label: String, choices: [Choice], chosen: String, placeholder: String = "", pick: @escaping (String) -> Void) {
        self.label = label
        self.choices = choices
        self.chosen = chosen
        self.placeholder = placeholder
        self.pick = pick
    }

    var body: some View {
        let now = choices.first { $0.id == chosen }
        Button { open.toggle() } label: {
            HStack(spacing: 8) {
                if let kind = now?.agentKind { AgentLogo(kind: kind, size: 15) }
                Text(now?.title ?? placeholder).lineLimit(1).foregroundStyle(now == nil ? Color.faint : .ink)
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(Color.faint)
            }
            .fieldGround()
        }
        .buttonStyle(.plain)
        .opacity(enabled ? 1 : 0.5)
        .accessibilityLabel(label)
        .accessibilityValue(now?.title ?? placeholder)
        .picker(isPresented: $open, width: 300) {
            ForEach(choices) { c in
                PickRow(title: c.title, detail: c.detail, on: c.id == chosen) { open = false; pick(c.id) } lead: {
                    if let kind = c.agentKind { AgentLogo(kind: kind, size: 16) }
                }
            }
        }
    }
}

extension View {
    /// The ground of a button that opens a list, drawn as a field.
    func fieldGround() -> some View {
        padding(.horizontal, 11).frame(minHeight: 32)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
            .overlay(RoundedRectangle(cornerRadius: Radius.field).strokeBorder(Color.line2))
            .contentShape(Rectangle())
    }
}

/// Facts about a thing: what each is at the start, in one column, and the fact beside it.
struct Facts<Content: View>: View {
    @ViewBuilder var content: Content
    init(@ViewBuilder content: () -> Content) { self.content = content() }

    var body: some View {
        Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 7) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct Fact<Value: View>: View {
    let label: String
    @ViewBuilder var value: Value
    init(_ label: String, @ViewBuilder value: () -> Value) {
        self.label = label
        self.value = value()
    }

    var body: some View {
        GridRow {
            Text(label).foregroundStyle(Color.faint).frame(width: 92, alignment: .leading)
            value.frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

extension Fact where Value == Text {
    init(_ label: String, _ value: String) { self.init(label) { Text(value) } }
}

/// A list beside what is chosen in it; the list goes over it when the page is too narrow for both.
struct MasterDetail: Layout {
    var side: CGFloat = 210
    var spacing: CGFloat = 34
    var minDetail: CGFloat = 380

    private func wide(_ width: CGFloat) -> Bool { width >= side + spacing + minDetail }

    private func sizes(_ width: CGFloat, _ views: Subviews) -> (list: CGSize, detail: CGSize) {
        let wide = wide(width)
        return (views[0].sizeThatFits(.init(width: wide ? side : width, height: nil)),
                views[1].sizeThatFits(.init(width: wide ? width - side - spacing : width, height: nil)))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard subviews.count == 2 else { return .zero }
        let width = proposal.width ?? side + spacing + minDetail
        let (list, detail) = sizes(width, subviews)
        return CGSize(width: width, height: wide(width) ? max(list.height, detail.height) : list.height + spacing + detail.height)
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 2 else { return }
        let wide = wide(b.width), (list, _) = sizes(b.width, subviews)
        subviews[0].place(at: b.origin, proposal: .init(width: wide ? side : b.width, height: nil))
        subviews[1].place(at: wide ? CGPoint(x: b.minX + side + spacing, y: b.minY) : CGPoint(x: b.minX, y: b.minY + list.height + spacing),
                          proposal: .init(width: wide ? b.width - side - spacing : b.width, height: nil))
    }
}
