import AppKit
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
struct SessionResources: View {
    let run: RecordModel
    let target: SessionTarget
    /// Which panel: the session's MCP servers or its skills.
    let command: Served.Session.JanusCommand
    /// How tall the panel may be: the room over the composer.
    let room: CGFloat

    var body: some View {
        AtMost(height: min(room, 560)) { panel }
            .background(HoldsBottom())
            .task(id: ["\(run.store.libraryChanges)", L.serverLanguage]) { await run.loadResources(target) }
    }

    private var panel: some View {
        let mcp = command == .mcp
        return VStack(alignment: .leading, spacing: 10) {
            if let r = run.sessionResources[target] {
                let section = r[mcp ? "mcp" : "skills"]
                VStack(alignment: .leading, spacing: 2) {
                    Text(section["title"].str).font(.strong)
                    Text(section["caption"].str).font(.note).foregroundStyle(Color.faint)
                }
                if section["empty"].truthy { Text(section["empty"].str).font(.note).foregroundStyle(.secondary) }
                // The part that scrolls when the panel is taller than it may be.
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        ForEach(Array(section["rows"].array.enumerated()), id: \.offset) { _, row in
                            if mcp { server(row) } else { skill(row) }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .scrollBounceBehavior(.basedOnSize)
                if section["footer"].truthy { Text(section["footer"].str).font(.note).foregroundStyle(Color.faint) }
                Color.line.frame(height: 1)
                Button(r["manage"].str) {
                    run.janusPanel[target] = nil
                    run.store.openLibrary(mcp ? .mcp : .skill)
                }
                .buttonStyle(.textLink).font(.note)
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
    }

    private func server(_ row: JSON) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 8) {
                Text(row["name"].str).font(.mono)
                if !row["status"]["badge"].isNull { WarmBadge(badge: row["status"]["badge"]) }
            }
            if row["note"].truthy { Text(row["note"].str).font(.note).foregroundStyle(Color.you).selectable() }
            if !row["status"].isNull {
                WarmLine(status: row["status"]) {
                    Task {
                        await run.store.warmMcp(row["item"].str)
                        await run.loadResources(target)
                    }
                }
            }
            Text(row["calls"].str).font(.note).foregroundStyle(Color.faint)
            if row["lastError"].truthy { Text(row["lastError"].str).font(.note).foregroundStyle(Color.you).selectable() }
            McpToolList(title: row["toolsTitle"].str, tools: row["tools"].array)
        }
    }

    private func skill(_ row: JSON) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 8) {
                Text(row["name"].str).font(.mono)
                Spacer(minLength: 8)
                if row["item"].truthy {
                    Button(L.text("查看")) { DocumentWindow.openSkill(run.store, id: row["item"].str, name: row["name"].str) }
                        .buttonStyle(.textLink).font(.note).help(L.text("只读查看 SKILL.md"))
                }
            }
            if row["description"].truthy { Text(row["description"].str).font(.note).foregroundStyle(Color.faint).lineLimit(2) }
            Text(verbatim: "\(row["origin"].str) · \(row["used"].str)").font(.note).foregroundStyle(Color.faint)
            if row["skipped"].truthy { Text(row["skipped"].str).font(.note).foregroundStyle(Color.you) }
        }
    }
}

/// Content at its own height, or at `height` when it is taller, where a scroll view in it gives way.
/// A popover asks what is in it for its own height only, and measuring that in one pass opens it at
/// its size: a height learnt after it opened makes it grow.
private struct AtMost: Layout {
    let height: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let content = subviews.first else { return .zero }
        let own = content.sizeThatFits(.init(width: proposal.width, height: nil))
        return own.height <= height ? own : content.sizeThatFits(.init(width: proposal.width, height: height))
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: b.origin, proposal: .init(b.size))
    }
}

/// Behind the content of a popover that opens over what it belongs to: as the content grows or
/// shrinks, the popover keeps its bottom where it is. macOS keeps the top, so one that opened small
/// (still reading what it shows) grew down over the composer.
private struct HoldsBottom: NSViewRepresentable {
    func makeNSView(context: Context) -> Holder { Holder() }
    func updateNSView(_ view: Holder, context: Context) {}

    final class Holder: NSView {
        /// Where the popover was before its size changed.
        private var last = CGRect.zero

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            NotificationCenter.default.removeObserver(self)
            guard let window else { return }
            last = window.frame
            NotificationCenter.default.addObserver(self, selector: #selector(moved), name: NSWindow.didMoveNotification, object: window)
            NotificationCenter.default.addObserver(self, selector: #selector(resized), name: NSWindow.didResizeNotification, object: window)
        }

        /// Placed, or following what it belongs to; a move that comes with a new size is `resized`'s.
        @objc private func moved() {
            if let window, window.frame.size == last.size { last = window.frame }
        }

        /// In the same pass as the new size, before anything is drawn at the wrong place.
        @objc private func resized() {
            guard let window else { return }
            let grown = window.frame, was = last
            last = grown
            guard window.isVisible, grown.height != was.height, abs(grown.maxY - was.maxY) < 1 else { return }
            last.origin.y = was.minY
            window.setFrameOrigin(last.origin)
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
        if tone == .red { Text(text).font(.note).foregroundStyle(tone.color) } else { Pill(text, tone) }
    }
}

/// How preparing a server went: a command started once when added, so its packages are
/// downloaded before any run needs it, or a URL reached once; a server that can't start or
/// refuses its values shows here. The service writes the line (`warmStatus`); 「重新准备」 starts
/// it again.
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
            Text(status["text"].str).font(.note).foregroundStyle(tone == .gray ? Color.dim : tone.color).selectable()
            if status["rewarm"].truthy { Button(L.text("重新准备"), action: rewarm).buttonStyle(.textLink).font(.note) }
        }
    }
}

/// The tools a server listed the last time it ran, folded under their count; each with what it
/// says of itself.
package struct McpToolList: View {
    let title: String
    let tools: [JSON]
    @Local private var open = false
    @Local private var foldId = UUID()

    package init(title: String, tools: [JSON]) {
        self.title = title
        self.tools = tools
    }

    package var body: some View {
        if !tools.isEmpty {
            VStack(alignment: .leading, spacing: 3) {
                FoldLine(open: open) { open.toggle() } label: { Text(title) }
                    .probedButton(title, id: foldId) { open.toggle() }
                if open {
                    ForEach(Array(tools.enumerated()), id: \.offset) { _, t in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(t["name"].str).font(.mono)
                            Text(t["description"].str).font(.note).foregroundStyle(Color.faint).lineLimit(2)
                        }
                        .padding(.leading, 17)
                        .selectable()
                    }
                }
            }
        }
    }
}
