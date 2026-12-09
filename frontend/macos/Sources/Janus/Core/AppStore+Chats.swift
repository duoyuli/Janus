import Foundation

/// Who a new chat is with: an Agent itself (a connection's id) or a digital employee. Kept in the
/// app's settings as `agent:<id>` or `employee:<id>`.
enum ChatWith: Equatable {
    case agent(String)
    case employee(String)
    case none

    init(_ stored: String) {
        if stored.hasPrefix("agent:") { self = .agent(String(stored.dropFirst(6))) }
        else if stored.hasPrefix("employee:") { self = .employee(String(stored.dropFirst(9))) }
        else { self = .none }
    }

    var stored: String {
        switch self {
        case .agent(let id): "agent:\(id)"
        case .employee(let id): "employee:\(id)"
        case .none: ""
        }
    }
}

/// Starting a chat: the new-chat page's choices, the projects it offers, and the request.
// @project-doc docs/domains/20261120-chats.md#chat_app
extension AppStore {
    /// Who a new chat is with: the one picked last if it can still run, otherwise the first Agent
    /// that can, otherwise the first digital employee that can.
    var chatPick: ChatWith {
        switch chatWith {
        case .agent(let id) where connections.contains(where: { $0["id"].str == id && $0["unavailable"].string == nil }): return chatWith
        case .employee(let id) where employee(id)?.unavailable == nil && employee(id) != nil: return chatWith
        default: break
        }
        if let c = connections.first(where: { $0["unavailable"].string == nil }) { return .agent(c["id"].str) }
        if let r = employees.first(where: { $0.unavailable == nil }) { return .employee(r.id) }
        return .none
    }

    /// What the new-chat page calls `with`, and the permission mode it starts on.
    func chatLabel(_ with: ChatWith) -> (name: String, permission: String) {
        switch with {
        case .agent(let id):
            let c = connections.first { $0["id"].str == id }
            return (c?["name"].str ?? "", c?["permLabel"].str ?? "")
        case .employee(let id):
            let r = employee(id)
            return (r?.name ?? "", r?.json["permLabel"].str ?? "")
        case .none:
            return ("", "")
        }
    }

    /// Read the projects the new-chat page offers.
    func loadChatProjects() async {
        if let r = try? await api.get("/api/chats/projects") { chatProjects = r["projects"].array }
    }

    /// Work in project `path` (empty: a directory of the chat's own), and read what the
    /// server says of it.
    func useChatProject(_ path: String) async {
        chatProject = path
        chatProjectNote = nil
        guard !path.isEmpty else { return }
        do {
            let note = try await api.get("/api/chats/project?path=\(API.q(path))")
            if chatProject == path { chatProjectNote = note }
        } catch {
            if chatProject == path { chatProject = "" }
            fail(error)
        }
    }

    /// Open the new-chat page set to work in project `path` (a workspace's folder, or a chat's).
    func chatIn(_ path: String) {
        open(.chats)
        Task { await useChatProject(path) }
    }

    /// Read the controls the new chat would start with, at the values picked so far.
    func loadChatControls() async {
        guard let body = chatBody() else { chatControls = []; return }
        let r = try? await api.post("/api/chats/draft", body)
        guard !Task.isCancelled else { return }
        chatControls = r?["controls"].array.map(Conversation.Control.init) ?? []
    }

    /// Start the chat the new-chat page describes with what was typed, and open it.
    func startChat() async {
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
        open(.run(id))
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
    func tryChat(employee: String) async {
        chatWith = .employee(employee)
        if let id = await postChat(["employee": JSON(employee)], images: false) { open(.run(id)) }
    }

    private func postChat(_ body: JSON, images: Bool) async -> String? {
        do {
            let r = try await api.post("/api/chats", body, timeout: images ? 120 : nil)
            await loadRuns()
            return r["id"].str
        } catch {
            fail(error, context: L.text("开始对话失败"))
            return nil
        }
    }
}
