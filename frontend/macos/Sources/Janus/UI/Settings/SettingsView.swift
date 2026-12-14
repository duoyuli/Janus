import SwiftUI

/// The settings panel (⌘,): a floating card in the middle of the window. Its sidebar groups the panes by what they
/// serve: the app (general preferences, permissions, phone access), chats and teams (the Agents with their ACP
/// runtimes, the digital employees, the resource library, the usage), the steward (what is set about it as a
/// whole), and 关于 at the foot (updates, the guide again, feedback). A setting that belongs to one feature stays on
/// that feature's page. Clicking the dimmed area or pressing Esc closes it and shows the screen underneath unchanged;
/// the last pane opened comes back next time. Language and appearance are local preferences.
// @project-doc docs/architecture/20261206-macos_screens.md#screens
struct SettingsView: View {
    let store: AppStore

    var body: some View {
        ZStack {
            // The dimmed area is the way back: a click anywhere outside the panel closes it.
            Color.black.opacity(0.3)
                .ignoresSafeArea()
                .contentShape(Rectangle())
                .onTapGesture { store.showingSettings = false }
            panel
                .frame(maxWidth: 1080, maxHeight: 720)
                .padding(28)
        }
        .onExitCommand { store.showingSettings = false }
        .sheet(isPresented: Binding(get: { store.editingEmployee != nil }, set: { if !$0 { store.closeEmployeeEditor() } })) {
            if let employee = store.editingEmployee { EmployeeEditor(store: store, original: employee) }
        }
    }

    private var panel: some View {
        HStack(spacing: 0) {
            sidebar
            Rectangle().fill(Color.line).frame(width: 1)
            pane
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Color.page)
        .clipShape(RoundedRectangle(cornerRadius: Radius.panel))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(Color.line))
        .shadow(color: .black.opacity(0.22), radius: 30, y: 12)
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The way out in sight beside the title, besides Esc and a click outside; never over a pane.
            HStack(alignment: .center) {
                Text(L.text("设置")).font(.display(.title2))
                Spacer(minLength: 0)
                IconButton(symbol: "xmark", label: L.text("关闭设置"), size: 12, help: L.text("关闭设置（Esc）")) {
                    store.showingSettings = false
                }
            }
            .padding(.leading, 16).padding(.trailing, 10).padding(.top, 18)
            VStack(spacing: 2) {
                group(L.text("应用"))
                nav(.general, L.text("通用"), "gearshape")
                nav(.permissions, L.text("权限"), "lock.shield")
                nav(.phoneAccess, L.text("手机访问"), "iphone")
                group(L.text("对话与团队"))
                nav(.agents, L.text("Agent"), "cpu")
                nav(.employees, L.text("数字员工"), "person.2")
                nav(.library, L.text("资源库"), "books.vertical", updates: store.sourceUpdates.count)
                nav(.usage, L.text("用量"), "list.bullet.rectangle")
                group(L.text("管家"))
                nav(.steward, L.text("管家"), "person.crop.circle")
            }
            .padding(.horizontal, 8)
            Spacer(minLength: 0)
            // 关于 stays at the foot, apart from the groups, as in macOS's own settings.
            nav(.about, L.text("关于"), "info.circle")
                .padding(.horizontal, 8).padding(.bottom, 12)
        }
        .frame(width: 196)
        .background(Color.sidebar)
    }

    /// A group's name: the window sidebar's heading, lined up with the items' names.
    private func group(_ title: String) -> some View {
        SidebarHeading(title: title).padding(.horizontal, -10)
    }

    private func nav(_ id: AppStore.SettingsTab, _ title: String, _ icon: String, updates: Int = 0) -> some View {
        let selected = store.settingsTab == id
        // The same item as the window's sidebar: a line icon, the name, an amber count, and the open
        // one on a white card.
        return SidebarItem(title: title, selected: selected, waiting: updates, help: updates > 0 ? L.text("\(updates) 个来源有更新") : "",
                           action: { store.settingsTab = id }) {
            Image(systemName: icon).foregroundStyle(selected ? Color.primary : Color.secondary)
        }
        .padding(.horizontal, -10)
    }

    @ViewBuilder private var pane: some View {
        switch store.settingsTab {
        case .general: GeneralSettingsView(store: store)
        case .permissions: PermissionsSettingsView(store: store)
        case .phoneAccess: PhoneAccessView(store: store)
        case .agents: AgentsSettingsView(store: store)
        case .employees: EmployeesSettingsView(store: store)
        case .library: LibraryView(store: store)
        case .usage: UsageSettingsView(store: store)
        case .steward: StewardSettingsView(store: store)
        case .about: AboutSettingsView(store: store)
        }
    }
}
