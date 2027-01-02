import Foundation
import JanusBase
import JanusState
import JanusWire

/// Who can do a piece of work, looked up by who they are: the Agents themselves and the digital
/// employees, as `GET /api/setup` says each can.
extension AppStore {
    package func person(_ one: One) -> Person {
        switch one {
        case .agent(let id):
            let a = agent(id)
            return Person(id: id, name: a?["name"].str ?? L.text("已删除的 Agent"), agentKind: a?["kind"].str ?? "")
        case .employee(let id):
            return employee(id)?.person ?? Person(id: id, name: L.text("已删除的数字员工"))
        }
    }

    /// Whether searching for `words` finds them.
    package func found(_ one: One, by words: String) -> Bool {
        if case .employee(let id) = one, let employee = employee(id) { return employee.found(by: words) }
        return [person(one).name, duty(one)].contains { $0.localizedCaseInsensitiveContains(words) }
    }

    /// What they are for, under their name.
    package func duty(_ one: One) -> String {
        switch one {
        case .agent(let id): agent(id)?["duty"].string ?? L.text("Agent 本身，不带额外指令")
        case .employee(let id): employee(id)?.duty ?? ""
        }
    }

    /// Why they can't work now; nil when they can.
    package func unavailable(_ one: One) -> String? {
        switch one {
        case .agent(let id): agent(id).map { $0["unavailable"].string } ?? L.text("已删除")
        case .employee(let id): employee(id).map(\.unavailable) ?? L.text("已删除")
        }
    }

    /// Why they cannot lead a team, in the server's words; nil when they can.
    private func leadNote(_ one: One) -> String? {
        switch one {
        case .agent(let id): agent(id)?["leadNote"].string
        case .employee(let id): employee(id)?.leadNote
        }
    }

    package func canLead(_ one: One) -> Bool { leads.contains(one) }

    /// Everyone who may be picked: the Agents, then the digital employees, in the server's order (the
    /// ones most at work lately first).
    package var everyone: [One] { everyAgent + everyEmployee }
    package var everyAgent: [One] { agents.map { .agent($0["id"].str) } }
    package var everyEmployee: [One] {
        employees.filter { !$0.archived }.map { .employee($0.id) }
    }

    /// The team `who` is; nil for one person, and for a preset that is gone.
    package func crew(_ who: Who) -> Crew? {
        switch who {
        case .one: nil
        case .preset(let id): preset(id)?.crew
        case .team(let crew): crew
        }
    }

    /// Everyone `who` is, the lead first, each once.
    package func people(_ who: Who) -> [Person] {
        if let one = who.one { return [person(one)] }
        return crew(who)?.people.map { person($0.who) } ?? []
    }

    /// What `who` is called: one person's name, a preset's, or a team put together.
    package func name(_ who: Who) -> String {
        switch who {
        case .one(let one): person(one).name
        case .preset(let id): preset(id)?.name ?? L.text("已删除的预设")
        case .team(let crew):
            crew.preset.flatMap(preset).map { L.text("\($0.name)（改过）") } ?? L.text("临时队伍")
        }
    }
}

/// Who may join a team, as the list that adds people shows them for the words searched for.
package struct TeamChoices: Equatable {
    /// One group of digital employees, those found in it.
    package struct Group: Equatable, Identifiable {
        /// Its name; empty for those in no group.
        package let id: String
        package let title: String
        package let people: [One]
        /// Everyone in a named group is here, so that they can be picked together.
        package let whole: Bool
    }

    package let agents: [One]
    package let groups: [Group]
    package var isEmpty: Bool { agents.isEmpty && groups.isEmpty }
}

extension AppStore {
    /// The Agents, then the digital employees by group, whom `words` find: a group's name finds all of it.
    package func teamChoices(_ words: String = "") -> TeamChoices {
        let words = words.trimmingCharacters(in: .whitespaces)
        let groups = teamGroups.compactMap { g -> TeamChoices.Group? in
            let everyone = g.employees.map { One.employee($0.id) }
            let named = !g.group.isEmpty && g.title.localizedCaseInsensitiveContains(words)
            let people = words.isEmpty || named ? everyone : everyone.filter { found($0, by: words) }
            guard !people.isEmpty else { return nil }
            return .init(id: g.group, title: g.title, people: people, whole: !g.group.isEmpty && people.count == everyone.count)
        }
        return TeamChoices(agents: everyAgent.filter { words.isEmpty || found($0, by: words) }, groups: groups)
    }
}

/// Changes to a team as it is put together. Whoever leads is kept while they are in it, also when they
/// can lead no more: who takes their place is the person's to say (`leadProblem`). Once they are out of
/// it, the first of those the server says can (`leads`) takes it over.
extension AppStore {
    /// `crew` with `one` added, or taken out when in it.
    package func toggled(_ one: One, in crew: Crew) -> Crew {
        var crew = crew
        if crew.has(one) { crew.seats.removeAll { $0.who == one } } else { crew.seats.append(Seat(who: one)) }
        return settled(crew)
    }

    /// Whether everyone of `people` who can work now is in `crew`; not when none of them can.
    package func all(_ people: [One], in crew: Crew) -> Bool {
        let able = people.filter { unavailable($0) == nil }
        return !able.isEmpty && able.allSatisfy(crew.has)
    }

    /// `crew` with all of `people` who can work now added, or all of them taken out when they are in
    /// already. Someone always stays: the lead where they must (`leadStays`), or when the team was only
    /// these people. Whoever was in it keeps their clones, their job and the lead.
    package func toggled(all people: [One], in crew: Crew, leadStays: Bool = false) -> Crew {
        var crew = crew
        if all(people, in: crew) {
            let onlyThem = crew.seats.allSatisfy { people.contains($0.who) }
            let stays = leadStays || onlyThem ? crew.lead ?? (onlyThem ? crew.seats.first?.who : nil) : nil
            crew.seats.removeAll { people.contains($0.who) && $0.who != stays }
        } else {
            crew.seats += people.filter { !crew.has($0) && unavailable($0) == nil }.map { Seat(who: $0) }
        }
        return settled(crew)
    }

    /// `crew` with a lead who is in it, working alone; nil when there was none and no one can. One
    /// person leads nobody: who leads is open again when others join.
    package func settled(_ crew: Crew) -> Crew {
        var crew = crew
        if crew.lead.map({ !crew.has($0) || (crew.seats.count == 1 && !canLead($0)) }) ?? true {
            crew.lead = leads.first(where: crew.has)
        }
        for i in crew.seats.indices where crew.seats[i].who == crew.lead { crew.seats[i].clones = 1 }
        return crew
    }

    /// Why no work can go to `crew` under its lead; nil when it can. Worked out here, for the person sees it as
    /// they put the team together: who can lead (`leads`) and why one cannot are the server's.
    package func leadProblem(_ crew: Crew) -> String? {
        guard let lead = crew.lead else { return L.text("队伍里要有一位能当负责人的") }
        return canLead(lead) ? nil : leadNote(lead) ?? unavailable(lead)
    }

    /// What work goes to with `crew`: the preset itself when it is one unchanged, the one person
    /// when it is one, else the team.
    package func who(_ crew: Crew) -> Who {
        if crew.sessions == 1, let one = crew.seats.first?.who { return .one(one) }
        if let id = crew.preset, let saved = preset(id), saved.crew.same(crew) { return .preset(id) }
        return .team(crew)
    }
}
