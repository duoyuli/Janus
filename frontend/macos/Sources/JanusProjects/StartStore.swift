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
// @project-doc docs/architecture/20261031-frontend.md#stores
@Observable @MainActor
package final class StartStore: StartsWork {
    package let root: AppStore

    /// The page it is on: the project is set by it, or picked there.
    package private(set) var place: StartPlace = .anywhere
    /// The project picked where the page does not set one; nil for a loose chat. The last one comes back.
    private var picked: String? = UserDefaults.janus.string(forKey: "janus.startProject") {
        didSet { UserDefaults.janus.set(picked, forKey: "janus.startProject") }
    }
    /// A loose chat was picked where the page does not set a project.
    private var pickedLoose = false
    /// Who was picked for this once; nil follows the project, or whoever the last loose chat was with.
    private var pickedWho: Who?
    private var lastChat: One? = One(remembered: UserDefaults.janus.string(forKey: "janus.lastChat") ?? "") {
        didSet { UserDefaults.janus.set(lastChat?.remembered, forKey: "janus.lastChat") }
    }

    /// What is written so far, and the images pasted with it.
    package var text = ""
    package var images: [PastedImage] = []
    /// The session's controls picked for one person (the model, the effort, the mode), by id.
    package var controls: [String: String] = [:]
    /// Whether a team takes what was not committed along into its copy.
    package var carry = true
    /// Who stands in for an Agent out of quota, as the person left it; nil takes what the server suggests.
    package var swap: [String: String]?
    /// What the server says of all that.
    package private(set) var draft: StartDraft?
    package private(set) var starting = false

    package init(root: AppStore) { self.root = root }

    // MARK: Where and who

    /// Where it starts: a project, or nil for a loose chat.
    package var project: Project? {
        switch place {
        case .project(let id): root.project(id)
        case .loose: nil
        case .anywhere: pickedLoose ? nil : picked.flatMap(root.project) ?? root.projects.first
        }
    }

    /// Who it goes to: who was picked while they are still there, else the project's own, else
    /// whoever can work. A loose chat is with one person only.
    package var who: Who? {
        if let project {
            if let pickedWho, there(pickedWho) { return pickedWho }
            return project.who.flatMap { there($0) ? $0 : nil } ?? root.anyone
        }
        if let one = pickedWho?.one, there(.one(one)) { return .one(one) }
        return lastChat.map(Who.one).flatMap { there($0) && root.unavailable($0.one!) == nil ? $0 : nil } ?? root.anyone
    }

    private func there(_ who: Who) -> Bool {
        switch who {
        case .one(.agent(let id)): root.agent(id) != nil
        case .one(.employee(let id)): root.employee(id).map { !$0.archived } ?? false
        case .preset(let id): root.preset(id) != nil
        case .team(let crew): !crew.seats.isEmpty
        }
    }

    package var team: Crew? { who.flatMap(root.crew) }

    package func pick(_ who: Who) {
        if let one = who.one, project == nil { lastChat = one }
        pickedWho = who
        controls = [:]
        swap = nil
    }

    package func pick(_ crew: Crew) { pick(root.who(crew)) }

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

    /// What is about to start, as the draft and the start itself read it; nil while there is no one to do it.
    package var body: JSON? {
        guard let who else { return nil }
        var b: JSON = ["who": who.json]
        if let project { b["project"] = JSON(project.id) }
        if who.one != nil, !controls.isEmpty { b["controls"] = .object(controls.mapValues { JSON($0) }) }
        if let swap { b["swap"] = .object(swap.mapValues { JSON($0) }) }
        return b
    }

    package func readDraft() async {
        guard let body else { draft = nil; return }
        let read = try? await root.api.post("/api/start/draft", body)
        guard !Task.isCancelled, let read else { return }
        draft = StartDraft(read)
    }

    /// Why it can't start as it stands; nil when it can.
    package var hindrance: String? {
        guard who != nil else { return L.text("先在设置里接入一个 Agent") }
        if let team, team.lead == nil { return L.text("队伍里要有一位能当负责人的") }
        if let problem = draft?.problems.first { return problem.text }
        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && images.isEmpty { return L.text("先写下想做的事") }
        return nil
    }

    // MARK: Starting

    package func start() async {
        guard var body, hindrance == nil, !starting else { return }
        starting = true
        defer { starting = false }
        body["text"] = JSON(text)
        body["images"] = .array(images.map(\.json))
        if let u = draft?.uncommitted, u.canCarry { body["carry"] = JSON(carry) }
        // As shown: a stand-in the page never mentioned is not used.
        if let shown = draft?.swap { body["swap"] = .object(shown.mapValues { JSON($0) }) }
        guard await send(body, images: !images.isEmpty) else { return }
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

    package func prepare(_ who: Who, in project: String?) {
        if let project { root.open(.start(.project(project))) } else { root.open(.start(.anywhere)) }
        enter(project.map(StartPlace.project) ?? .anywhere)
        pick(who)
    }

    private func send(_ body: JSON, images: Bool) async -> Bool {
        do {
            let r = try await root.api.post("/api/start", body, timeout: images ? 120 : nil)
            await root.loadRuns()
            root.open(.record(r["id"].str, Owner(r["owner"].str)))
            return true
        } catch {
            root.fail(error, context: L.text("没有开始"))
            return false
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
