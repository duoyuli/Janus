import JanusBase
import JanusDesign
import JanusPeople
import SwiftUI

// What the settings' own pages are made of besides the page and its rows (`JanusDesign`'s
// `SettingsPage`): a choice out of a list, the facts about a thing, a list beside what is chosen.

extension View {
    /// What unfolds under a row, or a sheet's group of things that belong together.
    func inset() -> some View {
        padding(12).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.up, in: RoundedRectangle(cornerRadius: Radius.field))
    }
}

/// A choice in a `ChoiceField`: what it stands for, what it is called and a quieter line on it; an
/// Agent's comes with its kind, for its mark, and a permission's with the server's icon, red when it
/// lets the agent do more than the others (`widens`).
struct Choice: Identifiable, Hashable {
    let id: String
    let title: String
    var detail = ""
    var agentKind: String?
    var symbol: String?
    var widens = false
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
                if let now { mark(now, 15) }
                Text(now?.title ?? placeholder).foregroundStyle(now == nil ? Color.faint : .ink)
            }
        }
        .buttonStyle(.fieldChoice)
        .accessibilityLabel(label)
        .accessibilityValue(now?.title ?? placeholder)
        .picker(isPresented: $open, width: 300, upTo: 480) {
            ForEach(choices) { c in
                PickRow(title: c.title, detail: c.detail, on: c.id == chosen) { open = false; pick(c.id) } lead: {
                    mark(c, 16)
                }
            }
        }
    }

    @ViewBuilder private func mark(_ c: Choice, _ size: CGFloat) -> some View {
        if let kind = c.agentKind {
            AgentLogo(kind: kind, size: size)
        } else if let symbol = c.symbol {
            Image(systemName: symbol).font(.system(size: size - 3)).foregroundStyle(c.widens ? Color.del : .dim).frame(width: size + 2)
        }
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
