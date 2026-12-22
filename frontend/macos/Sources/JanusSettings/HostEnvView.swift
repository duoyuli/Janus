import AppKit
import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// 不带给 Agent 的路径 and 试一条命令, in Settings › 权限: everything in the person's home folder is
/// linked into every agent's and MCP server's HOME, so their sign-ins, toolchains and settings work
/// there as in their terminal, except the paths in one list: agents' own settings and sensitive
/// data to begin with, then whatever the person adds or takes out (each row's ×). It only decides
/// where tools look, not what can be read. The list is under why each path is on it, what Janus put
/// there folded; below, folded too, a command can be tried as the person and as an agent, to see
/// whether a tool works for agents. Changes apply at once, sessions already running included.
// @project-doc docs/architecture/20261217-macos_settings.md#host_env
struct HostEnvView: View {
    let store: AppStore
    let hostEnv: HostEnvStore
    @Local private var command = ""
    @Local private var trying = false
    /// Groups opened or closed by hand; only the person's own is open to begin with.
    @Local private var open: [HostEnv.Why: Bool] = [:]
    @Local private var tries: Bool?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsBlock(L.text("不带给 Agent 的路径"), note: L.text("Agent 和 MCP 服务器能用你终端里的登录和工具，改动的也是你的真实文件。下面这些不带给它们，免得混入你自己的 Agent 配置或用到敏感数据。这不是安全隔离，Agent 用完整路径仍能读到。改了马上生效。")) {
                LoadableView(state: hostEnv.hostEnv, style: .note, store: store, retry: { await hostEnv.loadHostEnv() }) { list($0) }
            }
            // Open while it has something to show.
            let trying = tries ?? (hostEnv.hostTry != nil)
            SettingsBlock(L.text("试一条命令"), open: Binding(get: { trying }, set: { tries = $0 })) {
                if trying { tryCommand }
            }
        }
        .task { await hostEnv.loadHostEnv() }
    }

    private func list(_ env: JSON) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            // Only what is on this Mac (most defaults are for Agents not installed here), and what
            // the person added, so a path they just added does not vanish.
            ForEach(HostEnv.groups(env["hidden"].array), id: \.why) { g in
                let isOpen = open[g.why] ?? (g.why == .custom)
                PathGroup(title: HostEnv.title(g.why), paths: g.paths, open: isOpen) { open[g.why] = !isOpen } remove: { path in
                    Task { await hostEnv.hideFromAgents(HostEnv.with(hostEnv.hostHidden, path, hide: false)) }
                }
            }
            HStack(spacing: 8) {
                Button { pick() } label: { Label(L.text("添加"), systemImage: "plus") }
                    .help(L.text("在用户目录里选不带给 Agent 的文件夹或文件，可以一次选多个；隐藏的文件和文件夹也显示"))
                Button(L.text("恢复默认")) { Task { await hostEnv.hideFromAgents(nil) } }
                    .disabled(env["defaults"].bool == true)
                    .help(L.text("回到 Janus 默认的清单：常见 Agent 的配置和敏感数据"))
            }
            .buttonStyle(.line).controlSize(.small)
            .padding(.top, 14)
            if let janus = env["janusHome"].string {
                Text(L.text("Janus 自己的数据（~/\(janus)）也不带给 Agent，不能改。"))
                    .font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true).padding(.top, 10)
            }
        }
    }

    private var tryCommand: some View {
        VStack(alignment: .leading, spacing: 10) {
            Intro(L.text("同一条命令在本机和 Agent 的环境里各跑一次，看工具能不能用。最多等 20 秒。"))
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

    /// The system's open panel, in the home folder with hidden items shown: what is picked goes
    /// on the list (the server makes full paths relative to the home folder, and refuses others).
    private func pick() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.showsHiddenFiles = true
        panel.directoryURL = FileManager.default.homeDirectoryForCurrentUser
        panel.prompt = L.text("添加")
        panel.message = L.text("选择不带给 Agent 的文件夹或文件")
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

/// The paths on the list for one reason, under its name: the fold mark is before it, and the paths
/// are a level further in.
private struct PathGroup: View {
    let title: String
    let paths: [JSON]
    let open: Bool
    let toggle: () -> Void
    let remove: (String) -> Void
    @Local private var id = UUID()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            FoldButton(open: open, spacing: 8, hoverable: false, action: toggle) {
                Text(title)
                Text(verbatim: "\(paths.count)").font(.note).foregroundStyle(Color.faint).monospacedDigit()
                Spacer(minLength: 0)
            }
            .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
            .probedButton(title, id: id, action: toggle)
            .rowGround()
            if open {
                ForEach(paths, id: \.["path"].str) { h in
                    PathRow(path: h["path"].str, here: h["here"].bool == true, remove: remove)
                }
                .padding(.leading, 26)
            }
        }
    }
}

private struct PathRow: View {
    let path: String
    let here: Bool
    let remove: (String) -> Void
    @Local private var id = UUID()

    var body: some View {
        let label = L.text("从清单移除 \(path)")
        SettingsRow("~/" + path, here ? "" : L.text("这台 Mac 上没有"), mono: true) {
            IconButton(symbol: "xmark", label: label, size: 11, help: L.text("移除后，这个路径会带给 Agent")) { remove(path) }
                .probedButton(label, id: id) { remove(path) }
                .atRowEnd()
        }
    }
}
