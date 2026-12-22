import AppKit
import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 挡住的路径 and 试一条命令, in Settings › 权限: every agent's and MCP server's HOME mirrors the
/// person's home folder, so their sign-ins, toolchains and settings work there as in their
/// terminal, except the paths in one list: agents' own settings and sensitive data to begin with,
/// then whatever the person adds or takes out (each row's ×). Janus home is always hidden. Below, a
/// command can be tried as the person and as an agent, to see whether a tool works for agents.
/// Changes apply at once, sessions already running included.
// @project-doc docs/architecture/20261217-macos_settings.md#host_env
struct HostEnvView: View {
    let store: AppStore
    let hostEnv: HostEnvStore
    @Local private var command = ""
    @Local private var trying = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsBlock(L.text("挡住的路径")) {
                Intro(L.text("Agent 和 MCP 服务器用的是你用户目录的镜像，登录和工具直接能用。只有下面这些看不到，改了马上生效。"))
                    .padding(.horizontal, 8).padding(.bottom, 6)
                LoadableView(state: hostEnv.hostEnv, style: .note, store: store, retry: { await hostEnv.loadHostEnv() }) { hidden($0) }
            }
            SettingsBlock(L.text("试一条命令")) { tryCommand }
        }
        .task { await hostEnv.loadHostEnv() }
    }

    private func hidden(_ env: JSON) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if let janus = env["janusHome"].string { SettingsRow("~/" + janus, L.text("Janus 自己的数据，一直挡住"), mono: true) { EmptyView() } }
            // Only what is on this Mac (most defaults are for Agents not installed here), and what
            // the person added, so a path they just added does not vanish.
            ForEach(HostEnv.shown(env["hidden"].array), id: \.self) { h in
                let path = h["path"].str
                SettingsRow("~/" + path, h["here"].bool == true ? HostEnv.why(h) : L.text("\(HostEnv.why(h))，这台 Mac 上没有"), mono: true) {
                    IconButton(symbol: "xmark", label: L.text("不再挡住 \(path)"), size: 11, help: L.text("不再挡住这个路径")) {
                        Task { await hostEnv.hideFromAgents(HostEnv.with(hostEnv.hostHidden, path, hide: false)) }
                    }
                }
            }
            HStack(spacing: 8) {
                Button { pick() } label: { Label(L.text("添加"), systemImage: "plus") }
                    .help(L.text("在用户目录里选要挡住的文件夹或文件，可以一次选多个；隐藏的文件和文件夹也显示"))
                Button(L.text("恢复默认")) { Task { await hostEnv.hideFromAgents(nil) } }
                    .disabled(env["defaults"].bool == true)
                    .help(L.text("回到 Janus 默认挡住的路径：常见 Agent 的配置和敏感数据"))
            }
            .buttonStyle(.line).controlSize(.small)
            .padding(.top, 12)
        }
    }

    private var tryCommand: some View {
        VStack(alignment: .leading, spacing: 10) {
            Intro(L.text("同一条命令在本机和 Agent 的环境里各跑一次，看工具能不能用。最多等 20 秒。")).padding(.horizontal, 8)
            HStack(spacing: 8) {
                TextField(L.text("例如 gh auth status"), text: $command)
                    .field().font(.mono)
                    .onSubmit(runCommand)
                    .accessibilityLabel(L.text("命令"))
                Button(trying ? L.text("正在试…") : L.text("试一下")) { runCommand() }
                    .buttonStyle(.line)
                    .disabled(trying || command.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if let result = hostEnv.hostTry {
                HStack(alignment: .top, spacing: 12) {
                    outcome(L.text("本机"), result["host"])
                    outcome(L.text("Agent"), result["agent"])
                }
            }
        }
    }

    private func outcome(_ title: String, _ r: JSON) -> some View {
        let code = r["code"].int
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title).font(.ui(13, .medium))
                Spacer()
                Text(code.map { $0 == 0 ? L.text("成功") : L.text("退出码 \($0)") } ?? L.text("没有跑完"))
                    .font(.note).foregroundStyle(code == 0 ? Color.dim : .del)
            }
            CodeBlock(text: r["output"].str.isEmpty ? L.text("（没有输出）") : r["output"].str, maxHeight: 160)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The system's open panel, in the home folder with hidden items shown: what is picked is
    /// hidden (the server makes full paths relative to the home folder, and refuses others).
    private func pick() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.showsHiddenFiles = true
        panel.directoryURL = FileManager.default.homeDirectoryForCurrentUser
        panel.prompt = L.text("挡住")
        panel.message = L.text("选择 Agent 不该看到的文件夹或文件")
        guard panel.runModal() == .OK else { return }
        let next = panel.urls.reduce(hostEnv.hostHidden) { HostEnv.with($0, $1.path, hide: true) }
        Task { await hostEnv.hideFromAgents(next) }
    }

    private func runCommand() {
        let c = command.trimmingCharacters(in: .whitespaces)
        guard !c.isEmpty else { return }
        $trying.run {
            _ = await hostEnv.tryOnHost(c)
        }
    }
}
