import Foundation
import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// Starting a chat: the new-chat page's choices, the projects it offers, and the request.
// @project-doc docs/domains/20261120-chats.md#chat_app
@Observable @MainActor
package final class ChatsStore {
    let root: AppStore
    let api: API

    /// Who a new chat is with (`ChatWith`). The last one picked comes back.
    package var chatWith = ChatWith(UserDefaults.janus.string(forKey: "janus.chatWith") ?? "") {
        didSet {
            UserDefaults.janus.set(chatWith.stored, forKey: "janus.chatWith")
            if chatWith != oldValue { chatPicks = [:] }
        }
    }
    /// The session controls picked for a new chat, by control id (the model and the effort by
    /// theirs): its session opens with them. Not remembered, and dropped when who changes.
    package var chatPicks: [String: String] = [:]
    /// Those controls at the values the chat would start with, as the server labels them
    /// (`POST /api/chats/draft`).
    package var chatControls: [Served.Session.Control] = []
    /// What the new-chat page has typed so far, and the images pasted with it.
    package var chatDraft = ""
    package var chatImages: [PastedImage] = []
    /// The project a new chat will work in; empty for a directory of its own. Not remembered: a
    /// new chat has none unless it comes from a team or a chat in a project.
    package var chatProject = ""
    /// What the server says of `chatProject` (`GET /api/chats/project`), once it has.
    package var chatProjectNote: JSON?
    /// The projects the new-chat page offers (`GET /api/chats/projects`).
    package var chatProjects: [JSON] = []
    package init(root: AppStore) {
        self.root = root
        api = root.api
    }

    /// Who a new chat is with: the one picked last if it can still run, otherwise the first Agent
    /// that can, otherwise the first digital employee that can.
    package var chatPick: ChatWith {
        switch chatWith {
        case .agent(let id) where root.agents.contains(where: { $0["id"].str == id && $0["unavailable"].string == nil }): return chatWith
        case .employee(let id) where root.employee(id)?.unavailable == nil && root.employee(id) != nil: return chatWith
        default: break
        }
        if let c = root.agents.first(where: { $0["unavailable"].string == nil }) { return .agent(c["id"].str) }
        if let employee = root.employees.first(where: { $0.unavailable == nil }) { return .employee(employee.id) }
        return .none
    }

    /// What the new-chat page calls `with`, and the permission mode it starts on.
    package func chatLabel(_ with: ChatWith) -> (name: String, permission: String) {
        switch with {
        case .agent(let id):
            let c = root.agents.first { $0["id"].str == id }
            return (c?["name"].str ?? "", c?["permLabel"].str ?? "")
        case .employee(let id):
            let found = root.employee(id)
            return (found?.name ?? "", found?.json["permLabel"].str ?? "")
        case .none:
            return ("", "")
        }
    }

    /// Read the projects the new-chat page offers.
    func loadChatProjects() async {
        await root.refresh(self, \.chatProjects, "/api/chats/projects", context: L.text("读取项目失败")) { $0["projects"].array }
    }

    /// Work in project `path` (empty: a directory of the chat's own), and read what the
    /// server says of it.
    package func useChatProject(_ path: String) async {
        chatProject = path
        chatProjectNote = nil
        guard !path.isEmpty else { return }
        do {
            let note = try await api.get("/api/chats/project?path=\(API.q(path))")
            if chatProject == path { chatProjectNote = note }
        } catch {
            if chatProject == path { chatProject = "" }
            root.fail(error)
        }
    }

    /// Open the new-chat page set to work in project `path` (a team's folder, or a chat's).
    package func chatIn(_ path: String) {
        root.open(.newChat)
        Task { await useChatProject(path) }
    }

    /// Read the controls the new chat would start with, at the values picked so far.
    func loadChatControls() async {
        guard let body = chatBody() else { chatControls = []; return }
        let r = try? await api.post("/api/chats/draft", body)
        guard !Task.isCancelled else { return }
        chatControls = r?["controls"].array.map(Served.Session.Control.init) ?? []
    }

    /// Start the chat the new-chat page describes with what was typed, and open it.
    package func startChat() async {
        guard var body = chatBody() else { return }
        body["text"] = JSON(chatDraft)
        body["images"] = .array(chatImages.map(\.json))
        if !chatProject.isEmpty { body["project"] = JSON(chatProject) }
        guard let id = await postChat(body, images: !chatImages.isEmpty) else { return }
        chatDraft = ""
        chatImages = []
        chatProject = ""
        chatProjectNote = nil
        chatPicks = [:]
        root.open(.solo(id))
    }

    /// Who the new chat is with and the controls picked for it, as `POST /api/chats` and its
    /// draft read them; nil when there is no one to talk with.
    private func chatBody() -> JSON? {
        var body: JSON = ["controls": .object(chatPicks.mapValues { JSON($0) })]
        switch chatPick {
        case .agent(let id): body["agent"] = JSON(id)
        case .employee(let id): body["employee"] = JSON(id)
        case .none: return nil
        }
        return body
    }

    /// Try digital employee `employee` in a chat of its own: open it at once, the person writes first.
    package func tryChat(employee: String) async {
        chatWith = .employee(employee)
        if let id = await postChat(["employee": JSON(employee)], images: false) { root.open(.solo(id)) }
    }

    private func postChat(_ body: JSON, images: Bool) async -> String? {
        do {
            let r = try await api.post("/api/chats", body, timeout: images ? 120 : nil)
            await root.loadRuns()
            return r["id"].str
        } catch {
            root.fail(error, context: L.text("开始对话失败"))
            return nil
        }
    }
}

/// Pages other than the new-chat page start a chat with a digital employee through the root
/// (`AppStore.startsChats`): the chats' store remembers who it was with.
extension ChatsStore: StartsChats {}
