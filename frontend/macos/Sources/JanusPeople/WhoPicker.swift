import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Who a piece of work goes to, picked in a popover: a preset, a team put together on the spot
/// where that is offered, or one person.
package struct WhoList: View {
    let store: AppStore
    let who: Who?
    /// Teams are offered: not where only one person will do (a loose chat, who watches).
    let teams: Bool
    /// Starts a team put together for this once; nil where that is not offered.
    var gather: (() -> Void)?
    /// A first choice of its own, such as 「只告诉我」, and whether it is the one now.
    var none: (title: String, detail: String, pick: () -> Void)?
    let pick: (Who) -> Void
    package init(store: AppStore, who: Who?, teams: Bool = true, gather: (() -> Void)? = nil,
                 none: (title: String, detail: String, pick: () -> Void)? = nil, pick: @escaping (Who) -> Void) {
        self.store = store
        self.who = who
        self.teams = teams
        self.gather = gather
        self.none = none
        self.pick = pick
    }

    package var body: some View {
        if let none {
            PickRow(title: none.title, detail: none.detail, on: who == nil, action: none.pick)
            PickDivider()
        }
        if teams {
            PickSection(L.text("团队"))
            ForEach(store.presets) { p in
                PickRow(title: p.name, detail: p.line, on: who == .preset(p.id)) { pick(.preset(p.id)) } lead: {
                    Faces(p.crew.people.map { store.person($0.who) }, size: 20, most: 3)
                }
            }
            if let gather {
                PickRow(title: L.text("临时拉一支队伍"), detail: L.text("现在挑人，只用这一次，也能存成预设"), action: gather) {
                    Image(systemName: "plus").frame(width: 24)
                }
            }
            PickRow(title: L.text("管理团队预设"), action: { store.openPresets() }) { Image(systemName: "gearshape").frame(width: 24) }
            PickDivider()
        }
        PeopleList(store: store, picked: { who == .one($0) }, pick: { pick(.one($0)) })
    }
}

/// Who work goes to, as a form's field: their faces and name, and the list under it.
package struct WhoField: View {
    let store: AppStore
    @Binding var who: Who?
    var teams = true
    /// What nobody is called, where that may be chosen (「只告诉我」).
    var none: (title: String, detail: String)?
    let label: String
    @Local private var open = false
    @Local private var probe = UUID()
    package init(store: AppStore, who: Binding<Who?>, teams: Bool = true, none: (title: String, detail: String)? = nil, label: String) {
        self.store = store
        _who = who
        self.teams = teams
        self.none = none
        self.label = label
    }

    package var body: some View {
        Button { open.toggle() } label: {
            HStack(spacing: 8) {
                if let who { Faces(store.people(who), size: 20, most: 4) }
                Text(who.map(store.name) ?? none?.title ?? L.text("选一个"))
            }
        }
        .buttonStyle(.fieldChoice)
        .accessibilityLabel(label)
        .accessibilityValue(who.map(store.name) ?? none?.title ?? "")
        .probedButton(label, id: probe) { open.toggle() }
        .picker(isPresented: $open, width: 330) {
            WhoList(store: store, who: who, teams: teams, none: none.map { n in (n.title, n.detail, { set(nil) }) }, pick: { set($0) })
        }
    }

    private func set(_ w: Who?) {
        who = w
        open = false
    }
}

/// The Agent a project's work goes to, as a form's field: the Agents alone, with nobody to look for
/// and no part to name.
package struct AgentField: View {
    let store: AppStore
    @Binding var agent: String?
    let label: String
    @Local private var open = false
    @Local private var probe = UUID()
    @Local private var chosen = UUID()
    package init(store: AppStore, agent: Binding<String?>, label: String) {
        self.store = store
        _agent = agent
        self.label = label
    }

    package var body: some View {
        let person = agent.map { store.person(.agent($0)) }
        Button { open.toggle() } label: {
            HStack(spacing: 8) {
                if let person { Face(person, size: 20) }
                Text(person?.name ?? L.text("选一个"))
            }
        }
        .buttonStyle(.fieldChoice)
        .accessibilityLabel(label)
        .accessibilityValue(person?.name ?? "")
        .probedButton(label, id: probe) { open.toggle() }
        // Who is chosen, for a scenario to read: nothing else says what a form holds before it is saved.
        .probedButton("\(label)：\(person?.name ?? "")", id: chosen) { open.toggle() }
        .picker(isPresented: $open, width: 330) {
            AgentList(store: store, agent: agent) {
                agent = $0
                open = false
            }
        }
    }
}

/// The Agents alone, to pick one from: for a project's work, or a chat the steward drafts in none.
package struct AgentList: View {
    let store: AppStore
    let agent: String?
    let pick: (String) -> Void
    package init(store: AppStore, agent: String?, pick: @escaping (String) -> Void) {
        self.store = store
        self.agent = agent
        self.pick = pick
    }

    package var body: some View {
        ForEach(store.everyAgent, id: \.self) { one in
            OneRow(store: store, one: one, on: one.id == agent) { pick(one.id) }
        }
        if store.everyAgent.isEmpty { EmptyNote(L.text("还没有能选的人，先在设置里接入一个 Agent。")).padding(9) }
    }
}
