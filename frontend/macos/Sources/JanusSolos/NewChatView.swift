import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

/// Start a chat: one box to write in. The title names who it is with ("和 … 对话", the last Agent
/// or digital employee picked) and picks someone else; the line in the box is the session's
/// settings it starts with, as under a chat's box; under the box, a project to work in (the
/// person's own folder, edited in place) instead of a directory of its own. Sending starts the
/// chat with what was written as its first message.
/// A chat is a run of its own kind (docs/domains/20261120-chats.md): its page is `ChatView`.
// @project-doc docs/domains/20261120-chats.md#chat_app
package struct NewChatView: View {
    let store: AppStore
    let chats: ChatsStore
    @Local private var starting = false
    @Environment(\.sendKey) private var sendKey

    package init(store: AppStore, chats: ChatsStore) {
        self.store = store
        self.chats = chats
    }

    package var body: some View {
        let pick = chats.chatPick
        let (name, permission) = chats.chatLabel(pick)
        let empty = chats.chatDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && chats.chatImages.isEmpty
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
                    Composer(text: Binding(get: { chats.chatDraft }, set: { chats.chatDraft = $0 }),
                             images: Binding(get: { chats.chatImages }, set: { chats.chatImages = $0 }),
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
                    projectMenu.padding(.leading, 13)
                    if let note = chats.chatProjectNote, !chats.chatProject.isEmpty {
                        Text(verbatim: note["line"].str).font(.system(size: 12)).foregroundStyle(.secondary)
                            .padding(.leading, 19)
                        ForEach(note["warnings"].strings, id: \.self) { w in Note(text: w, tone: .amber) {} actions: {} }
                    }
                }
                // A little above the middle of the page, where the eye lands; it stays put when the
                // project's note shows under it.
                .padding(.horizontal, 24).padding(.bottom, 24)
                .padding(.top, max(24, page.size.height * 0.18))
                .frame(maxWidth: 728, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
        }
        .navigationTitle(L.text("新对话"))
        .task { await chats.loadChatProjects() }
        // The controls follow who it is with, the picks, and the Agent's options once it is checked.
        .task(id: "\(pick.stored)|\(chats.chatPicks.sorted { $0.key < $1.key }.map { "\($0.key)=\($0.value)" })|\(permission)") { await chats.loadChatControls() }
    }

    /// Where the chat works: no project (a directory of its own), a recent one, or one picked.
    private var projectMenu: some View {
        let current = chats.chatProjects.first { $0["path"].str == chats.chatProject }
        let label = chats.chatProject.isEmpty ? L.text("选项目") : current?["name"].str ?? URL(fileURLWithPath: chats.chatProject).lastPathComponent
        return Menu {
            Button { Task { await chats.useChatProject("") } } label: {
                choice(L.text("不选项目"), on: chats.chatProject.isEmpty)
            }
            if !chats.chatProjects.isEmpty {
                Section(L.text("最近的项目")) {
                    ForEach(chats.chatProjects, id: \.self) { f in
                        Button { Task { await chats.useChatProject(f["path"].str) } } label: {
                            choice(f["name"].str, on: f["path"].str == chats.chatProject)
                        }
                        .help(f["path"].str)
                    }
                }
            }
            Divider()
            Button(L.text("选择文件夹…")) { pickProject() }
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
        .help(chats.chatProject.isEmpty ? L.text("选一个项目文件夹，对话直接在里面改；不选就在对话自己的临时目录里") : chats.chatProject)
        .accessibilityLabel(L.text("项目：\(label)"))
    }

    /// The page's title names who the chat is with, and picks them: an Agent itself, or a
    /// digital employee by group ("和 … 对话").
    private func heading(_ pick: ChatWith, name: String) -> some View {
        // The name's place in the title, which differs by language ("和 … 对话", "Chat with …").
        let mark = "\u{FFFC}"
        let parts = L.text("和 \(mark) 对话").components(separatedBy: mark)
        // Centred, not on the text's baseline: a menu offers none, so the words around it would sit high.
        return HStack(alignment: .center, spacing: 2) {
            if let before = parts.first, !before.trimmingCharacters(in: .whitespaces).isEmpty { Text(verbatim: before.trimmingCharacters(in: .whitespaces)) }
            Menu {
                Section(L.text("Agent")) {
                    ForEach(store.agents, id: \.self) { c in
                        let id = c["id"].str
                        Button { chats.chatWith = .agent(id) } label: { choice(c["name"].str, on: pick == .agent(id)) }
                            .disabled(c["unavailable"].string != nil)
                            .help(c["unavailable"].str)
                    }
                }
                ForEach(store.employeeSections, id: \.group) { section in
                    Section(section.group.isEmpty ? L.text("数字员工") : L.text("数字员工 · \(AppStore.groupTitle(section.group))")) {
                        ForEach(section.employees, id: \.id) { employee in
                            Button { chats.chatWith = .employee(employee.id) } label: { choice(employee.name, on: pick == .employee(employee.id)) }
                                .disabled(employee.unavailable != nil)
                                .help(employee.unavailable ?? employee.duty)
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
                .hoverGround(Radius.control)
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
            ("person.2", L.text("和谁聊"), L.text("点上面的名字，选一种 Agent 本身，或者一名数字员工。")),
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
        if chats.chatControls.isEmpty {
            if !permission.isEmpty {
                Text(verbatim: permission).font(.caption).foregroundStyle(.secondary)
                    .help(L.text("开始时的权限模式，对话里可以在输入框下切换"))
            }
        } else {
            ForEach(chats.chatControls) { c in
                ControlMenu(control: c) { chats.chatPicks[c.id] = $0 }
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

    private func pickProject() {
        if let u = chooseFolder(prompt: L.text("在这里对话"), start: chats.chatProject) { Task { await chats.useChatProject(u.path) } }
    }

    private func start(_ empty: Bool) {
        guard !empty, !starting, chats.chatPick != .none else { return }
        $starting.run {
            await chats.startChat()
        }
    }
}
