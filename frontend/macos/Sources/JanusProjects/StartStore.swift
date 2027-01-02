import Foundation
import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import Observation

/// What is about to start: where, who does it, what was written, and what the server says of it
/// (`POST /api/start/draft`). The start page shows and changes it; other pages set it
/// (`StartsWork`).
@Observable @MainActor
package final class StartStore: StartsWork {
    package let root: AppStore

    /// The page it is on: the project is set by it, or picked there.
    package private(set) var place: StartPlace = .anywhere
    /// The project picked where the page does not set one; nil for a temporary chat. The last one comes back.
    private var picked: String? = UserDefaults.janus.string(forKey: "janus.startProject") {
        didSet { UserDefaults.janus.set(picked, forKey: "janus.startProject") }
    }
    /// A temporary chat was picked where the page does not set a project.
    private var pickedLoose = false
    /// Who was picked for this once; nil follows the project, or whoever the last temporary chat was with.
    private var pickedWho: Who?
    private var lastChat: One? = One(remembered: UserDefaults.janus.string(forKey: "janus.lastChat") ?? "") {
        didSet { UserDefaults.janus.set(lastChat?.remembered, forKey: "janus.lastChat") }
    }

    /// How often the page was set to someone from elsewhere: each time the caret goes to its box, on
    /// the page already shown too.
    package private(set) var prepared = 0
    /// What is written so far, and the images pasted with it.
    package var text = "" { didSet { if text != oldValue { suggest() } } }
    /// Where the caret is in it, and what the page offers for the word there.
    package var caret: DraftCaret?
    package private(set) var suggestions: Served.Session.Suggestions?
    @ObservationIgnored private var suggesting: Task<Void, Never>?
    package var images: [PastedImage] = []
    /// The session's controls picked for one person (the model, the effort, the mode), by id.
    package var controls: [String: String] = [:]
    /// Whether a team takes what was not committed along into its copy.
    package var carry = true
    /// Who stands in for an Agent out of quota, as the person left it; nil takes what the server suggests.
    package var swap: [String: String]?
    /// What the server says of all that.
    package private(set) var draft: StartDraft?
    /// What it was said of (`body`): what is picked since is not in it yet.
    private var drafted: JSON?
    /// `draft`, once it is about what is picked now; nil while the page still shows what was said before.
    package var current: StartDraft? { drafted == body ? draft : nil }
    package private(set) var starting = false
    /// The chat with 招聘顾问 opened from this page, and the page as it was left.
    struct Recruiting {
        let chat: String, place: StartPlace, project: String?, who: Who?
    }
    var recruiting: Recruiting?

    package init(root: AppStore) { self.root = root }

    // MARK: Where and who

    /// Where it starts: a project, or nil for a temporary chat.
    package var project: Project? {
        switch place {
        case .project(let id): root.project(id)
        case .loose: nil
        case .anywhere: pickedLoose ? nil : picked.flatMap(root.project) ?? root.defaultProject.flatMap(root.project)
        }
    }

    /// Who it goes to: who was picked while they are still there, else the project's own. A loose
    /// chat is with one person only: the last one's, else whom the server says.
    package var who: Who? {
        if let project {
            if let pickedWho, there(pickedWho) { return pickedWho }
            return project.agent.map { .one(.agent($0)) }
        }
        if let one = pickedWho?.one, there(.one(one)) { return .one(one) }
        return lastChat.map(Who.one).flatMap { there($0) && root.unavailable($0.one!) == nil ? $0 : nil } ?? root.defaultAgent.map { .one(.agent($0)) }
    }

    private func there(_ who: Who) -> Bool {
        switch who {
        case .one(.agent(let id)): root.agent(id) != nil
        case .one(.employee(let id)): root.employee(id).map { !$0.archived } ?? false
        case .preset(let id): root.preset(id) != nil
        case .team(let crew): !crew.seats.isEmpty
        }
    }

    /// The team it goes to; a preset's people say which they are from, so that a change made here for this
    /// once is one of that preset.
    package var team: Crew? {
        var crew = who.flatMap(root.crew)
        if case .preset(let id)? = who { crew?.preset = id }
        return crew
    }

    package func pick(_ who: Who) {
        if let one = who.one, project == nil { lastChat = one }
        pickedWho = who
        controls = [:]
        swap = nil
    }

    /// The team was changed in place. Who stands in was settled for the Agents its people are on: another
    /// lead, or a word on what someone is there for, changes none of that.
    package func pick(_ crew: Crew) {
        let before = team?.seats.map(\.who) ?? who?.one.map { [$0] } ?? []
        let settled = Set(before) == Set(crew.seats.map(\.who)) ? swap : nil
        pick(root.who(crew))
        swap = settled
    }

    /// Work in `id`, or in no project; who it goes to follows.
    package func pick(project id: String?) {
        picked = id ?? picked
        pickedLoose = id == nil
        pickedWho = nil
        controls = [:]
        swap = nil
    }

    /// The page shows `place`. What was written stays; who it goes to follows the project again.
    package func enter(_ place: StartPlace) {
        guard place != self.place else { return }
        self.place = place
        pickedWho = nil
        controls = [:]
        swap = nil
    }

    /// The team put together on the page was kept as preset `id`: it goes to that from here on.
    package func kept(_ crew: Crew, as id: String) {
        if case .team(let now)? = who, now.same(crew) { pickedWho = .preset(id) }
    }

    // MARK: What the server says

    /// What is about to start, as the draft and the start itself read it.
    package var body: JSON {
        var b: JSON = [:]
        if let who { b["who"] = who.json }
        if let project { b["project"] = JSON(project.id) }
        if who?.one != nil, !controls.isEmpty { b["controls"] = .object(controls.mapValues { JSON($0) }) }
        if let swap { b["swap"] = .object(swap.mapValues { JSON($0) }) }
        return b
    }

    /// How everything else stands, as far as where this one works depends on it.
    var others: JSON { .array(root.sidebar.projects.flatMap(\.records).map { [JSON($0.id), JSON($0.label.0), JSON($0.atWork)] }) }

    package func readDraft() async {
        let body = body
        let read = try? await root.api.post("/api/start/draft", body)
        guard !Task.isCancelled, let read else { return }
        take(read, of: body)
    }

    /// Ask what is offered for what is written (`POST /api/start/suggest`), a moment after the person stops
    /// typing: the files of the project, so nothing without one.
    package func suggest() {
        suggesting?.cancel()
        guard let project = project?.id, !text.isEmpty else { suggestions = nil; return }
        let (before, after) = DraftCaret.cut(text, at: caret)
        suggesting = Task {
            try? await Task.sleep(for: .milliseconds(120))
            guard !Task.isCancelled else { return }
            let j = try? await root.api.post("/api/start/suggest", ["project": JSON(project), "draft": JSON(before), "after": JSON(after)])
            guard !Task.isCancelled else { return }
            if let j { take(offered: j, before: before, after: after) } else { suggestions = nil }
        }
    }

    /// `offered` is what the server offers for the draft with the caret between `before` and `after`.
    func take(offered: JSON, before: String, after: String) { suggestions = Served.Session.Suggestions(offered, before: before, after: after) }

    /// `read` is what the server says of `body`.
    func take(_ read: JSON, of body: JSON) {
        draft = StartDraft(read)
        drafted = body
    }

    /// Why it can't start as it stands, nil when it can: what is left to pick or write here, and
    /// what the server says of the rest.
    package var hindrance: String? {
        if let team, team.lead == nil { return root.leadProblem(team) }
        if let problem = draft?.problems.first { return problem.text }
        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && images.isEmpty { return L.text("先写下想做的事") }
        return nil
    }

    // MARK: Starting

    package func start() async {
        guard who != nil, hindrance == nil, !starting else { return }
        starting = true
        defer { starting = false }
        // Sent right after a pick: what the server said before it was about someone or somewhere else.
        if drafted != body {
            await readDraft()
            guard who != nil, hindrance == nil else { return }
        }
        var body = body
        let draft = current
        body["text"] = JSON(text)
        body["images"] = .array(images.map(\.json))
        if let u = draft?.uncommitted, u.canCarry { body["carry"] = JSON(carry) }
        // As shown: a stand-in the page never mentioned is not used.
        if let shown = draft?.swap { body["swap"] = .object(shown.mapValues { JSON($0) }) }
        guard await send(body, images: !images.isEmpty) != nil else { return }
        started()
    }

    /// What was put together here is under way: the page is empty again, and nobody recruited
    /// later joins it.
    func started() {
        if recruiting?.place == place { recruiting = nil }
        text = ""
        images = []
        controls = [:]
        swap = nil
        carry = true
        pickedWho = nil
    }

    package func chat(with one: One) async {
        lastChat = one
        _ = await send(["who": Who.one(one).json], images: false)
    }

    package func recruit(with one: One) async {
        let from = (place: place, project: project?.id, who: pickedWho)
        guard let id = await send(["who": Who.one(one).json], images: false) else { return }
        recruiting = Recruiting(chat: id, place: from.place, project: from.project, who: from.who)
        // What it is wanted for, to go on from; the person sends it.
        let wanted = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !wanted.isEmpty, let run = root.run, run.id == id, (run.sessionDrafts[.member("lead")] ?? "").isEmpty {
            run.sessionDrafts[.member("lead")] = L.text("我想做的事：\(wanted)\n现有的数字员工里没有合适的，帮我看看缺什么人。")
        }
    }

    package func recruits(_ id: String) -> Bool { recruiting?.chat == id }

    package func join(_ ids: [String]) {
        guard let from = recruiting else { return }
        recruiting = nil
        root.open(.start(from.place))
        enter(from.place)
        if from.place == .anywhere { pick(project: from.project) }
        pickedWho = from.who
        let new = ids.map(One.employee)
        guard project != nil else {
            if let one = new.first { pick(.one(one)) }
            return
        }
        var crew = team ?? Crew(lead: nil, seats: who?.one.map { [Seat(who: $0)] } ?? [])
        crew.seats += new.filter { !crew.has($0) }.map { Seat(who: $0) }
        pick(root.settled(crew))
    }

    package func prepare(_ who: Who, in project: String?) {
        prepared += 1
        if let project { root.open(.start(.project(project))) } else { root.open(.start(.anywhere)) }
        enter(project.map(StartPlace.project) ?? .anywhere)
        // A team works in a project: the temporary chat picked there last is not for it.
        if who.one == nil { pickedLoose = false }
        pick(who)
    }

    /// The id of what it started, shown now; nil when it did not start.
    private func send(_ body: JSON, images: Bool) async -> String? {
        do {
            let r = try await root.api.post("/api/start", body, timeout: images ? 120 : nil)
            await root.loadRuns()
            root.open(.record(r["id"].str, Owner(r["owner"].str)))
            return r["id"].str
        } catch {
            root.fail(error, context: L.text("没有开始"))
            return nil
        }
    }
}

extension One {
    /// As kept between launches: the kind and the id.
    init?(remembered s: String) {
        let parts = s.split(separator: ":", maxSplits: 1).map(String.init)
        guard parts.count == 2 else { return nil }
        self = parts[0] == "agent" ? .agent(parts[1]) : .employee(parts[1])
    }

    var remembered: String {
        switch self {
        case .agent(let id): "agent:\(id)"
        case .employee(let id): "employee:\(id)"
        }
    }
}
