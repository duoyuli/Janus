import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 「让 Agent 来配置」: the line the person pastes into their own Claude Code or Codex, which then
/// sets Janus up with the `janus` command. The line is the
/// server's; the popover only shows and copies it.
// @project-doc docs/interfaces/20261205-cli.md#entry
package struct AgentSetupButton: View {
    let store: AppStore
    let agents: AgentsStore
    let place: AgentSetupPlace

    package init(store: AppStore, agents: AgentsStore, place: AgentSetupPlace) {
        self.store = store
        self.agents = agents
        self.place = place
    }

    private var prompt: String { store.byAgent["prompt"].str }

    package var body: some View {
        Button(L.text("让 Agent 来配置")) { agents.agentSetupOpen = place }
            .help(L.text("复制一段话给你终端里的 Claude Code 或 Codex，由它来配置 Janus"))
            .disabled(prompt.isEmpty)
            // Closing it clears only its own place: the other one may have been opened meanwhile.
            .popover(isPresented: Binding(get: { agents.agentSetupOpen == place }, set: { if !$0, agents.agentSetupOpen == place { agents.agentSetupOpen = nil } }), width: Popover.wide) {
                VStack(alignment: .leading, spacing: 10) {
                    Text(L.text("让你的 Agent 来配置")).font(.headline)
                    Text(L.text("把这段话发给你终端里的 Claude Code 或 Codex。它先看本机和 Janus 的现状、给出方案，你确认后再动手。"))
                        .fixedSize(horizontal: false, vertical: true)
                    AgentSetupLine(store: store)
                    Text(L.text("它能配 Agent 的凭据和登录、数字员工用哪个 Agent、管家的模型。团队、管家的隐私同意和删除仍在应用里做。配置时保持 Janus 开着。"))
                        .font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack {
                        Spacer()
                        Button(L.text("复制")) {
                            store.copySetupLine()
                            agents.agentSetupOpen = nil
                        }
                        .buttonStyle(.primary)
                        .keyboardShortcut(.defaultAction)
                    }
                }
                .font(.callout)
            }
    }
}

/// The line for the person's agent, as the server words it, to read and select.
package struct AgentSetupLine: View {
    let store: AppStore

    package init(store: AppStore) {
        self.store = store
    }

    package var body: some View {
        Text(store.byAgent["prompt"].str)
            .font(.system(.callout, design: .monospaced))
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.secondary.opacity(0.1), in: RoundedRectangle(cornerRadius: Radius.control))
    }
}

extension AppStore {
    /// The line on the clipboard, for the person to paste to their agent.
    package func copySetupLine() {
        services.effects.copy(byAgent["prompt"].str)
        show(L.text("已复制，粘贴给你的 Agent"))
    }
}
