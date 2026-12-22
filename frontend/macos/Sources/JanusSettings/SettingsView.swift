import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// The settings (⌘,), filling the window: their pages down the side in place of the sidebar, under
/// 返回, and the page chosen. The pages are grouped by what they serve: the app, who does the work
/// (the Agents, then the digital employees and the team presets), what everyone shares, the steward,
/// and 关于. A setting that belongs to one feature stays on that feature's page. 返回 or Esc shows
/// the page the settings were opened from, unchanged; the last one opened here comes back next time.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_settings
package struct SettingsView<StewardPane: View>: View {
    let store: AppStore
    let agents: AgentsStore
    let hostEnv: HostEnvStore
    let library: LibraryStore
    @Local private var back = UUID()
    /// The steward's page, its bar included, which the steward's views draw.
    @ViewBuilder let steward: () -> StewardPane

    package init(store: AppStore, agents: AgentsStore, hostEnv: HostEnvStore, library: LibraryStore, @ViewBuilder steward: @escaping () -> StewardPane) {
        self.store = store
        self.agents = agents
        self.hostEnv = hostEnv
        self.library = library
        self.steward = steward
    }

    package var body: some View {
        HStack(spacing: 0) {
            side.frame(width: 268)
            page
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding([.top, .trailing, .bottom], 8)
        }
        .background(WindowGround())
        .onExitCommand { store.showingSettings = false }
    }

    private var side: some View {
        VStack(alignment: .leading, spacing: 0) {
            // The window's own buttons sit here.
            Color.clear.frame(height: 52)
            NavRow(title: L.text("返回"), symbol: "chevron.left") { store.showingSettings = false }
                .probedButton(L.text("返回"), id: back) { store.showingSettings = false }
                .help(L.text("返回（Esc）"))
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    group(L.text("应用"))
                    nav(.general, L.text("通用"), "gearshape")
                    nav(.permissions, L.text("权限"), "lock")
                    group(L.text("谁来做"))
                    nav(.agents, L.text("Agent"), "apple.terminal", waiting: agentsWaiting)
                    nav(.employees, L.text("数字员工和团队"), "square.grid.2x2")
                    group(L.text("共用"))
                    nav(.library, L.text("资源库"), "shippingbox", waiting: library.sourceUpdates.count)
                    nav(.usage, L.text("用量"), "chart.bar")
                    group(L.text("管家"))
                    nav(.steward, L.text("管家"), "person.crop.circle")
                    nav(.about, L.text("关于"), "info.circle").padding(.top, 16)
                }
                .padding(.top, 6)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .padding(.horizontal, 8).padding(.bottom, 8)
    }

    /// The Agents that can't work until the person does something, as the server says of each.
    private var agentsWaiting: Int { store.agents.filter { !$0["unavailable"].isNull }.count }

    private func group(_ title: String) -> some View {
        Text(title).font(.note).foregroundStyle(Color.faint)
            .padding(.horizontal, 8).padding(.top, 16).padding(.bottom, 4)
            .accessibilityAddTraits(.isHeader)
    }

    private func nav(_ tab: AppStore.SettingsTab, _ title: String, _ symbol: String, waiting: Int = 0) -> some View {
        NavRow(title: title, symbol: symbol, on: store.settingsTab == tab, waiting: waiting) { store.settingsTab = tab }
    }

    @ViewBuilder private var page: some View {
        switch store.settingsTab {
        case .general: GeneralSettingsView(store: store)
        case .permissions: PermissionsSettingsView(store: store, hostEnv: hostEnv)
        case .agents: AgentsSettingsView(store: store, agents: agents)
        case .employees: PeopleSettingsView(store: store, agents: agents)
        case .library: LibraryView(store: store, library: library)
        case .usage: UsageSettingsView(store: store, agents: agents)
        case .steward: steward()
        case .about: AboutSettingsView(store: store)
        }
    }
}

/// A way to a page of the settings, as the sidebar's rows look: its picture, its name, and how many
/// things in it wait on the person.
private struct NavRow: View {
    let title: String
    let symbol: String
    var on = false
    var waiting = 0
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                Image(systemName: symbol).font(.system(size: 13, weight: .medium)).frame(width: 16).foregroundStyle(on ? Color.accent : .dim)
                Text(title).lineLimit(1)
                Spacer(minLength: 0)
                if waiting > 0 { Text(verbatim: "\(waiting)").font(.ui(12, .semibold)).foregroundStyle(Color.you) }
            }
            .foregroundStyle(on ? Color.ink : .dim)
            .padding(.horizontal, 8).frame(minHeight: 33)
            .background(on ? Color.picked : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityValue(waiting > 0 ? L.text("\(waiting) 个要处理") : "")
    }
}
