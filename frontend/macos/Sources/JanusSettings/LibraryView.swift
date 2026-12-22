import JanusBase
import JanusDesign
import JanusSession
import JanusState
import JanusWire
import SwiftUI

/// Settings › 资源库: the skills and the MCP servers, a tab each. Everything in it is for everyone,
/// reached on demand through one entry for skills (`janus-skills`) and one for servers
/// (`janus-tools`), which the question mark explains. Skills are listed by where they came from
/// (`SkillTab`); servers one after another (`McpTab`); each tab ends with 推荐.
// @project-doc docs/architecture/20261217-macos_settings.md#screens_library
// @project-doc docs/domains/20261116-resource_library.md#delivery
package struct LibraryView: View {
    let store: AppStore
    let library: LibraryStore
    @Local private var query = ""

    package var body: some View {
        SettingsPage(L.text("资源库")) {
            HStack(spacing: 12) {
                Segmented(AppStore.LibraryKind.allCases, selection: Bindable(store).libraryKind, label: L.text("资源类型")) { kind in
                    let count = library.items(kind).count
                    return kind == .skill ? L.text("Skill \(count)") : L.text("MCP \(count)")
                }
                Spacer(minLength: 0)
                TextField(store.libraryKind == .skill ? L.text("搜索 Skill") : L.text("搜索 MCP 服务器"), text: $query).field().frame(maxWidth: 200)
            }
            HStack(spacing: 6) {
                Intro(L.text("每个人都能用，用到时才读。改动从下一次开始生效。"))
                HowItWorks(title: L.text("怎样用到资源库"), lines: how)
            }
            .padding(.vertical, 12)
            if library.library == nil {
                ProgressView().controlSize(.small)
            } else {
                switch store.libraryKind {
                case .skill: SkillTab(store: store, library: library, query: query)
                case .mcp: McpTab(store: store, library: library, query: query)
                }
                RecommendedSection(library: library, kind: store.libraryKind, query: query).id(store.libraryKind)
            }
        }
        // A server being prepared reports on the global stream when it is ready.
        .task { await library.loadLibrary() }
    }

    // @project-doc docs/domains/20261116-resource_library.md#skill_router
    // @project-doc docs/domains/20261116-resource_library.md#mcp_router
    private var how: [String] {
        switch store.libraryKind {
        case .skill: [
            L.text("Agent 只多看到一项 janus-skills，它列出有哪些 Skill、各自什么时候用。"),
            L.text("用得上时才读那个 Skill 的完整说明，加得多也不占上下文。"),
            L.text("Agent 靠描述找 Skill，描述里写清楚什么时候用。"),
        ]
        case .mcp: [
            L.text("Agent 只多看到一个入口 janus-tools，从那里查有哪些工具、调用它们。"),
            L.text("第一次用到时服务器才启动，一起做事的几个人共用一份，闲置 10 分钟后停下。"),
            L.text("填的值只存在这台 Mac 上，不进数据库、记录和日志。"),
        ]
        }
    }

    /// A group of skills by where they came from, as its state is kept.
    package static func key(_ origin: SkillGroup.Origin) -> String {
        switch origin {
        case .source(let id): "source:\(id)"
        case .folder(let path): "folder:\(path)"
        case .created: "created"
        }
    }
}

extension JSON {
    /// Whether a search of the library finds this skill or server.
    func found(_ query: String) -> Bool {
        query.isEmpty || "\(self["name"].str) \(self["description"].str)".lowercased().contains(query.lowercased())
    }
}

/// The MCP servers, whether agents may script them, and the way to add one.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router
private struct McpTab: View {
    let store: AppStore
    let library: LibraryStore
    let query: String

    var body: some View {
        let servers = library.items(.mcp), shown = servers.filter { $0.found(query) }
        VStack(alignment: .leading, spacing: 0) {
            if shown.isEmpty {
                EmptyNote(servers.isEmpty ? L.text("还没有 MCP 服务器") : L.text("没有匹配的 MCP 服务器")).padding(8)
            }
            ForEach(shown, id: \.self) { i in
                LibraryRow(store: store, library: library, item: i) {
                    Button(L.text("编辑")) { Task { await library.editMcp(i) } }.buttonStyle(.line).controlSize(.small)
                }
            }
            SwitchRow(L.text("代码模式"), L.text("Agent 可以写一段脚本，一步调用多个工具"),
                      isOn: Binding(get: { library.codeMode }, set: { on in Task { await library.setCodeMode(on) } }))
            Button { Task { await library.editMcp(nil) } } label: { Label(L.text("添加服务器"), systemImage: "plus") }
                .buttonStyle(.line)
                .help(L.text("填地址或命令，也能粘贴 .mcp.json"))
                .padding(.top, 12)
        }
    }
}

/// One skill or server: its name, a line on it, what keeps it from working, and its button; the
/// row unfolds into the rest.
struct LibraryRow<Trail: View>: View {
    let store: AppStore
    let library: LibraryStore
    let item: JSON
    @ViewBuilder var trail: Trail
    @Local private var open = false

    var body: some View {
        let badge = item["warmStatus"]["badge"]
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 14) {
                Button { open.toggle() } label: {
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(item["name"].str).font(.mono(13.5)).lineLimit(1)
                            Text(item["description"].truthy ? item["description"].str : item["endpoint"].str)
                                .font(.note).foregroundStyle(Color.faint).lineLimit(open ? nil : 1)
                            if item["warning"].truthy { Text(item["warning"].str).font(.note).foregroundStyle(Color.you).lineLimit(2) }
                        }
                        .multilineTextAlignment(.leading)
                        Spacer(minLength: 0)
                        if !badge.isNull { WarmBadge(badge: badge) }
                        DisclosureChevron(open: open)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(open ? L.text("收起") : L.text("展开详情"))
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                trail
            }
            if open { details.inset() }
        }
        .rowGround()
    }

    private var details: some View {
        let mcp = AppStore.LibraryKind.of(item) == .mcp
        let lines = [item["description"].truthy ? item["endpoint"].str : "", item["originText"].str, item["varsText"].str,
                     mcp ? "" : Library.usage(item, now: L.nowMs())].filter { !$0.isEmpty }
        return VStack(alignment: .leading, spacing: 6) {
            ForEach(lines, id: \.self) { Text($0).foregroundStyle(Color.dim) }
            // How findable the skill is: the agent picks it by its description alone.
            ForEach(item["hintTexts"].strings, id: \.self) { Text($0).foregroundStyle(Color.you) }
            if mcp {
                WarmLine(status: item["warmStatus"]) { Task { await store.warmMcp(item["id"].str) } }
                McpToolList(title: item["toolsTitle"].str, tools: item["tools"].array)
                Button(L.text("删除")) { library.remove(item) }.buttonStyle(.textLink)
            } else {
                HStack(spacing: 14) {
                    if Library.Origin.of(item) == .created { Button(L.text("编辑")) { Task { await library.editSkill(item) } } }
                    else { Button(L.text("查看")) { DocumentWindow.openSkill(store, id: item["id"].str, name: item["name"].str) }.help(L.text("只读查看 SKILL.md")) }
                    if Library.Origin.of(item) == .folder {
                        Button(L.text("刷新")) { Task { await library.refreshResource(item["id"].str) } }.help(L.text("从原文件夹重新复制"))
                    }
                }
                .buttonStyle(.textLink)
            }
        }
        .font(.note)
        .fixedSize(horizontal: false, vertical: true)
        .selectable()
    }
}
