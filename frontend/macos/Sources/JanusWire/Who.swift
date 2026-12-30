import Foundation
import JanusBase

// Who does a piece of work, as the server stores and takes it (`backend/crates/janus-model/src/who.rs`):
// one person, or several as a team.

/// One who works: a digital employee, or an Agent itself.
package enum One: Hashable {
    case employee(String)
    case agent(String)

    package var id: String {
        switch self { case .employee(let id), .agent(let id): id }
    }

    package init?(_ j: JSON) {
        if let id = j["employee"].string { self = .employee(id) } else if let id = j["agent"].string { self = .agent(id) } else { return nil }
    }

    package var json: JSON {
        switch self {
        case .employee(let id): ["employee": JSON(id)]
        case .agent(let id): ["agent": JSON(id)]
        }
    }
}

/// One person's place in a team.
package struct Seat: Hashable, Identifiable {
    package let who: One
    /// How many of them work at once; the lead is always one.
    package var clones: Int
    /// What an Agent itself is there for this time; empty leaves it to the lead.
    package var job: String
    package var id: One { who }

    package init(who: One, clones: Int = 1, job: String = "") {
        self.who = who
        self.clones = clones
        self.job = job
    }

    init?(_ j: JSON) {
        guard let who = One(j) else { return nil }
        self.init(who: who, clones: j["clones"].int ?? 1, job: j["job"].str)
    }

    var json: JSON {
        var j = who.json
        if clones > 1 { j["clones"] = JSON(clones) }
        if !job.isEmpty { j["job"] = JSON(job) }
        return j
    }
}

/// Several who work together: the lead, one of `seats`, and the rest.
package struct Crew: Hashable {
    /// Who leads it; nil while no one in it can.
    package var lead: One?
    package var seats: [Seat]
    /// The preset it was made from and changed for this once.
    package var preset: String?

    package init(lead: One?, seats: [Seat], preset: String? = nil) {
        self.lead = lead
        self.seats = seats
        self.preset = preset
    }

    package init(_ j: JSON) {
        self.init(lead: One(j["lead"]), seats: j["seats"].array.compactMap(Seat.init), preset: j["preset"].string)
    }

    package var json: JSON {
        var j: JSON = ["lead": lead?.json ?? .null, "seats": .array(seats.map(\.json))]
        if let preset { j["preset"] = JSON(preset) }
        return j
    }

    /// Everyone, the lead first.
    package var people: [Seat] { seats.filter { $0.who == lead } + seats.filter { $0.who != lead } }

    /// Everyone at work, each clone counted.
    package var sessions: Int { seats.reduce(0) { $0 + ($1.who == lead ? 1 : $1.clones) } }

    package func has(_ one: One) -> Bool { seats.contains { $0.who == one } }

    /// The same people, as many of each, under the same lead.
    package func same(_ other: Crew) -> Bool {
        lead == other.lead && Set(seats) == Set(other.seats)
    }
}

/// Who a piece of work goes to: one person, a preset, or a team put together for it.
package enum Who: Hashable {
    case one(One)
    case preset(String)
    case team(Crew)

    package init?(_ j: JSON) {
        if let one = One(j) { self = .one(one) } else if let id = j["preset"].string { self = .preset(id) } else if j["team"] != .null { self = .team(Crew(j["team"])) } else { return nil }
    }

    package var json: JSON {
        switch self {
        case .one(let one): one.json
        case .preset(let id): ["preset": JSON(id)]
        case .team(let crew): ["team": crew.json]
        }
    }

    /// The one person it is; nil for a team.
    package var one: One? { if case .one(let one) = self { one } else { nil } }
}

/// A project: a folder, the Agent its work goes to by default, and what everyone working in it is given
/// (`backend/crates/janus-library/src/project.rs`).
package struct Project: Hashable, Identifiable {
    package let id: String
    package let name: String
    package let path: String
    /// The Agent its work goes to where nobody else is picked (`who`); nil while it has none.
    package let agent: String?
    /// That Agent's name.
    package let whoName: String
    package let sharedContext: String
    package let aboutYou: Bool
    package let readCommits: Bool
    /// Who tidies its memory; nil follows `agent`.
    package let keeper: One?
    /// What keeps its work from starting, with what fixes each.
    package let problems: [Fix]
    /// The record as the server sent it, the editor's starting draft.
    package let json: JSON

    package init(_ j: JSON) {
        json = j
        id = j["id"].str
        name = j["name"].str
        path = j["path"].str
        agent = j["who"]["agent"].string
        whoName = j["whoName"].str
        sharedContext = j["sharedContext"].str
        aboutYou = j["aboutYou"].truthy
        readCommits = j["readCommits"].truthy
        keeper = One(j["keeper"])
        problems = j["problems"].array.map(Fix.init)
    }

    /// What saving it sends (`POST /api/setup/projects`), with `change` made.
    package func body(_ change: (inout JSON) -> Void) -> JSON {
        var b: JSON = ["id": JSON(id), "name": JSON(name), "path": JSON(path), "who": json["who"], "sharedContext": JSON(sharedContext),
                       "aboutYou": JSON(aboutYou), "readCommits": JSON(readCommits)]
        if json["keeper"] != .null { b["keeper"] = json["keeper"] }
        change(&b)
        return b
    }
}

/// A team kept to be used again, in any project (`backend/crates/janus-library/src/preset.rs`).
package struct Preset: Hashable, Identifiable {
    package let id: String
    package let name: String
    package let crew: Crew
    /// How many are in it and who leads, in words.
    package let line: String
    package let problems: [Fix]
    /// The projects whose work goes to it by default, by name.
    package let usedBy: [String]
    /// What deleting it does, for the confirmation.
    package let deleteNote: String

    package init(_ j: JSON) {
        id = j["id"].str
        name = j["name"].str
        crew = Crew(lead: One(j["lead"]), seats: j["seats"].array.compactMap(Seat.init))
        line = j["line"].str
        problems = j["problems"].array.map(Fix.init)
        usedBy = j["usedBy"].strings
        deleteNote = j["deleteNote"].str
    }
}

/// Something in the way, as the server words it, with the button and the settings pane that fix it.
package struct Fix: Hashable {
    package let text: String
    package let action: String?
    /// The settings pane's name (`AppStore.SettingsTab`); nil when none fixes it.
    package let tab: String?

    package init(_ j: JSON) {
        text = j["text"].str
        action = j["action"].string
        tab = j["tab"].string
    }
}
