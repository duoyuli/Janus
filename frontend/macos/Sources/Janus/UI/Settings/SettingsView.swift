import SwiftUI

/// The settings panel (⌘,): a floating card in the middle of the window, a pane each for general preferences (language,
/// appearance, updates and macOS permissions), digital workers (the Agents they run on, with their ACP adapters, and
/// the workers), the personal assistant (its name, sources, model and privacy), the resource library, the usage bill and phone access (pairing browsers and phones). Clicking the dimmed area or pressing Esc closes it and shows the screen underneath unchanged;
/// the last pane opened comes back next time. Language and appearance are local preferences.
// @project-doc docs/architecture/20261031-frontend.md#screens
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
        .sheet(isPresented: Binding(get: { store.editingRole != nil }, set: { if !$0 { store.closeRoleEditor() } })) {
            if let r = store.editingRole { RoleEditor(store: store, original: r) }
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
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(Color.line))
        .shadow(color: .black.opacity(0.22), radius: 30, y: 12)
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The way out in sight beside the title, besides Esc and a click outside; never over a pane.
            HStack(alignment: .center) {
                Text(L.text("设置")).font(.display(.title2))
                Spacer(minLength: 0)
                IconButton(symbol: "xmark", label: L.text("关闭设置"), size: 12, color: .secondary, help: L.text("关闭设置（Esc）")) {
                    store.showingSettings = false
                }
            }
            .padding(.leading, 16).padding(.trailing, 10).padding(.top, 18).padding(.bottom, 10)
            VStack(spacing: 2) {
                nav(.general, L.text("通用"), "gearshape")
                nav(.agents, L.text("数字员工"), "person.2")
                nav(.assistant, L.text("助理"), "person.crop.circle")
                nav(.library, L.text("资源库"), "books.vertical", updates: store.sourceUpdates.count)
                nav(.usage, L.text("用量账单"), "list.bullet.rectangle")
                nav(.devices, L.text("手机访问"), "iphone")
            }
            .padding(.horizontal, 8)
            Spacer(minLength: 0)
        }
        .frame(width: 196)
        .background(Color.sidebar)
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
        case .agents: WorkersSettingsView(store: store)
        case .assistant: AssistantSettingsPane(store: store)
        case .library: LibraryView(store: store)
        case .usage: UsageBillView(store: store)
        case .general: GeneralSettingsView(store: store)
        case .devices: MobileAccessView(store: store)
        }
    }
}
