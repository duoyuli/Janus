import SwiftUI

/// Where 「让 Agent 来配置」 sits: the Get Started bar, or the Agent section of Settings › 数字员工.
enum AgentSetupPlace: String {
    case home, settings
}

/// 「让 Agent 来配置」: the line the person pastes into their own Claude Code or Codex, which then
/// sets Janus up with the `janus` command. The line is the
/// server's; the popover only shows and copies it.
// @project-doc docs/interfaces/20261205-cli.md#entry
struct AgentSetupButton: View {
    let store: AppStore
    let place: AgentSetupPlace

    private var prompt: String { store.byAgent["prompt"].str }

    var body: some View {
        Button(L.text("让 Agent 来配置")) { store.agentSetupOpen = place }
            .help(L.text("复制一段话给你终端里的 Claude Code 或 Codex，由它来配置 Janus"))
            .disabled(prompt.isEmpty)
            // Closing it clears only its own place: the other one may have been opened meanwhile.
            .popover(isPresented: Binding(get: { store.agentSetupOpen == place }, set: { if !$0, store.agentSetupOpen == place { store.agentSetupOpen = nil } }), arrowEdge: .bottom) {
                VStack(alignment: .leading, spacing: 10) {
                    Text(L.text("让你的 Agent 来配置")).font(.headline)
                    Text(L.text("把这段话发给你终端里的 Claude Code 或 Codex。它先看本机和 Janus 的现状、给出方案，你确认后再动手。"))
                        .fixedSize(horizontal: false, vertical: true)
                    Text(prompt)
                        .font(.system(.callout, design: .monospaced))
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.secondary.opacity(0.1), in: RoundedRectangle(cornerRadius: 8))
                    Text(L.text("它能配 Agent 的凭据和登录、数字员工用哪个 Agent、个人助理的模型。工作区、助理的隐私同意和删除仍在应用里做。配置时保持 Janus 开着。"))
                        .font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack {
                        Spacer()
                        Button(L.text("复制")) {
                            copyText(prompt)
                            store.agentSetupOpen = nil
                            store.show(L.text("已复制，粘贴给你的 Agent"))
                        }
                        .buttonStyle(.primary)
                        .keyboardShortcut(.defaultAction)
                    }
                }
                .font(.callout)
                .popoverBody(width: Popover.wide)
            }
    }
}
