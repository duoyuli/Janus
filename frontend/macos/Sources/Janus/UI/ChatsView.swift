import AppKit
import SwiftUI

/// Start a chat: one box to write in. The title names who it is with ("和 … 对话", the last Agent
/// or digital employee picked) and picks someone else; the line in the box is the session's
/// settings it starts with, as under a chat's box; under the box, a project folder to work in
/// (the person's own, edited in place) instead of a directory of its own. Sending starts the chat
/// with what was written as its first message.
/// A chat is a run of its own kind (docs/domains/20261120-chats.md): its page is `ChatView`.
// @project-doc docs/domains/20261120-chats.md#chat_app
struct ChatsView: View {
    let store: AppStore
    @Local private var starting = false
    private var sendKey: SendKey { SendKeySetting.shared.value }

    var body: some View {
        let pick = store.chatPick
        let (name, permission) = store.chatLabel(pick)
        let empty = store.chatDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && store.chatImages.isEmpty
        GeometryReader { page in
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if pick == .none {
                        Text(L.text("新对话")).font(.system(size: 26, weight: .semibold))
                        Note(text: L.text("还没有能用的 Agent。"), tone: .amber) {} actions: {
                            Button(L.text("打开 Agent 设置")) { store.openSettings(.agents) }
                        }
                    } else {
                        heading(pick, name: name)
                        Text(L.text("一对一聊，不用建团队和看板。")).font(.system(size: 13)).foregroundStyle(.secondary)
                        guide(wide: page.size.width >= 640).padding(.top, 6).padding(.bottom, 8)
                    }
                    Composer(text: Binding(get: { store.chatDraft }, set: { store.chatDraft = $0 }),
                             images: Binding(get: { store.chatImages }, set: { store.chatImages = $0 }),
                             placeholder: name.isEmpty ? L.text("想做什么？") : L.text("想让 \(name) 做什么？"),
                             disabled: starting, minHeight: 66, focusOnAppear: true, large: true) { start(empty) } footer: {
                        // Always one row, 发送 at its end: when the settings do not fit (a narrow
                        // window), they scroll sideways instead of wrapping.
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: 2) {
                                settings(permission)
                                Spacer(minLength: 10)
                                send(pick, empty: empty)
                            }
                            HStack(spacing: 10) {
                                ScrollView(.horizontal, showsIndicators: false) { HStack(spacing: 2) { settings(permission) } }
                                send(pick, empty: empty)
                            }
                        }
                    }
                    // Under the box, lined up with what is typed in it.
                    folderMenu.padding(.leading, 13)
                    if let note = store.chatFolderNote, !store.chatFolder.isEmpty {
                        Text(verbatim: note["line"].str).font(.system(size: 12)).foregroundStyle(.secondary)
                            .padding(.leading, 19)
                        ForEach(note["warnings"].strings, id: \.self) { w in Note(text: w, tone: .amber) {} actions: {} }
                    }
                }
                // A little above the middle of the page, where the eye lands; it stays put when the
                // folder's note shows under it.
                .padding(.horizontal, 24).padding(.bottom, 24)
                .padding(.top, max(24, page.size.height * 0.18))
                .frame(maxWidth: 728, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
        }
        .navigationTitle(L.text("新对话"))
        .task { await store.loadChatFolders() }
        // The controls follow who it is with, the picks, and the Agent's options once it is checked.
        .task(id: "\(pick.stored)|\(store.chatPicks.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" })|\(permission)") { await store.loadChatControls() }
    }

    /// Where the chat works: no project (a directory of its own), a recent one, or one picked.
    private var folderMenu: some View {
        let current = store.chatFolders.first { $0["path"].str == store.chatFolder }
        let label = store.chatFolder.isEmpty ? L.text("选项目") : current?["name"].str ?? URL(fileURLWithPath: store.chatFolder).lastPathComponent
        return Menu {
            Button { Task { await store.useChatFolder("") } } label: {
                choice(L.text("不选项目"), on: store.chatFolder.isEmpty)
            }
            if !store.chatFolders.isEmpty {
                Section(L.text("最近的项目")) {
                    ForEach(store.chatFolders, id: \.self) { f in
                        Button { Task { await store.useChatFolder(f["path"].str) } } label: {
                            choice(f["name"].str, on: f["path"].str == store.chatFolder)
                        }
                        .help(f["path"].str)
                    }
                }
            }
            Divider()
            Button(L.text("选择文件夹…")) { pickFolder() }
        } label: {
            HStack(spacing: 5) {
                Image(systemName: "folder")
                Text(verbatim: label)
                Image(systemName: "chevron.down").font(.system(size: 8, weight: .semibold))
            }
            .font(.system(size: 12)).foregroundStyle(.secondary)
            .padding(.horizontal, 6).padding(.vertical, 3)
            .hoverGround()
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
        .help(store.chatFolder.isEmpty ? L.text("选一个项目文件夹，对话直接在里面改；不选就在对话自己的临时目录里") : store.chatFolder)
        .accessibilityLabel(L.text("项目：\(label)"))
    }

    /// The page's title names who the chat is with, and picks them: an Agent itself, or a
    /// digital employee by group ("和 … 对话").
    private func heading(_ pick: ChatWith, name: String) -> some View {
        // The name's place in the title, which differs by language ("和 … 对话", "Chat with …").
        let slot = "\u{FFFC}"
        let parts = L.text("和 \(slot) 对话").components(separatedBy: slot)
        // Centred, not on the text's baseline: a menu offers none, so the words around it would sit high.
        return HStack(alignment: .center, spacing: 2) {
            if let before = parts.first, !before.trimmingCharacters(in: .whitespaces).isEmpty { Text(verbatim: before.trimmingCharacters(in: .whitespaces)) }
            Menu {
                Section(L.text("Agent")) {
                    ForEach(store.connections, id: \.self) { c in
                        let id = c["id"].str
                        Button { store.chatWith = .agent(id) } label: { choice(c["name"].str, on: pick == .agent(id)) }
                            .disabled(c["unavailable"].string != nil)
                            .help(c["unavailable"].str)
                    }
                }
                ForEach(store.roleSections, id: \.group) { section in
                    Section(section.group.isEmpty ? L.text("数字员工") : L.text("数字员工 · \(AppStore.groupTitle(section.group))")) {
                        ForEach(section.roles, id: \.id) { r in
                            Button { store.chatWith = .role(r.id) } label: { choice(r.name, on: pick == .role(r.id)) }
                                .disabled(r.unavailable != nil)
                                .help(r.unavailable ?? r.desc)
                        }
                    }
                }
            } label: {
                // A borderless menu draws its label at its own size; a plain one keeps the title's.
                HStack(alignment: .center, spacing: 6) {
                    Text(verbatim: name)
                    Image(systemName: "chevron.down").font(.system(size: 12, weight: .bold))
                }
                .foregroundStyle(Color(nsColor: .linkColor))
                .padding(.horizontal, 6).padding(.vertical, 1)
                .hoverGround(7)
            }
            .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
            .help(L.text("和谁聊：Agent 本身，或者一名数字员工"))
            .accessibilityLabel(L.text("和谁：\(name)"))
            if parts.count > 1, !parts[1].trimmingCharacters(in: .whitespaces).isEmpty { Text(verbatim: parts[1].trimmingCharacters(in: .whitespaces)) }
        }
        .font(.system(size: 26, weight: .semibold))
    }

    /// What the page is for, in three places on it: the name, the settings in the box, 选项目.
    /// Side by side; in a narrow window, one under another.
    @ViewBuilder private func guide(wide: Bool) -> some View {
        let tips = [
            ("person.2", L.text("和谁聊"), L.text("点上面的名字，选 Codex、Claude Code、Pi 本身，或者一名数字员工。")),
            ("slider.horizontal.3", L.text("开始前定好"), L.text("模型、推理强度和权限在输入框里选，对话从第一句起就用它们，中途换会让缓存失效。")),
            ("folder", L.text("在项目里做"), L.text("选了项目，对话就在这个项目里工作，能看到也能改里面的文件；不选就在一个临时新建的文件夹里。")),
        ]
        let cards = ForEach(tips, id: \.1) { symbol, title, text in
            Card(padding: 12, spacing: 3) {
                Label { Text(title) } icon: { Image(systemName: symbol).foregroundStyle(Color.accent) }
                    .font(.system(size: 12, weight: .semibold))
                Text(text).font(.system(size: 11.5)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .frame(maxHeight: .infinity)
        }
        if wide {
            HStack(alignment: .top, spacing: 10) { cards }.fixedSize(horizontal: false, vertical: true)
        } else {
            VStack(alignment: .leading, spacing: 8) { cards }
        }
    }

    /// The session's settings it starts with, the same menus as under a chat's box; before the
    /// Agent's first check, only the permission mode it starts in.
    @ViewBuilder private func settings(_ permission: String) -> some View {
        if store.chatControls.isEmpty {
            if !permission.isEmpty {
                Text(verbatim: permission).font(.caption).foregroundStyle(.secondary)
                    .help(L.text("开始时的权限模式，对话里可以在输入框下切换"))
            }
        } else {
            ForEach(store.chatControls) { c in
                ControlMenu(control: c) { store.chatPicks[c.id] = $0 }
                    .help(L.text("对话从一开始就用这个\(c.name)"))
            }
        }
    }

    private func send(_ pick: ChatWith, empty: Bool) -> some View {
        HStack(spacing: 10) {
            Text(verbatim: sendKey.symbol).font(.system(size: 12)).foregroundStyle(.tertiary)
            SendButton(label: starting ? L.text("正在开始…") : L.text("发送"), enabled: !empty && pick != .none && !starting, busy: starting) { start(empty) }
                .help(pick == .none ? L.text("先在设置里添加一个 Agent") : empty ? L.text("先写下想做的事") : L.text("发送") + " " + sendKey.symbol)
        }
        .fixedSize()
    }

    @ViewBuilder private func choice(_ text: String, on: Bool) -> some View {
        if on { Label(text, systemImage: "checkmark") } else { Text(text) }
    }

    private func pickFolder() {
        let p = NSOpenPanel()
        p.canChooseDirectories = true
        p.canChooseFiles = false
        p.allowsMultipleSelection = false
        p.prompt = L.text("在这里对话")
        if !store.chatFolder.isEmpty { p.directoryURL = URL(fileURLWithPath: store.chatFolder) }
        if p.runModal() == .OK, let u = p.url { Task { await store.useChatFolder(u.path) } }
    }

    private func start(_ empty: Bool) {
        guard !empty, !starting, store.chatPick != .none else { return }
        starting = true
        Task {
            await store.startChat()
            starting = false
        }
    }
}

/// A chat is talking while its session is open; otherwise the next message reopens it.
/// An open chat: the employee, where it works, and the conversation, which is the same session
/// view as the lead's on the workbench.
// @project-doc docs/domains/20261120-chats.md#chat_app
struct ChatView: View {
    let run: RunModel

    var body: some View {
        let st = run.shown
        let me = run.who("lead")
        let info = st.session(.agent("lead"))
        let chat = run.runJSON["config"]["chat"]
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center, spacing: 12) {
                if chat["with"].str == "agent" {
                    AgentMark(size: 34)
                } else {
                    Avatar(initials: me.initials, color: me.color, size: 34, role: me.role)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(me.name).font(.display(.title3))
                    Text(verbatim: [me.runtime, me.model, me.m["permission"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer()
                Button { NSWorkspace.shared.open(URL(fileURLWithPath: st.run.cwd)) } label: {
                    Label(L.tilde(st.run.cwd), systemImage: "folder")
                        .lineLimit(1).truncationMode(.middle)
                }
                .buttonStyle(.borderless)
                .disabled(st.run.cwd.isEmpty || !FileManager.default.fileExists(atPath: st.run.cwd))
                .help(chat["dir"].str == "project"
                      ? L.text("在 Finder 中显示项目文件夹（对话直接在里面改，删对话不影响它）")
                      : L.text("在 Finder 中显示工作目录（对话专用，随对话删除）"))
            }
            if st.run.status == .failed && !st.run.error.isEmpty {
                Note(text: L.text("会话已结束：\(st.run.error)"), tone: .amber)
            }
            ChatCard(run: run, st: st, title: me.name, info: info, target: .agent("lead"))
                .frame(maxHeight: .infinity)
        }
        .padding(20)
        .frame(maxWidth: 980, maxHeight: .infinity, alignment: .topLeading)
        .frame(maxWidth: .infinity)
        // Opening a chat opens its session if it was closed, so its controls are there before
        // anything is sent (docs/domains/20261120-chats.md#chat_session).
        .task(id: run.id) { await run.act(.open) }
    }
}

extension RunModel {
    /// A chat's title, as the server names it: its first message, otherwise who it is with.
    var chatTitle: String { state.title }
}

/// What stands for an Agent itself where a digital employee has its picture: a prompt in an
/// outlined square, so a chat with Codex is told apart from one with an employee at a glance.
struct AgentMark: View {
    var size: CGFloat = 17
    var selected = false

    var body: some View {
        Text(verbatim: "›_")
            .font(.system(size: size * 0.42, weight: .semibold, design: .monospaced))
            .frame(width: size, height: size)
            .foregroundStyle(selected ? Color.primary : Color.secondary)
            .overlay(RoundedRectangle(cornerRadius: size * 0.26).strokeBorder(selected ? Color.primary.opacity(0.7) : Color.secondary.opacity(0.6), lineWidth: size > 20 ? 1.5 : 1.1))
            .accessibilityHidden(true)
    }
}
