import SwiftUI

/// What `/janus:mcp` and `/janus:skills` open over a composer: what reached this session from the
/// resource library, as the service wrote it (`GET /api/runs/{id}/resources`). Each MCP server
/// with how preparing it went, how often this session called it and the tools it listed; each
/// skill with where it came from and how often this session read it, its SKILL.md a click away.
/// View and 「重新准备」 only; the footer opens Settings › 资源库. Read again when the library
/// changes (the global stream's `library`).
// @project-doc docs/architecture/20261213-macos_session_card.md#session_resources
struct SessionResources: View {
    let run: RunModel
    let target: SessionTarget
    /// Which panel: the session's MCP servers or its skills.
    let command: Conversation.JanusCommand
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
        .popoverBody(width: mcp ? Popover.wide : Popover.table)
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
