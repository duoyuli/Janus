import AppKit
import SwiftUI

// 另一个我: the personal wiki the assistant writes from what its sources bring in, Markdown pages
// in a folder the person can also edit in Obsidian (docs/domains/20261202-assistant.md). Every
// word, state and line is the server's (`wiki`, `GET /api/assistant/wiki/page`); these only lay
// it out and send what the person does.
// @project-doc docs/architecture/20261031-frontend.md#assistant

/// The wiki part of the context page: how often it is written, the suggestions on what the person
/// wrote, a way to start a page; then the pages by kind on the left and the one open on the right.
struct AssistantWiki: View {
    let store: AppStore
    let view: JSON
    @Local private var adding = false
    @Local private var name = ""
    @Local private var kind = ""

    var body: some View {
        let wiki = view["wiki"]
        AssistantContextLead(text: wiki["line"].str) {
            Button(L.text("在 Finder 中显示")) { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: wiki["path"].str)]) }
                .disabled(wiki["path"].str.isEmpty)
                .help(L.tilde(wiki["path"].str))
            Button(L.text("新建页")) {
                name = ""
                kind = wiki["kinds"].array.first?["kind"].str ?? ""
                adding = true
            }
        }
        Card { AssistantOrganizeRow(store: store, setup: view["setup"]) }
        if adding { newPage(wiki["kinds"].array) }
        let suggestions = wiki["suggestions"].array
        if !suggestions.isEmpty {
            Card(padding: 12, spacing: 10) {
                Text(L.text("要你看一眼的")).font(.headline)
                ForEach(Array(suggestions.enumerated()), id: \.element["id"].str) { i, s in
                    if i > 0 { Divider() }
                    AssistantSuggestionRow(store: store, suggestion: s)
                }
            }
            .font(.callout)
        }
        HStack(alignment: .top, spacing: 16) {
            list(wiki["groups"].array).frame(width: 240)
            Group {
                if let page = store.assistantWikiPage, store.assistantWikiName != nil {
                    AssistantWikiPage(store: store, page: page)
                } else if !wiki["groups"].array.isEmpty {
                    EmptyNote(L.text("在左边选一页看"))
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private func newPage(_ kinds: [JSON]) -> some View {
        Card {
            HStack {
                Picker(L.text("类型"), selection: $kind) {
                    ForEach(kinds, id: \.["kind"].str) { k in Text(k["label"].str).tag(k["kind"].str) }
                }
                .labelsHidden().fixedSize()
                TextField(L.text("页名，比如 某个项目"), text: $name).textFieldStyle(.roundedBorder).onSubmit(create)
                Button(L.text("创建"), action: create).buttonStyle(.primary)
                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || kind.isEmpty)
                Button(L.text("取消")) { adding = false }
            }
        }
    }

    private func create() {
        let n = name.trimmingCharacters(in: .whitespaces)
        guard !n.isEmpty, !kind.isEmpty else { return }
        Task { if await store.createWikiPage(n, kind: kind) { adding = false } }
    }

    private func list(_ groups: [JSON]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(groups, id: \.["kind"].str) { g in
                HStack(spacing: 6) {
                    Text(g["label"].str)
                    Text(verbatim: "\(g["pages"].array.count)").monospacedDigit()
                }
                .font(.caption).foregroundStyle(.secondary)
                .padding(.horizontal, 10).padding(.top, 8).padding(.bottom, 2)
                ForEach(g["pages"].array, id: \.["name"].str) { p in row(p) }
            }
        }
    }

    private func row(_ p: JSON) -> some View {
        let picked = store.assistantWikiName == p["name"].str
        return Button { Task { await store.openWikiPage(p["name"].str) } } label: {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(p["title"].str).font(.callout.weight(.semibold)).lineLimit(1)
                    if p["private"].truthy {
                        Image(systemName: "lock.fill").font(.caption2).foregroundStyle(.secondary)
                            .accessibilityLabel(L.text("私有页"))
                    }
                    if let tag = p["tag"].string { Pill(tag, .blue) }
                    Spacer(minLength: 0)
                    Text(verbatim: "\(p["items"].int ?? 0)").font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                }
                if !p["summary"].str.isEmpty {
                    Text(p["summary"].str).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                }
            }
            .padding(.horizontal, 10).padding(.vertical, 7)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(picked ? Color.card : .clear, in: RoundedRectangle(cornerRadius: 8))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(p["at"].str)
    }
}

/// One page of the wiki as the server reads it: its title, kind and other names, its summary and
/// items by section (what the person wrote marked 「你」, each source a marker to open), the free
/// lines the person wrote, the suggestions on it, and its history with the last change to undo.
/// Its own actions: edit its Markdown, open it in Obsidian or Finder, delete it (asked inline).
struct AssistantWikiPage: View {
    let store: AppStore
    let page: JSON
    @Local private var editing = false
    @Local private var deleting = false
    @Local private var history = false

    var body: some View {
        let name = page["name"].str
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(page["title"].str).font(.display(.title2)).textSelection(.enabled)
                        if page["private"].truthy {
                            Image(systemName: "lock.fill").foregroundStyle(.secondary).accessibilityLabel(L.text("私有页"))
                        }
                    }
                    Text(verbatim: ([page["kindLabel"].str] + page["aliases"].strings).joined(separator: " · "))
                        .font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 8)
                Button(L.text("改这一页")) { editing = true }
                Button(L.text("在 Obsidian 中打开")) { openInObsidian(page["path"].str) }
                Button(L.text("在 Finder 中显示")) { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: page["path"].str)]) }
                MoreMenu(label: L.text("这一页的操作")) {
                    Button(L.text("删除这一页…"), role: .destructive) { deleting = true }
                }
            }
            if deleting {
                Note(text: L.text("删除「\(page["title"].str)」？助理之后不再用它；历史里还留着。"), tone: .red) {
                    Button(L.text("取消")) { deleting = false }
                    Button(L.text("删除")) { deleting = false; Task { await store.deleteWikiPage(name) } }
                        .buttonStyle(.primary)
                }
            }
            Text(page["note"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if !page["summary"].str.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(page["summary"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    if page["summaryMine"].truthy { MineBadge() }
                }
            }
            ForEach(Array(page["sections"].array.enumerated()), id: \.offset) { _, s in section(s) }
            let suggestions = page["suggestions"].array
            if !suggestions.isEmpty {
                Card(padding: 12, spacing: 10) {
                    ForEach(Array(suggestions.enumerated()), id: \.element["id"].str) { i, s in
                        if i > 0 { Divider() }
                        AssistantSuggestionRow(store: store, suggestion: s, showPage: false)
                    }
                }
                .font(.callout)
            }
            DisclosureGroup(isExpanded: $history) {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(page["history"].array, id: \.["commit"].str) { h in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(verbatim: "\(h["who"].str) · \(h["line"].str)").fixedSize(horizontal: false, vertical: true)
                            Spacer(minLength: 8)
                            Text(h["at"].str).font(.caption).foregroundStyle(.secondary)
                            if h["canUndo"].truthy {
                                Button(L.text("撤销这次修改")) { Task { await store.restoreWikiPage(name, commit: h["commit"].str) } }
                                    .buttonStyle(.link)
                            }
                        }
                    }
                }
                .font(.callout)
                .padding(.top, 6)
            } label: {
                Text(L.text("历史")).font(.headline)
            }
        }
        .sheet(isPresented: $editing) { AssistantWikiEditor(store: store, page: page) }
        .onChange(of: name) {
            deleting = false
            history = false
        }
    }

    private func section(_ s: JSON) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(s["heading"].str).font(.headline)
            ForEach(s["items"].array, id: \.["id"].str) { item in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(verbatim: "·").foregroundStyle(.secondary)
                    Text(item["text"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    if item["mine"].truthy { MineBadge() }
                    ForEach(item["refs"].array, id: \.["id"].str) { r in WikiRef(ref: r) }
                }
            }
            ForEach(Array(s["notes"].array.enumerated()), id: \.offset) { _, n in
                Text(n.str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
            }
        }
    }

    /// Obsidian opens a file of a folder it has as a vault; the folder is the wiki's.
    private func openInObsidian(_ path: String) {
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-._~")
        guard let encoded = path.addingPercentEncoding(withAllowedCharacters: allowed),
              let url = URL(string: "obsidian://open?path=\(encoded)"),
              NSWorkspace.shared.urlForApplication(toOpen: url) != nil
        else {
            store.show(L.text("没找到 Obsidian：装上后把这个文件夹作为仓库打开"))
            return
        }
        NSWorkspace.shared.open(url)
    }
}

/// What the person wrote, beside it: the assistant does not change it, only suggests.
private struct MineBadge: View {
    var body: some View {
        Text(L.text("你")).font(.caption2.weight(.semibold)).foregroundStyle(Tone.blue.color)
            .padding(.horizontal, 5).padding(.vertical, 1)
            .background(Tone.blue.color.opacity(0.12), in: Capsule())
            .help(L.text("你写的，助理不会改"))
    }
}

/// A source of an item, as a small marker; a click shows what it rests on: the words, where they
/// came from and when.
private struct WikiRef: View {
    let ref: JSON
    @Local private var open = false

    var body: some View {
        Button { open = true } label: {
            Text(verbatim: ref["id"].str).font(.caption2.monospacedDigit()).foregroundStyle(.secondary).baselineOffset(4)
        }
        .buttonStyle(.plain)
        .help(ref["quote"].str)
        .popover(isPresented: $open, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 6) {
                if !ref["title"].str.isEmpty { Text(ref["title"].str).font(.headline) }
                Text(ref["quote"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                Text(verbatim: [ref["source"].str, ref["at"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.secondary)
            }
            .popoverBody()
        }
    }
}

/// A page's Markdown to edit as a whole, as Obsidian would; 「保存」 writes it as the person's
/// change, Cancel (Esc) asks before edits go.
struct AssistantWikiEditor: View {
    let store: AppStore
    let page: JSON
    @Local private var text = ""
    @Local private var busy = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        SheetLayout(title: L.text("改「\(page["title"].str)」"), subtitle: L.tilde(page["path"].str), scrolls: false) {
            TextArea(text: $text, minHeight: 360, mono: true, label: L.text("这一页的 Markdown"))
        } footer: {
            SheetActions(primary: L.text("保存"), dirty: text != page["text"].str, busy: busy, disabled: text == page["text"].str) {
                busy = true
                Task {
                    if await store.saveWikiPage(page["name"].str, text: text) { dismiss() }
                    busy = false
                }
            }
        }
        .frame(minWidth: 640, idealWidth: 720, minHeight: 480, idealHeight: 620)
        .onAppear { text = page["text"].str }
    }
}
