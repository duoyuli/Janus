import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// What `/janus:mcp` and `/janus:skills` open over a composer: what reached this session from the
/// resource library, as the service wrote it (`GET /api/runs/{id}/resources`). Each MCP server
/// with how preparing it went, how often this session called it and the tools it listed; each
/// skill with where it came from and how often this session read it, its SKILL.md a click away.
/// View and 「重新准备」 only; the footer opens Settings › 资源库. Read again when the library
/// changes (the global stream's `library`).
// @project-doc docs/architecture/20261213-macos_session_card.md#session_resources
struct SessionResources: View {
    let run: RecordModel
    let target: SessionTarget
    /// Which panel: the session's MCP servers or its skills.
    let command: Served.Session.JanusCommand
    /// The rows' own height.
    @Local private var height: CGFloat = 0

    var body: some View {
        let mcp = command == .mcp
        VStack(alignment: .leading, spacing: 10) {
            if let r = run.sessionResources[target] {
                let section = r[mcp ? "mcp" : "skills"]
                VStack(alignment: .leading, spacing: 2) {
                    Text(section["title"].str).font(.headline)
                    Text(section["caption"].str).font(.caption).foregroundStyle(.secondary)
                }
                if section["empty"].truthy { Text(section["empty"].str).font(.callout).foregroundStyle(.secondary) }
                // At its own height up to a screenful, scrolling past that: a popover gives what
                // is inside no room of its own to yield.
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        ForEach(Array(section["rows"].array.enumerated()), id: \.offset) { _, row in
                            if mcp { server(row) } else { skill(row) }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(height: min(height, 440))
                if section["footer"].truthy { Text(section["footer"].str).font(.caption).foregroundStyle(.secondary) }
                Divider()
                Button(r["manage"].str) {
                    run.janusPanel[target] = nil
                    run.store.openLibrary(mcp ? .mcp : .skill)
                }
                .buttonStyle(.link).font(.caption)
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .task(id: run.store.libraryChanges) { await run.loadResources(target) }
    }

    private func server(_ row: JSON) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 8) {
                Text(row["name"].str).font(.system(.callout, design: .monospaced).weight(.medium))
                if !row["status"]["badge"].isNull { WarmBadge(badge: row["status"]["badge"]) }
            }
            if row["note"].truthy { Text(row["note"].str).font(.caption).foregroundStyle(Tone.amber.color).textSelection(.enabled) }
            if !row["status"].isNull {
                WarmLine(status: row["status"]) {
                    Task {
                        await run.store.warmMcp(row["item"].str)
                        await run.loadResources(target)
                    }
                }
            }
            Text(row["calls"].str).font(.caption).foregroundStyle(.secondary)
            if row["lastError"].truthy { Text(row["lastError"].str).font(.caption).foregroundStyle(Tone.red.color).textSelection(.enabled) }
            McpToolList(title: row["toolsTitle"].str, tools: row["tools"].array)
        }
    }

    private func skill(_ row: JSON) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 8) {
                Text(row["name"].str).font(.system(.callout, design: .monospaced).weight(.medium))
                Spacer(minLength: 8)
                if row["item"].truthy {
                    Button(L.text("查看")) { DocumentWindow.openSkill(run.store, id: row["item"].str, name: row["name"].str) }
                        .buttonStyle(.link).font(.caption).help(L.text("只读查看 SKILL.md"))
                }
            }
            if row["description"].truthy { Text(row["description"].str).font(.caption).foregroundStyle(.secondary).lineLimit(2) }
            Text(verbatim: "\(row["origin"].str) · \(row["used"].str)").font(.caption).foregroundStyle(.secondary)
            if row["skipped"].truthy { Text(row["skipped"].str).font(.caption).foregroundStyle(Tone.amber.color) }
        }
    }
}

/// Beside a server's name while it prepares or after it failed, as the service worded it
/// (`warmStatus.badge`).
package struct WarmBadge: View {
    let badge: JSON

    package init(badge: JSON) {
        self.badge = badge
    }

    package var body: some View {
        let (text, tone) = servedPill(badge)
        if tone == .red { Text(text).font(.caption).foregroundStyle(tone.color) } else { Pill(text, tone) }
    }
}

/// How preparing a server went: a command started once when added, so its packages are
/// downloaded before any run needs it, or a URL reached once; a server that can't start or
/// refuses its values shows here. The service writes the line (`warmStatus`); 「重新准备」 starts
/// it again.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router_cards
package struct WarmLine: View {
    let status: JSON
    let rewarm: () -> Void

    package init(status: JSON, rewarm: @escaping () -> Void) {
        self.status = status
        self.rewarm = rewarm
    }

    package var body: some View {
        let tone = status.tone()
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(status["text"].str).font(.caption).foregroundStyle(tone == .gray ? Color.secondary : tone.color).textSelection(.enabled)
            if status["rewarm"].truthy { Button(L.text("重新准备"), action: rewarm).buttonStyle(.link).font(.caption) }
        }
    }
}

/// The tools a server listed the last time it ran, folded under their count; each with what it
/// says of itself.
package struct McpToolList: View {
    let title: String
    let tools: [JSON]
    @Local private var open = false

    package init(title: String, tools: [JSON]) {
        self.title = title
        self.tools = tools
    }

    package var body: some View {
        if !tools.isEmpty {
            VStack(alignment: .leading, spacing: 3) {
                FoldButton(open: open, spacing: 4, hoverable: false) { open.toggle() } label: {
                    Text(title).font(.caption).foregroundStyle(.secondary)
                }
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                if open {
                    ForEach(Array(tools.enumerated()), id: \.offset) { _, t in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(t["name"].str).font(.system(.caption, design: .monospaced))
                            Text(t["description"].str).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                        }
                        .padding(.leading, 13)
                        .textSelection(.enabled)
                    }
                }
            }
        }
    }
}
