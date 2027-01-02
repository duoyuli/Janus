import Foundation
import JanusBase

/// A task or a chat as every list shows it (`ListedRecord`, `backend/crates/janus-holding/src/lists.rs`).
package struct RecordRow: Hashable, Identifiable {
    package let id: String
    package let owner: Owner
    package let title: String
    /// Who does it, the lead first.
    package let people: [Person]
    package let label: (String, Tone)
    /// How many things in the inbox are this one's.
    package let waiting: Int
    /// The words at the end of its row: what it waits for, how it stands, or when it last moved.
    package let time: String
    package let atWork: Bool
    /// Its project; nil for a temporary chat.
    package let project: String?
    package let projectName: String?
    package let origin: RunOrigin?
    /// Whether the server lets it be deleted now, and why not.
    package let delete: JSON
    package let createdAt: Double
    /// The folder it works in.
    package let folder: String
    /// What a chat's copy of the repository holds that its branch does not; nil with nothing.
    package let inCopy: InCopy?
    /// The work it handed out, which is listed nowhere else; nil when it never did.
    package let under: Under?
    let json: JSON

    /// How many files, and the row's hint with it in words.
    package struct InCopy: Equatable {
        package let files: Int
        package let hint: String
    }

    package struct Under {
        package let label: String
        package let records: [RecordRow]
        /// How many are not listed.
        package let more: Int
    }

    package init(_ j: JSON) {
        json = j
        id = j["id"].str
        owner = Owner(j["owner"].str)
        title = j["title"].str
        people = j["people"].array.map(Person.init)
        label = (j["label"]["text"].str, Tone(rawValue: j["label"]["tone"].str) ?? .gray)
        waiting = j["waiting"].int ?? 0
        time = j["time"].str
        atWork = j["atWork"].truthy
        project = j["project"].string
        projectName = j["projectName"].string
        origin = RunOrigin(j["origin"].str)
        delete = j["delete"]
        createdAt = j["createdAt"].double ?? 0
        folder = j["workdir"].str
        let copy = j["inCopy"]
        inCopy = copy.isNull ? nil : InCopy(files: copy["files"].int ?? 0, hint: copy["hint"].str)
        let u = j["under"]
        under = u.isNull ? nil : Under(label: u["label"].str, records: u["records"].array.map(RecordRow.init), more: u["more"].int ?? 0)
    }

    package static func == (a: RecordRow, b: RecordRow) -> Bool { a.json == b.json }
    package func hash(into hasher: inout Hasher) { hasher.combine(id) }
}

/// Everything the sidebar shows (`GET /api/sidebar`).
package struct SidebarView: Equatable {
    package struct Loops: Equatable {
        package let count: Int
        package let waiting: Int
        /// The words at the end of the row.
        package let line: String
    }

    /// A project with what was last done in it and what waits on the person.
    package struct Group: Equatable, Identifiable {
        package let id: String
        package let name: String
        package let waiting: Int
        package let working: Int
        /// Its Loops as one row; nil without any.
        package let loops: Loops?
        package let records: [RecordRow]
        /// How many are not listed.
        package let more: Int

        init(_ j: JSON) {
            id = j["id"].string ?? j["key"].str
            name = j["name"].string ?? j["label"].str
            waiting = j["waiting"].int ?? 0
            working = j["working"].int ?? 0
            let l = j["loops"]
            loops = l == .null ? nil : Loops(count: l["count"].int ?? 0, waiting: l["waiting"].int ?? 0, line: l["line"].str)
            records = j["records"].array.map(RecordRow.init)
            more = j["more"].int ?? 0
        }
    }

    /// A repository being cloned for a new project, or one that did not come.
    package struct Cloning: Equatable, Identifiable {
        package let id: String
        package let name: String
        package let path: String
        package let failed: Bool
        /// How far it is, in the server's words.
        package let line: String
        /// Why it did not come.
        package let why: String?

        init(_ j: JSON) {
            id = j["id"].str
            name = j["name"].str
            path = j["path"].str
            failed = j["state"].str == "failed"
            line = j["line"].str
            why = j["why"].string
        }
    }

    /// The changes the deletion of a project or a task kept, said until the person closes it.
    package struct Kept: Equatable, Identifiable {
        package let id: String
        /// How many patches and where, in the server's words.
        package let line: String
        package let files: [String]
        /// What to show in Finder: the one patch, else their folder.
        package let show: String
        package let keptAt: Int

        init(_ j: JSON) {
            id = j["id"].str
            line = j["line"].str
            files = j["files"].array.map(\.str)
            show = j["show"].str
            keptAt = j["keptAt"].int ?? 0
        }
    }

    package let cloning: [Cloning]
    package let kept: [Kept]
    /// In the person's order.
    package private(set) var projects: [Group]
    package let loose: [RecordRow]
    package let looseMore: Int
    /// What is left of projects removed before removing one deleted what was done in it; nil when
    /// nothing is.
    package let leftovers: Group?
    package let byState: [Group]
    /// The steps to the first result; nil once they are done or closed.
    package let getStarted: GetStarted?

    package init(_ j: JSON = .null) {
        cloning = j["cloning"].array.map(Cloning.init)
        kept = j["kept"].array.map(Kept.init)
        projects = j["projects"].array.map(Group.init)
        loose = j["loose"].array.map(RecordRow.init)
        looseMore = j["looseMore"].int ?? 0
        leftovers = j["leftovers"] == .null ? nil : Group(j["leftovers"])
        byState = j["byState"].array.map(Group.init)
        getStarted = GetStarted(j["getStarted"])
    }

    /// The same with the projects as `ids` has them; those it does not name, which came since, on top.
    package func ordered(_ ids: [String]) -> SidebarView {
        var view = self
        view.projects = projects.filter { !ids.contains($0.id) } + ids.compactMap { id in projects.first { $0.id == id } }
        return view
    }

    /// Every row it lists, wherever, each with the work it handed out after it.
    package var rows: [RecordRow] {
        (projects.flatMap(\.records) + loose + (leftovers?.records ?? [])).flatMap { [$0] + ($0.under?.records ?? []) }
    }
}

/// What the start page shows of what is about to start (`POST /api/start/draft`).
package struct StartDraft: Equatable {
    package struct Place: Equatable {
        package let folder: String
        package let branch: String?
        /// It works in a copy of the folder, not in the folder itself.
        package let copy: Bool
        package let line: String
    }

    package struct Uncommitted: Equatable {
        package let files: [String]
        package let line: String
        package let canCarry: Bool
    }

    /// An Agent out of quota when it was last used, and who would do instead.
    package struct Quota: Equatable, Identifiable {
        package let agent: String
        package let name: String
        package let members: [String]
        package let instead: String?
        package let insteadName: String
        package let line: String
        package let swappedLine: String
        package var id: String { agent }
    }

    package let whoName: String
    package let team: Bool
    /// Others can be picked to do it together with who does it.
    package let takesOthers: Bool
    package let place: Place?
    package let uncommitted: Uncommitted?
    package let controls: [Served.Session.Control]
    package let quota: [Quota]
    package let swap: [String: String]
    package let warnings: [String]
    package let problems: [Fix]
    let json: JSON

    package init(_ j: JSON) {
        json = j
        whoName = j["whoName"].str
        team = j["team"].truthy
        takesOthers = j["takesOthers"].truthy
        let p = j["place"]
        place = p == .null ? nil : Place(folder: p["folder"].str, branch: p["branch"].string, copy: p["copy"].truthy, line: p["line"].str)
        let u = j["uncommitted"]
        uncommitted = u == .null ? nil : Uncommitted(files: u["files"].strings, line: u["line"].str, canCarry: u["canCarry"].truthy)
        controls = j["controls"].array.map(Served.Session.Control.init)
        quota = j["quota"].array.map { q in
            Quota(agent: q["agent"]["id"].str, name: q["agent"]["name"].str, members: q["members"].strings, instead: q["instead"]["agent"].string,
                  insteadName: q["instead"]["name"].str, line: q["line"].str, swappedLine: q["swappedLine"].str)
        }
        swap = j["swap"].stringValues
        warnings = j["warnings"].strings
        problems = j["problems"].array.map(Fix.init)
    }

    package static func == (a: StartDraft, b: StartDraft) -> Bool { a.json == b.json }
}

extension JSON {
    /// An object whose values are strings.
    var stringValues: [String: String] {
        guard case .object(let o) = self else { return [:] }
        return o.compactMapValues(\.string)
    }
}
