import AppKit
import JanusBase
import SwiftUI

// The three levels of text that head things, the same on every page
// (docs/architecture/20261206-macos_ui_conventions.md#hierarchy): a page's title, a section's title, and a
// group's label inside a section (`.headline`, no component of its own).

/// The head of a page in the window: its title in the display face, at most one line of what it is
/// under it, and the page's own actions at the trailing edge.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#hierarchy
package struct PageHeader<Accessory: View, Actions: View>: View {
    let title: String
    var subtitle = ""
    /// Beside the title, such as a team's 「…」 menu.
    @ViewBuilder var accessory: Accessory
    @ViewBuilder var actions: Actions
    package init(title: String, subtitle: String = "", @ViewBuilder accessory: () -> Accessory, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.subtitle = subtitle
        self.accessory = accessory()
        self.actions = actions()
    }

    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(title).font(.display(.largeTitle)).tracking(-0.3).lineLimit(1).accessibilityAddTraits(.isHeader)
                    accessory
                }
                if !subtitle.isEmpty {
                    Text(subtitle).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 12)
            actions
        }
    }
}

extension PageHeader where Accessory == EmptyView {
    package init(title: String, subtitle: String = "", @ViewBuilder actions: () -> Actions) {
        self.init(title: title, subtitle: subtitle, accessory: { EmptyView() }, actions: actions)
    }
}

extension PageHeader where Accessory == EmptyView, Actions == EmptyView {
    package init(title: String, subtitle: String = "") {
        self.init(title: title, subtitle: subtitle, accessory: { EmptyView() }, actions: { EmptyView() })
    }
}

/// A section of a page or of a settings pane: its title in the display face, how many things in
/// it wait on the person (the same amber number as the sidebar's), a quiet note, at most one line
/// under it on what the section is, and the section's own actions (an `IconButton` 「+」) at the
/// trailing edge.
package struct SectionTitle<Actions: View>: View {
    let title: String
    /// Things that wait on the person; nothing shows at zero.
    var waiting = 0
    /// How many things the section holds: a quiet grey number, apart from the amber of `waiting`.
    var count: Int?
    var note = ""
    /// What the section is, on a line of its own under the title.
    var subtitle = ""
    @ViewBuilder var actions: Actions
    package init(title: String, waiting: Int = 0, count: Int? = nil, note: String = "", subtitle: String = "", @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.waiting = waiting
        self.count = count
        self.note = note
        self.subtitle = subtitle
        self.actions = actions()
    }

    package var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(title).font(.display(.title3)).accessibilityAddTraits(.isHeader)
                    if waiting > 0 { WaitingCount(n: waiting, font: .display(.title3)) }
                    if let count { Text(verbatim: "\(count)").font(.callout.monospacedDigit()).foregroundStyle(.secondary) }
                    if !note.isEmpty { Text(note).font(.caption).foregroundStyle(.secondary) }
                }
                if !subtitle.isEmpty {
                    Text(subtitle).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            actions
        }
    }
}

extension SectionTitle where Actions == EmptyView {
    package init(title: String, waiting: Int = 0, count: Int? = nil, note: String = "", subtitle: String = "") {
        self.init(title: title, waiting: waiting, count: count, note: note, subtitle: subtitle, actions: { EmptyView() })
    }
}

/// A place with nothing in it yet where starting is the point (no team, no Agent, no digital
/// employee, no source to read): what is missing in the section's face, one line on what it is
/// for, and the way to start. `tint` marks one the page can't work without.
package struct EmptyState<Actions: View>: View {
    let title: String
    let detail: String
    var tint: Color?
    @ViewBuilder var actions: Actions
    package init(title: String, detail: String, tint: Color? = nil, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.detail = detail
        self.tint = tint
        self.actions = actions()
    }

    package var body: some View {
        Card(padding: 20, tint: tint) {
            Text(title).font(.display(.title3))
            Text(detail).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            actions
        }
    }
}

extension EmptyState where Actions == EmptyView {
    init(title: String, detail: String) {
        self.init(title: title, detail: detail, actions: { EmptyView() })
    }
}

/// Where a list would be, the one quiet line that says there is nothing in it.
package struct EmptyNote: View {
    let text: String
    package init(_ text: String) { self.text = text }

    package var body: some View {
        Text(text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}

/// One setting: what it is and one line on what it does at the leading edge, its control (a
/// switch, a menu, a choice, a button) at the trailing edge, so every control lines up down a page.
package struct SettingRow<Control: View>: View {
    let title: String
    var detail = ""
    /// `.headline` on a settings pane; `.body` inside a form, where the field labels are smaller.
    var font: Font = .headline
    @ViewBuilder var control: Control
    package init(title: String, detail: String = "", font: Font = .headline, @ViewBuilder control: () -> Control) {
        self.title = title
        self.detail = detail
        self.font = font
        self.control = control()
    }

    package var body: some View {
        HStack(alignment: .center, spacing: 22) {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(font)
                if !detail.isEmpty {
                    Text(detail).font(font == .headline ? .callout : .caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
            control
        }
        .accessibilityElement(children: .contain)
    }
}

/// One of a few values for a setting (the appearance, the send key, the update channel): the
/// chosen one on a card in a well. Drawn by the app, so it follows a change of appearance at once,
/// the appearance it changes included. Switching what a page shows (tabs) uses the system's
/// segmented control instead.
package struct ChoiceBar<T: Identifiable & Equatable>: View {
    let items: [T]
    let selected: T
    let label: String
    let title: (T) -> String
    let pick: (T) -> Void
    package init(items: [T], selected: T, label: String, title: @escaping (T) -> String, pick: @escaping (T) -> Void) {
        self.items = items
        self.selected = selected
        self.label = label
        self.title = title
        self.pick = pick
    }
    @Environment(\.isEnabled) private var enabled

    package var body: some View {
        HStack(spacing: 2) {
            ForEach(items) { item in
                let on = item == selected
                Button { pick(item) } label: {
                    Text(title(item))
                        .font(.body.weight(on ? .semibold : .regular))
                        .foregroundStyle(on ? Color.primary : .secondary)
                        .frame(minWidth: 56, minHeight: 28)
                        .padding(.horizontal, 6)
                        .background(on ? Color.card : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
                        .overlay { if on { RoundedRectangle(cornerRadius: Radius.control).strokeBorder(Color.primary.opacity(0.15)) } }
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverable(Radius.control)
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(3)
        .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control + 3))
        .overlay { RoundedRectangle(cornerRadius: Radius.control + 3).strokeBorder(Color.line) }
        .opacity(enabled ? 1 : 0.5)
        .fixedSize()
        .animation(Motion.quick, value: selected)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }
}

/// The app's one motion for things that appear, fold open or float in (settings, a toast, a fold):
/// short and easing out, so the result is there before the eye waits for it; none with Reduce
/// Motion. Pages swap without motion: going somewhere is instant.
// @project-doc docs/architecture/20261206-macos_ui_conventions.md#motion
package enum Motion {
    package static func quick(_ reduce: Bool) -> Animation? { reduce ? nil : .easeOut(duration: 0.18) }
    /// For places without the SwiftUI environment at hand (styles, actions).
    package static var quick: Animation? { quick(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion) }
}

/// How many things wait on the person: an amber number, wherever it is counted.
struct WaitingCount: View {
    let n: Int
    var font: Font = .caption.weight(.medium)

    var body: some View {
        Text(verbatim: "\(n)")
            .font(font.monospacedDigit())
            .foregroundStyle(Tone.amber.color)
            .accessibilityLabel(L.text("\(n) 件待处理"))
    }
}

/// A time of day as Janus keeps it: an hour and a minute in Janus's time zone, picked as two
/// numbers and never as a `Date`, so nothing converts it through this Mac's own zone (a Loop's
/// time, the daily brief's). Two menus rather than AppKit's typed time field, which took a pause
/// between two digits as the end of the hour, so a slowly typed 18 became 08 (issue #3).
package struct ClockPicker: View {
    @Binding var hour: Int
    @Binding var minute: Int
    package init(hour: Binding<Int>, minute: Binding<Int>) {
        _hour = hour
        _minute = minute
    }

    package var body: some View {
        HStack(spacing: 4) {
            Picker(L.text("时"), selection: $hour) {
                ForEach(0..<24, id: \.self) { h in Text(String(format: "%02d", h)).tag(h) }
            }
            .labelsHidden().fixedSize()
            Text(":")
            Picker(L.text("分"), selection: $minute) {
                ForEach(Self.minuteMarks(keeping: minute), id: \.self) { m in Text(String(format: "%02d", m)).tag(m) }
            }
            .labelsHidden().fixedSize()
        }
    }

    /// The minutes the menu offers: every five, and the one already chosen.
    static func minuteMarks(keeping minute: Int) -> [Int] {
        Set(stride(from: 0, to: 60, by: 5)).union([minute]).sorted()
    }
}

/// A section label of the sidebar: small grey text, and a quiet plus where something can be
/// started there. Sections are told apart by these labels and the space above them, not by rules.
package struct SidebarHeading: View {
    let title: String
    var plus: String?
    var action: () -> Void = {}
    package init(title: String, plus: String? = nil, action: @escaping () -> Void = {}) {
        self.title = title
        self.plus = plus
        self.action = action
    }

    package var body: some View {
        HStack(spacing: 6) {
            Text(title)
            Spacer(minLength: 6)
            if let plus {
                IconButton(symbol: "plus", label: plus, size: 11, action: action)
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .padding(.horizontal, 20)
        .padding(.top, 18)
        .padding(.bottom, 4)
        .accessibilityAddTraits(.isHeader)
    }
}

/// One item of the sidebar, on one line: what leads it, its name, a count when something waits on
/// the person, a small green dot while it is at work. The open one sits on a white card with a
/// faint shadow. Details go in the tooltip.
package struct SidebarItem<Lead: View>: View {
    let title: String
    let selected: Bool
    var waiting = 0
    var live = false
    /// Grey words at the end, before the count: the project a chat works in, and the steward on one it started.
    var trailing: String?
    var help = ""
    var accessibility = ""
    let action: () -> Void
    @ViewBuilder var lead: Lead
    package init(title: String, selected: Bool, waiting: Int = 0, live: Bool = false, trailing: String? = nil, help: String = "", accessibility: String = "", action: @escaping () -> Void, @ViewBuilder lead: () -> Lead) {
        self.title = title
        self.selected = selected
        self.waiting = waiting
        self.live = live
        self.trailing = trailing
        self.help = help
        self.accessibility = accessibility
        self.action = action
        self.lead = lead()
    }

    package var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                lead.frame(width: 18)
                Text(title).lineLimit(1)
                Spacer(minLength: 4)
                if let trailing {
                    Text(verbatim: trailing).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                        .frame(maxWidth: 80, alignment: .trailing)
                }
                if waiting > 0 {
                    WaitingCount(n: waiting)
                } else if live {
                    Dot(tone: .green)
                }
            }
            .foregroundStyle(Color.primary)
            .padding(.horizontal, 10).padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                if selected {
                    RoundedRectangle(cornerRadius: Radius.control).fill(Color.card)
                        .shadow(color: .black.opacity(0.08), radius: 1.5, y: 1)
                }
            }
            .contentShape(RoundedRectangle(cornerRadius: Radius.control))
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .help(help)
        .accessibilityValue(accessibility)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .padding(.horizontal, 10)
    }
}

extension View {
    /// Scrolls to the section a pane was opened at, once it shows or the section changes, then
    /// clears it so the person scrolls freely after.
    package func scrollsOnce<S: Hashable>(_ proxy: ScrollViewProxy, to section: Binding<S?>) -> some View {
        let go = {
            guard let s = section.wrappedValue else { return }
            section.wrappedValue = nil
            // On first appearance the sections are laid out after this call; scroll on the next turn.
            DispatchQueue.main.async { withAnimation { proxy.scrollTo(s, anchor: .top) } }
        }
        return onAppear(perform: go).onChange(of: section.wrappedValue) { go() }
    }
}
