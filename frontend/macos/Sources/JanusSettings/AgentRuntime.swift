import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// The runtime an Agent's row names: the version Janus starts this kind of Agent with. Janus keeps
/// it up to date in the background; only an update that did not finish asks for a look.
// @project-doc docs/architecture/20261031-runtimes.md#update_check
struct RuntimeFact: View {
    let store: AppStore
    let agents: AgentsStore
    let a: JSON
    @Local private var why = false

    private var id: String { a["id"].str }
    private var line: JSON { a["line"] }
    private var running: Bool { line["running"].truthy }
    /// A failed install, rather than a failed update: its notes and button say install.
    private var installFailed: Bool { RuntimeText.State.of(a) == .installFailed }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            info
            if let failure = line["failure"].string {
                Text(failure).foregroundStyle(Color.you).accessibilityHidden(true)
                Button(L.text("查看原因")) { why.toggle() }
                    .buttonStyle(.textLink)
                    // One element to reach and open the popover from the keyboard or VoiceOver.
                    .accessibilityLabel(installFailed ? L.text("安装没成功，查看原因") : L.text("更新没成功，查看原因"))
                    .popover(isPresented: $why, width: Popover.wide) { reason }
            }
            if line["install"].truthy, line["menu"].array.isEmpty {
                Button(L.text("安装")) { Task { await agents.runtimeAction(id, .install) } }.buttonStyle(.textLink).disabled(running)
            }
        }
        .help(line["hover"].str)
        .onDisappear { agents.acknowledgeAutoUpdate(a) }
    }

    /// The version and the one short word that belongs with it, read as one. A failure is a button
    /// of its own, so it stays outside.
    private var info: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            let word = RuntimeText.word(a, seen: agents.autoUpdateSeen)
            if a["current"].truthy { Text(a["current"].str).font(.mono).lineLimit(1).truncationMode(.middle) }
            if let word { Text(word).foregroundStyle(Color.dim) }
            if a["pinned"].truthy { Text(L.text("不会自动更新")).foregroundStyle(Color.dim) }
        }
        .accessibilityElement(children: .combine)
    }

    /// What a failed update or install shows when the person asks why: the server-worded reason,
    /// Janus's own recent steps, a retry and the whole log. The popover never shows the install
    /// tool's command line or output; 「查看日志」 opens the complete log instead (P1 AC-15).
    private var reason: some View {
        let recent = line["notes"].strings
        return VStack(alignment: .leading, spacing: 10) {
            if let p = Problem(line["problem"]) {
                ProblemView(problem: p, store: store)
            } else {
                Text(line["detail"].str)
                    .font(.note).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            if !recent.isEmpty {
                DisclosureGroup(L.text("最近日志")) {
                    CodeBlock(text: recent.joined(separator: "\n"), maxHeight: 160)
                }
                .disclosureGroupStyle(.row)
            }
            HStack(spacing: 14) {
                Button(installFailed ? L.text("安装") : L.text("重试更新")) {
                    why = false
                    Task { await agents.runtimeAction(id, .install) }
                }
                .buttonStyle(.fill)
                .disabled(running)
                Button(L.text("查看日志")) {
                    DocumentWindow.open(store, path: "\(id).log", title: L.text("运行组件日志"), source: store.runtimeLog(id))
                }
                .buttonStyle(.textLink)
            }
        }
    }
}

/// The runtime's versions installed before, to go back to: a native menu, among the Agent's
/// buttons; nothing while there is only the one.
struct RuntimeVersions: View {
    let agents: AgentsStore
    let a: JSON

    var body: some View {
        let id = a["id"].str, items = a["line"]["menu"].array
        if !items.isEmpty {
            Menu(L.text("历史版本")) {
                ForEach(Array(items.enumerated()), id: \.offset) { i, item in
                    let action = AgentsStore.RuntimeAction(rawValue: item["action"].str)
                    Button(item["label"].str) {
                        Task {
                            switch action {
                            case .use: await agents.runtimeAction(id, .use, version: item["version"].str)
                            case .install: await agents.runtimeAction(id, .install)
                            case nil: break
                            }
                        }
                    }
                    if action == .install && i + 1 < items.count { Divider() }
                }
            }
            .menuStyle(.button).menuIndicator(.hidden).fixedSize()
            .disabled(a["line"]["running"].truthy)
            .help(L.text("切到装过的版本。同一类 Agent 共用这个组件，切换后从下个会话开始用。"))
        }
    }
}
