import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The people of a team as they are put together: one row each, who leads, how many of each work at
/// once, what an Agent itself is there for, and a way to take each out.
package struct CrewRows: View {
    let store: AppStore
    @Binding var crew: Crew
    /// Whether the last one may be taken out too (a preset not saved yet).
    var emptiable = false
    /// The lead stays: the task is under way, and who leads it knows everything so far.
    var leadStays = false
    /// What is wrong with its lead is said elsewhere on the page, by the server.
    var leadSaid = false
    package init(store: AppStore, crew: Binding<Crew>, emptiable: Bool = false, leadStays: Bool = false, leadSaid: Bool = false) {
        self.store = store
        _crew = crew
        self.emptiable = emptiable
        self.leadStays = leadStays
        self.leadSaid = leadSaid
    }

    package var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(crew.people) { seat in
                Color.line.frame(height: 1)
                row(seat)
            }
            Color.line.frame(height: 1)
            if crew.sessions > 1, !leadStays, crew.lead == nil || !leadSaid, let problem = store.leadProblem(crew) {
                Text(problem).font(.note).foregroundStyle(Color.you).padding(.top, 8)
            }
        }
    }

    private func row(_ seat: Seat) -> some View {
        let person = store.person(seat.who), leads = seat.who == crew.lead, team = crew.sessions > 1
        return HStack(spacing: 10) {
            Face(person, size: 26)
            Text(person.name).font(.text.weight(.medium)).lineLimit(1).frame(width: 104, alignment: .leading)
            Group {
                if person.agentKind != nil, team, !leads {
                    TextField(L.text("这次负责什么？不写就由负责人安排"), text: job(seat.who)).textFieldStyle(.plain)
                        .accessibilityLabel(L.text("\(person.name)这次负责什么"))
                } else {
                    Text(store.unavailable(seat.who) ?? store.duty(seat.who)).foregroundStyle(store.unavailable(seat.who) == nil ? Color.dim : .you).lineLimit(1)
                }
            }
            .font(.note).frame(maxWidth: .infinity, alignment: .leading)
            if leads, team {
                Tag(L.text("负责人"))
            } else if team {
                if store.canLead(seat.who), !leadStays {
                    LeadButton { change { $0.lead = seat.who } }
                }
                CloneStepper(count: clones(seat.who), most: store.maxClones, name: person.name)
            }
            IconButton(symbol: "xmark", label: L.text("移除\(person.name)"), size: .small) { change { $0.seats.removeAll { $0.who == seat.who } } }
                .disabled((!emptiable && crew.seats.count < 2) || (leads && leadStays))
        }
        .padding(.leading, 8).padding(.trailing, 6).padding(.vertical, 7)
    }

    private func change(_ edit: (inout Crew) -> Void) {
        var c = crew
        edit(&c)
        crew = store.settled(c)
    }

    private func seat<T>(_ who: One, _ path: WritableKeyPath<Seat, T>, or other: T) -> Binding<T> {
        Binding(get: { crew.seats.first { $0.who == who }?[keyPath: path] ?? other },
                set: { v in change { c in if let i = c.seats.firstIndex(where: { $0.who == who }) { c.seats[i][keyPath: path] = v } } })
    }

    private func clones(_ who: One) -> Binding<Int> { seat(who, \.clones, or: 1) }
    private func job(_ who: One) -> Binding<String> { seat(who, \.job, or: "") }
}

/// Puts whoever it stands beside in charge.
private struct LeadButton: View {
    let pick: () -> Void
    @Local private var probe = UUID()

    var body: some View {
        Button(L.text("设为负责人"), action: pick).buttonStyle(.option).probedButton(L.text("设为负责人"), id: probe, action: pick)
    }
}

/// The button that adds people to a team, with everyone who may join to tick in a popover under it.
package struct AddPeople: View {
    let store: AppStore
    let title: String
    @Binding var crew: Crew
    @Binding var open: Bool
    var link = false
    /// Whoever leads can't be taken out here, as in `CrewRows`.
    var leadStays = false
    @Local private var probe = UUID()
    package init(store: AppStore, title: String, crew: Binding<Crew>, open: Binding<Bool>, link: Bool = false, leadStays: Bool = false) {
        self.store = store
        self.title = title
        _crew = crew
        _open = open
        self.link = link
        self.leadStays = leadStays
    }

    package var body: some View {
        Group {
            if link {
                Button(title) { open.toggle() }.buttonStyle(.textLink)
            } else {
                Button { open.toggle() } label: { Label(title, systemImage: "plus") }.buttonStyle(.line).controlSize(.small)
            }
        }
        .probedButton(title, id: probe) { open.toggle() }
        .picker(isPresented: $open, width: 320) { TeamList(store: store, crew: $crew, leadStays: leadStays) }
    }
}
