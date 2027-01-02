import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Everyone who may be picked, to search by name or by what they do: the Agents, then the digital
/// employees most at work lately, the rest behind one click. When nobody suits, 招聘顾问 designs who
/// is missing.
package struct PeopleList: View {
    let store: AppStore
    let picked: (One) -> Bool
    let pick: (One) -> Void
    @Local private var query = ""
    @Local private var all = false
    @Local private var probe = UUID()
    package init(store: AppStore, picked: @escaping (One) -> Bool, pick: @escaping (One) -> Void) {
        self.store = store
        self.picked = picked
        self.pick = pick
    }

    /// How many digital employees show before 「其余」.
    static let first = 6

    package var body: some View {
        let agents = found(store.everyAgent), employees = found(store.everyEmployee)
        VStack(alignment: .leading, spacing: 0) {
            if store.everyone.count > Self.first {
                PeopleSearch(query: $query)
            }
            RecruiterRow(store: store)
            if !agents.isEmpty {
                PickSection("Agent")
                ForEach(agents, id: \.self, content: row)
            }
            if !employees.isEmpty {
                PickSection(employees.count > Self.first && query.isEmpty ? L.text("常用的数字员工") : L.text("数字员工"))
                let shown = all || !query.isEmpty ? employees : Array(employees.prefix(Self.first))
                ForEach(shown, id: \.self, content: row)
                if shown.count < employees.count {
                    let rest = L.text("其余 \(employees.count - shown.count) 位")
                    Button { all = true } label: { Text(rest).foregroundStyle(Color.dim).pickRow() }
                        .buttonStyle(.plain).hoverable(Radius.control)
                        .probedButton(rest, id: probe) { all = true }
                }
            }
            if agents.isEmpty && employees.isEmpty {
                NobodyNote(searched: !query.isEmpty)
            }
        }
    }

    private func found(_ people: [One]) -> [One] {
        let q = query.trimmingCharacters(in: .whitespaces)
        return people.filter { q.isEmpty || store.found($0, by: q) }
    }

    private func row(_ one: One) -> some View { OneRow(store: store, one: one, on: picked(one)) { pick(one) } }
}

/// Who may join a team, to tick: the Agents, then the digital employees group by group, a whole group
/// at once from its heading.
struct TeamList: View {
    let store: AppStore
    @Binding var crew: Crew
    /// Whoever leads can't be taken out.
    let leadStays: Bool
    @Local private var query = ""

    var body: some View {
        let choices = store.teamChoices(query)
        VStack(alignment: .leading, spacing: 0) {
            PeopleSearch(query: $query)
            RecruiterRow(store: store)
            if !choices.agents.isEmpty {
                PickSection("Agent")
                ForEach(choices.agents, id: \.self, content: row)
            }
            ForEach(choices.groups) { group in
                HStack(alignment: .lastTextBaseline, spacing: 8) {
                    PickSection(group.title)
                    Spacer(minLength: 0)
                    if group.whole { WholeGroup(store: store, group: group, crew: $crew, leadStays: leadStays) }
                }
                ForEach(group.people, id: \.self, content: row)
            }
            if choices.isEmpty { NobodyNote(searched: !query.isEmpty) }
        }
    }

    private func row(_ one: One) -> some View {
        OneRow(store: store, one: one, on: crew.has(one)) {
            // At least one stays.
            if !(crew.seats.count == 1 && crew.has(one)) { crew = store.toggled(one, in: crew) }
        }
    }
}

/// 「全选」 beside a group's name, 「取消全选」 once everyone in it who can work is in the team.
private struct WholeGroup: View {
    let store: AppStore
    let group: TeamChoices.Group
    @Binding var crew: Crew
    let leadStays: Bool
    @Local private var probe = UUID()

    var body: some View {
        let all = store.all(group.people, in: crew)
        let label = all ? L.text("取消全选 \(group.title)") : L.text("全选 \(group.title)")
        let toggled = store.toggled(all: group.people, in: crew, leadStays: leadStays)
        let toggle = { crew = toggled }
        Button(all ? L.text("取消全选") : L.text("全选"), action: toggle)
            .buttonStyle(.textLink).font(.note).fixedSize().padding(.trailing, 9)
            .disabled(toggled == crew)
            .accessibilityLabel(label)
            .probedButton(label, id: probe, action: toggle)
    }
}

/// The box to look for someone in, with the caret in it as the list opens.
private struct PeopleSearch: View {
    @Binding var query: String
    @FocusState private var searching: Bool

    var body: some View {
        TextField(L.text("找人：名字或职责"), text: $query).field().focused($searching).padding(.horizontal, 3).padding(.bottom, 2)
            .onAppear { searching = true }
    }
}

/// The way to 招聘顾问, who designs whoever is missing.
private struct RecruiterRow: View {
    let store: AppStore

    var body: some View {
        if store.hasRecruiter {
            Button(action: recruit) {
                HStack(spacing: 10) {
                    Image(systemName: "person.badge.plus").foregroundStyle(Color.dim).frame(width: 24)
                    Text(L.text("没有合适的人？找招聘顾问"))
                }
                .pickRow()
            }
            .buttonStyle(.plain).hoverable(Radius.control)
            .help(L.text("说说你要做的事，它设计好数字员工，你确认后创建"))
        }
    }

    /// A form this list is in gives way to the chat.
    private func recruit() {
        guard store.sheet == nil || confirmDiscard() else { return }
        Task { await store.chatWithRecruiter() }
    }
}

/// What a list with nobody in it says.
private struct NobodyNote: View {
    let searched: Bool

    var body: some View {
        EmptyNote(searched ? L.text("没有这样的人。") : L.text("还没有能选的人，先在设置里接入一个 Agent。")).padding(9)
    }
}

/// One person in a list to pick from: who can't work now says why, and is only there to be taken out.
struct OneRow: View {
    let store: AppStore
    let one: One
    let on: Bool
    let action: () -> Void

    var body: some View {
        let why = store.unavailable(one), person = store.person(one)
        PickRow(title: person.name, detail: why ?? store.duty(one), on: on, action: action) { Face(person, size: 24) }
            .disabled(why != nil && !on)
    }
}

/// A list to pick one from, in a popover: what leads the row, its name and a quieter line, a tick
/// on the one picked.
package struct PickRow<Lead: View>: View {
    let title: String
    let detail: String
    let on: Bool
    let action: () -> Void
    @ViewBuilder var lead: Lead
    @Environment(\.isEnabled) private var enabled
    @Local private var probe = UUID()
    package init(title: String, detail: String = "", on: Bool = false, action: @escaping () -> Void, @ViewBuilder lead: () -> Lead) {
        self.title = title
        self.detail = detail
        self.on = on
        self.action = action
        self.lead = lead()
    }

    package var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                lead
                VStack(alignment: .leading, spacing: 0) {
                    Text(title).lineLimit(1)
                    if !detail.isEmpty { Text(detail).font(.note).foregroundStyle(Color.faint).lineLimit(1) }
                }
                Spacer(minLength: 6)
                Image(systemName: "checkmark").font(.icon(.small, .semibold)).opacity(on ? 1 : 0)
            }
            .pickRow()
        }
        .buttonStyle(.bare)
        .hoverable(Radius.control)
        .help(detail)
        .accessibilityAddTraits(on ? .isSelected : [])
        .probedButton(title, id: probe, enabled: enabled, action: action)
    }
}

extension PickRow where Lead == EmptyView {
    package init(title: String, detail: String = "", on: Bool = false, action: @escaping () -> Void) {
        self.init(title: title, detail: detail, on: on, action: action, lead: { EmptyView() })
    }
}

extension View {
    package func pickRow() -> some View {
        padding(.horizontal, 9).padding(.vertical, 6).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle()).focusRing()
    }
}

/// The heading of a part of a list to pick from.
package struct PickSection: View {
    let title: String
    package init(_ title: String) { self.title = title }

    package var body: some View {
        Text(title).font(.note).foregroundStyle(Color.faint).padding(.horizontal, 9).padding(.top, 9).padding(.bottom, 3)
            .accessibilityAddTraits(.isHeader)
    }
}

/// The line between the parts of a list to pick from.
package struct PickDivider: View {
    package init() {}
    package var body: some View { Color.line.frame(height: 1).padding(.horizontal, 4).padding(.vertical, 6) }
}

extension View {
    /// A list to pick from, opening under this view: `width` wide, or as wide as its longest line
    /// needs, `upTo` a most.
    package func picker<Content: View>(isPresented: Binding<Bool>, width: CGFloat, upTo most: CGFloat? = nil, @ViewBuilder content: @escaping () -> Content) -> some View {
        popover(isPresented: isPresented, arrowEdge: .bottom) { PickerBody(width: width, most: most ?? width, content: content) }
    }
}

/// What a list to pick from shows: a type of this module, so that no other module sees SwiftUI's
/// `popover` behind `picker`.
private struct PickerBody<Content: View>: View {
    let width: CGFloat
    let most: CGFloat
    @ViewBuilder var content: Content

    var body: some View {
        ScrollView { VStack(alignment: .leading, spacing: 0) { content }.padding(6) }
            .frame(minWidth: width, maxWidth: most).frame(maxHeight: 520).fixedSize()
            .background(Color.pane)
            .janusLook()
    }
}
