import Foundation

/// Who a new chat is with: an Agent itself (a connection's id) or a digital employee. Kept in the
/// app's settings as `agent:<id>` or `role:<id>`.
enum ChatWith: Equatable {
    case agent(String)
    case role(String)
    case none

    init(_ stored: String) {
        if stored.hasPrefix("agent:") { self = .agent(String(stored.dropFirst(6))) }
        else if stored.hasPrefix("role:") { self = .role(String(stored.dropFirst(5))) }
        else { self = .none }
    }

    var stored: String {
        switch self {
        case .agent(let id): "agent:\(id)"
        case .role(let id): "role:\(id)"
        case .none: ""
        }
    }
}

/// Starting a chat: the new-chat page's choices, the project folders it offers, and the request.
// @project-doc docs/domains/20261120-chats.md#chat_app
extension AppStore {
    /// Who a new chat is with: the one picked last if it can still run, otherwise the first Agent
    /// that can, otherwise the first digital employee that can.
    var chatPick: ChatWith {
        switch chatWith {
        case .agent(let id) where connections.contains(where: { $0["id"].str == id && $0["unavailable"].string == nil }): return chatWith
        case .role(let id) where role(id)?.unavailable == nil && role(id) != nil: return chatWith
        default: break
        }
        if let c = connections.first(where: { $0["unavailable"].string == nil }) { return .agent(c["id"].str) }
        if let r = roles.first(where: { $0.unavailable == nil }) { return .role(r.id) }
        return .none
    }

    /// What the new-chat page calls `with`, and the permission mode it starts on.
    func chatLabel(_ with: ChatWith) -> (name: String, permission: String) {
        switch with {
        case .agent(let id):
            let c = connections.first { $0["id"].str == id }
            return (c?["name"].str ?? "", c?["permLabel"].str ?? "")
        case .role(let id):
            let r = role(id)
            return (r?.name ?? "", r?.json["permLabel"].str ?? "")
        case .none:
            return ("", "")
        }
    }

    /// Read the project folders the new-chat page offers.
    func loadChatFolders() async {
        if let r = try? await api.get("/api/chats/folders") { chatFolders = r["folders"].array }
    }

    /// Work in project folder `path` (empty: a directory of the chat's own), and read what the
    /// server says of it.
    func useChatFolder(_ path: String) async {
        chatFolder = path
        chatFolderNote = nil
        guard !path.isEmpty else { return }
        do {
            let note = try await api.get("/api/chats/folder?path=\(API.q(path))")
            if chatFolder == path { chatFolderNote = note }
        } catch {
            if chatFolder == path { chatFolder = "" }
            show(error.localizedDescription)
        }
    }

    /// Open the new-chat page set to work in folder `path` (a workspace's, or a project chat's).
    func chatIn(_ path: String) {
        open(.chats)
        Task { await useChatFolder(path) }
    }

    /// Start the chat the new-chat page describes with what was typed, and open it.
    func startChat() async {
        var body: JSON = ["text": JSON(chatDraft), "images": .array(chatImages.map(\.json))]
        switch chatPick {
        case .agent(let id): body["agent"] = JSON(id)
        case .role(let id): body["role"] = JSON(id)
        case .none: return
        }
        if !chatFolder.isEmpty { body["folder"] = JSON(chatFolder) }
        guard let id = await postChat(body, images: !chatImages.isEmpty) else { return }
        chatDraft = ""
        chatImages = []
        chatFolder = ""
        chatFolderNote = nil
        open(.run(id))
    }

    /// Try digital employee `role` in a chat of its own: open it at once, the person writes first.
    func tryChat(role: String) async {
        chatWith = .role(role)
        if let id = await postChat(["role": JSON(role)], images: false) { open(.run(id)) }
    }

    private func postChat(_ body: JSON, images: Bool) async -> String? {
        do {
            let r = try await api.post("/api/chats", body, timeout: images ? 120 : nil)
            await loadRuns()
            return r["id"].str
        } catch {
            show(L.text("开始对话失败：\(error.localizedDescription)"))
            return nil
        }
    }
}
