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

    /// What they are for, under their name.
    package func duty(_ one: One) -> String {
        switch one {
        case .agent(let id): (agent(id)?["leadChoice"].truthy ?? true) ? L.text("Agent 本身，不带额外指令") : L.text("Agent 本身，不能当负责人")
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

    package func canLead(_ one: One) -> Bool {
        switch one {
        case .agent(let id): agent(id)?["leadChoice"].truthy ?? false
        case .employee(let id): employee(id)?.json["leadChoice"].truthy ?? false
        }
    }

    /// Everyone who may be picked: the Agents, then the digital employees, the ones most at work
    /// lately first.
    package var everyone: [One] { everyAgent + everyEmployee }
    package var everyAgent: [One] { agents.map { .agent($0["id"].str) } }
    package var everyEmployee: [One] {
        employees.filter { !$0.archived }
            .sorted { ($0.json["usage"]["runs30"].int ?? 0, $1.name) > ($1.json["usage"]["runs30"].int ?? 0, $0.name) }
            .map { .employee($0.id) }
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

    /// Who work goes to where nothing says otherwise: the first Agent that can work, else the first
    /// digital employee that can.
    package var anyone: Who? { everyone.first { unavailable($0) == nil }.map(Who.one) }
}

/// Changes to a team as it is put together. Whoever leads is kept while they are in it and can;
/// otherwise a digital employee who can takes it over, else an Agent itself.
extension AppStore {
    /// `crew` with `one` added, or taken out when in it.
    package func toggled(_ one: One, in crew: Crew) -> Crew {
        var crew = crew
        if crew.has(one) { crew.seats.removeAll { $0.who == one } } else { crew.seats.append(Seat(who: one)) }
        return settled(crew)
    }

    /// `crew` with a lead who is in it and can lead (nil when no one can), working alone.
    package func settled(_ crew: Crew) -> Crew {
        var crew = crew
        if crew.lead.map({ !crew.has($0) || !canLead($0) }) ?? true {
            let able = crew.seats.map(\.who).filter(canLead)
            crew.lead = able.first { if case .employee = $0 { true } else { false } } ?? able.first
        }
        for i in crew.seats.indices where crew.seats[i].who == crew.lead { crew.seats[i].clones = 1 }
        return crew
    }

    /// What work goes to with `crew`: the preset itself when it is one unchanged, the one person
    /// when it is one, else the team.
    package func who(_ crew: Crew) -> Who {
        if crew.sessions == 1, let one = crew.seats.first?.who { return .one(one) }
        if let id = crew.preset, let saved = preset(id), saved.crew.same(crew) { return .preset(id) }
        return .team(crew)
    }
}
