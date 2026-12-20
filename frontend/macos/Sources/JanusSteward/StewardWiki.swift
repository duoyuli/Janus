import AppKit
import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// Wiki: the personal wiki the steward keeps from what its sources bring in, Markdown pages in a
// folder for each kind that the person can also edit in Obsidian (docs/domains/20261202-steward.md).
// Every word, state and line is the server's (`wiki`, `GET /api/steward/wiki/page`); these only
// lay it out and send what the person does.

/// The wiki part of the backstage page: when the steward last looked over what came in and next
/// will (with a way to look now), how often it looks and what it does at night, the Git
/// repository it syncs to, the suggestions on what the person wrote, a way to start a page;
/// then the pages on the left (the person's own first, the others by kind, each kind folded to
/// its latest few) and the one open on the right.
// @project-doc docs/architecture/20261206-macos_steward_pages.md#steward_wiki
struct StewardWiki: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    @Environment(\.reveal) private var reveal
    @Local private var adding = false
    @Local private var name = ""
    @Local private var kind = ""
    @Local private var query = ""
    /// The kinds whose rest the person opened past the first few.
    @Local private var unfolded: Set<String> = []
    /// The kinds the person closed, kept on this Mac.
    @AppStorage("janus.stewardWikiClosed", store: .janus) private var closed = ""

    var body: some View {
        let wiki = view["wiki"]
        let status = wiki["status"]
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if status != .null {
                Text(status["line"].str).font(.callout).foregroundStyle(.secondary)
                Button(status["action"].str) { Task { await steward.organizeStewardNow() } }
                    .buttonStyle(.link).font(.callout)
                    .disabled(status["busy"].truthy)
            }
            Spacer(minLength: 8)
            Button(L.text("新建页")) {
                name = ""
                kind = wiki["kinds"].array.first?["kind"].str ?? ""
                adding = true
            }
            MoreMenu(label: L.text("Wiki 的操作")) {
                Button(L.text("在 Finder 中显示")) { reveal(URL(fileURLWithPath: wiki["path"].str)) }
                    .disabled(wiki["path"].str.isEmpty)
            }
        }
        if let f = Problem(status["failure"]) { ProblemNote(problem: f, store: store) }
        if status != .null { interval(status) }
        if wiki["remote"] != .null { StewardWikiRemote(store: store, steward: steward, remote: wiki["remote"]) }
        if adding { newPage(wiki["kinds"].array) }
        let suggestions = wiki["suggestions"].array
        if !suggestions.isEmpty {
            Card(padding: 12, spacing: 10) {
                Text(L.text("要你看一眼的")).font(.headline)
                ForEach(Array(suggestions.enumerated()), id: \.element["id"].str) { i, s in
                    if i > 0 { Divider() }
                    StewardSuggestionRow(steward: steward, suggestion: s)
                }
            }
            .font(.callout)
        }
        if let empty = wiki["empty"].string {
            EmptyNote(empty)
        } else {
            HStack(alignment: .top, spacing: 16) {
                list(wiki).frame(width: 220)
                Group {
                    if let page = steward.stewardWikiPage, steward.stewardWikiName != nil {
                        StewardWikiPage(store: store, steward: steward, page: page)
                    } else {
                        EmptyNote(L.text("在左边选一页看"))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    /// How often it looks over what came in and when it reviews the pages each night, chosen right
    /// here, each followed by what it does: the lines under the header, as the sources have theirs.
    private func interval(_ status: JSON) -> some View {
        let setup = view["setup"]
        let chosen = Binding(get: { setup["organizeMinutes"].int ?? 0 }, set: { m in Task { await steward.setStewardOrganize(minutes: m) } })
        let night = Binding(get: { setup["revisitAt"].str }, set: { at in Task { await steward.setStewardRevisit(at: at) } })
        return VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Picker(L.text("多久归纳一次"), selection: chosen) {
                    ForEach(setup["organizeChoices"].array, id: \.self) { c in Text(c["label"].str).tag(c["minutes"].int ?? 0) }
                }
                .labelsHidden().fixedSize().controlSize(.small)
                Text(status["note"].str).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Picker(L.text("每天几点回看"), selection: night) {
                    ForEach(setup["revisitChoices"].array, id: \.self) { c in Text(c["label"].str).tag(c["at"].str) }
                }
                .labelsHidden().fixedSize().controlSize(.small)
                Text(status["revisitNote"].str).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
        .font(.caption)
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
        Task { if await steward.createWikiPage(n, kind: kind) { adding = false } }
    }

    /// The pages: a field to find one by name, the person's own page, then each kind under its
    /// header. While something is typed, every kind shows only the pages whose names hold it.
    private func list(_ wiki: JSON) -> some View {
        let q = query.trimmingCharacters(in: .whitespaces)
        let match = { (p: JSON) in q.isEmpty || p["title"].str.localizedCaseInsensitiveContains(q) }
        return VStack(alignment: .leading, spacing: 2) {
            TextField(L.text("找一页"), text: $query).textFieldStyle(.roundedBorder).padding(.bottom, 6)
            if wiki["me"] != .null, match(wiki["me"]) {
                row(wiki["me"], symbol: "person.crop.circle", indent: false)
            }
            ForEach(wiki["groups"].array, id: \.["kind"].str) { g in
                let k = g["kind"].str
                let all = g["top"].array + g["rest"].array
                if q.isEmpty {
                    let open = !closedKinds.contains(k)
                    header(g, open: open)
                    if open {
                        ForEach(unfolded.contains(k) ? all : g["top"].array, id: \.["name"].str) { p in row(p) }
                        if let more = g["more"].string, !unfolded.contains(k) {
                            Button { withAnimation(Motion.quick) { _ = unfolded.insert(k) } } label: {
                                Text(verbatim: "\(more) ›").font(.caption).foregroundStyle(.secondary)
                                    .padding(.leading, 34).padding(.vertical, 4)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                } else if all.contains(where: match) {
                    header(g, open: true, toggles: false)
                    ForEach(all.filter(match), id: \.["name"].str) { p in row(p) }
                }
            }
        }
    }

    private var closedKinds: Set<String> { Set(closed.split(separator: ",").map(String.init)) }

    /// A kind's header: its icon, name and how many pages, a click to fold it.
    private func header(_ g: JSON, open: Bool, toggles: Bool = true) -> some View {
        let k = g["kind"].str
        return Button {
            guard toggles else { return }
            var c = closedKinds
            if c.contains(k) { c.remove(k) } else { c.insert(k) }
            withAnimation(Motion.quick) { closed = c.sorted().joined(separator: ",") }
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "chevron.right").font(.system(size: 8, weight: .semibold))
                    .rotationEffect(.degrees(open ? 90 : 0)).frame(width: 10)
                Image(systemName: (WikiPageKind(rawValue: k) ?? .other).symbol).frame(width: 16).accessibilityHidden(true)
                Text(g["label"].str)
                Text(verbatim: "\(g["count"].int ?? 0)").monospacedDigit()
                Spacer(minLength: 0)
            }
            .font(.caption.weight(.medium)).foregroundStyle(.secondary)
            .padding(.horizontal, 6).padding(.top, 10).padding(.bottom, 3)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
    }

    /// A page: its name, a dot when the steward changed it since the person last opened it.
    private func row(_ p: JSON, symbol: String? = nil, indent: Bool = true) -> some View {
        let picked = steward.stewardWikiName == p["name"].str
        return Button { Task { await steward.openWikiPage(p["name"].str) } } label: {
            HStack(spacing: 6) {
                if let symbol { Image(systemName: symbol).foregroundStyle(.secondary).frame(width: 16).accessibilityHidden(true) }
                Text(p["title"].str).font(.callout.weight(p["unseen"].truthy ? .semibold : .regular)).lineLimit(1)
                if p["private"].truthy {
                    Image(systemName: "lock.fill").font(.caption2).foregroundStyle(.secondary)
                        .accessibilityLabel(L.text("私有页"))
                }
                Spacer(minLength: 0)
                if p["unseen"].truthy {
                    Circle().fill(Color.accent).frame(width: 6, height: 6)
                        .help(L.text("管家改过，你还没看"))
                        .accessibilityLabel(L.text("管家改过，你还没看"))
                }
            }
            .padding(.leading, indent ? 34 : 6).padding(.trailing, 8).padding(.vertical, 5)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(picked ? Color.card : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// Words with links to other pages, as the server cut them (`parts`): a link opens its page.
private struct WikiWords: View {
    let steward: StewardStore
    let parts: [JSON]

    var body: some View {
        var text = AttributedString()
        for p in parts {
            var piece = AttributedString(p["text"].str)
            if let page = p["page"].string, let url = URL(string: "janus-wiki:" + (page.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? "")) {
                piece.link = url
                piece.foregroundColor = Color.accent
            }
            text += piece
        }
        return Text(text)
            .fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled)
            .environment(\.openURL, OpenURLAction { url in
                guard url.scheme == "janus-wiki", let page = url.absoluteString.dropFirst("janus-wiki:".count).removingPercentEncoding else {
                    return .systemAction
                }
                Task { await steward.openWikiPage(page) }
                return .handled
            })
    }
}

/// One page of the wiki as the server reads it: its title, who changed it last and when, its
/// summary and items by section (what the person wrote marked 「你」, each source a number to
/// open, links to other pages), the free lines the person wrote, the follow-ups about it, the
/// suggestions on it, the pages that mention it, and its history with the last change to undo.
/// Its own actions: edit its Markdown; open it in Obsidian or Finder and delete it (asked
/// inline) from its menu.
struct StewardWikiPage: View {
    let store: AppStore
    let steward: StewardStore
    let page: JSON
    @Environment(\.reveal) private var reveal
    @Environment(\.openURL) private var openURL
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
                    Text(verbatim: ([page["meta"].str] + page["aliases"].strings).joined(separator: " · "))
                        .font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 8)
                Button(L.text("改这一页")) { store.show(.wikiPage(page)) }
                MoreMenu(label: L.text("这一页的操作")) {
                    Button(L.text("在 Obsidian 中打开")) { openInObsidian(page["path"].str) }
                    Button(L.text("在 Finder 中显示")) { reveal(URL(fileURLWithPath: page["path"].str)) }
                    Divider()
                    Button(L.text("删除这一页…"), role: .destructive) { deleting = true }
                }
            }
            if let tidy = page["tidy"].string {
                Note(text: tidy, tone: .amber)
            }
            // On the person's own page: what chats and teams get of it (「关于你」), as the server says.
            if let about = page["aboutYou"].string {
                Label(about, systemImage: "person.crop.circle").font(.caption).foregroundStyle(.secondary)
            }
            if deleting {
                Note(text: L.text("删除「\(page["title"].str)」？管家之后不再用它；历史里还留着。"), tone: .red) {
                    Button(L.text("取消")) { deleting = false }
                    Button(L.text("删除")) { deleting = false; Task { await steward.deleteWikiPage(name) } }
                        .buttonStyle(.primary)
                }
            }
            if !page["summary"].str.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    WikiWords(steward: steward, parts: page["summaryParts"].array)
                    if page["summaryMine"].truthy { MineBadge() }
                }
            }
            ForEach(Array(page["sections"].array.enumerated()), id: \.offset) { _, s in section(s) }
            let followUps = page["followUps"].array
            if !followUps.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text(L.text("相关的跟进")).font(.headline)
                    ForEach(followUps, id: \.["id"].str) { f in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Image(systemName: "circle").font(.caption2).foregroundStyle(.secondary).accessibilityHidden(true)
                            Text(f["text"].str).fixedSize(horizontal: false, vertical: true)
                            if let due = f["due"].string { Text(due).font(.caption).foregroundStyle(.secondary) }
                        }
                    }
                }
            }
            let suggestions = page["suggestions"].array
            if !suggestions.isEmpty {
                Card(padding: 12, spacing: 10) {
                    ForEach(Array(suggestions.enumerated()), id: \.element["id"].str) { i, s in
                        if i > 0 { Divider() }
                        StewardSuggestionRow(steward: steward, suggestion: s, showPage: false)
                    }
                }
                .font(.callout)
            }
            Divider()
            let backlinks = page["backlinks"].array
            if !backlinks.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(L.text("提到这一页的：")).foregroundStyle(.secondary)
                    ForEach(backlinks, id: \.["name"].str) { b in
                        Button(b["title"].str) { Task { await steward.openWikiPage(b["name"].str) } }.buttonStyle(.link)
                    }
                }
                .font(.callout)
            }
            Text(page["note"].str).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            DisclosureGroup(isExpanded: $history) {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(page["history"].array, id: \.["commit"].str) { h in
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(verbatim: "\(h["who"].str) · \(h["line"].str)").fixedSize(horizontal: false, vertical: true)
                            Spacer(minLength: 8)
                            Text(h["at"].str).font(.caption).foregroundStyle(.secondary)
                            if h["canUndo"].truthy {
                                Button(L.text("撤销这次修改")) { Task { await steward.restoreWikiPage(name, commit: h["commit"].str) } }
                                    .buttonStyle(.link)
                            }
                        }
                    }
                }
                .font(.callout)
                .padding(.top, 6)
            } label: {
                Text(L.text("历史")).font(.callout).foregroundStyle(.secondary)
            }
        }
        .onChange(of: name) {
            deleting = false
            history = false
        }
    }

    private func section(_ s: JSON) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if !s["heading"].str.isEmpty { Text(s["heading"].str).font(.headline) }
            ForEach(s["items"].array, id: \.["id"].str) { item in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(verbatim: "·").foregroundStyle(.secondary)
                    WikiWords(steward: steward, parts: item["parts"].array)
                    if item["mine"].truthy { MineBadge() }
                    HStack(spacing: 2) {
                        ForEach(item["refs"].array, id: \.["id"].str) { r in WikiRef(ref: r) }
                    }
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
        openURL(url)
    }
}

/// What the person wrote, beside it: the steward does not change it, only suggests.
private struct MineBadge: View {
    var body: some View {
        Text(L.text("你")).font(.caption2.weight(.semibold)).foregroundStyle(Tone.blue.color)
            .padding(.horizontal, 5).padding(.vertical, 1)
            .background(Tone.blue.color.opacity(0.12), in: Capsule())
            .help(L.text("你写的，管家不会改"))
    }
}

/// A source of an item, as its number through the page; a click shows what it rests on: the
/// words, where they came from and when.
private struct WikiRef: View {
    let ref: JSON
    @Local private var open = false

    var body: some View {
        Button { open = true } label: {
            Text(verbatim: "\(ref["n"].int ?? 0)").font(.caption2.monospacedDigit()).foregroundStyle(Color.accent).baselineOffset(5)
        }
        .buttonStyle(.plain)
        .help(ref["quote"].str)
        .accessibilityLabel(L.text("出处 \(ref["n"].int ?? 0)"))
        .popover(isPresented: $open, width: Popover.width) {
            VStack(alignment: .leading, spacing: 6) {
                if !ref["title"].str.isEmpty { Text(ref["title"].str).font(.headline) }
                Text(ref["quote"].str).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                Text(verbatim: [ref["source"].str, ref["at"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

/// A page's Markdown to edit as a whole, as Obsidian would; 「保存」 writes it as the person's
/// change over the text it began from (the server refuses it when the page changed meanwhile),
/// Cancel (Esc) asks before edits go.
package struct StewardWikiEditor: View {
    let steward: StewardStore
    let page: JSON
    @Local private var text = ""
    @Local private var base = ""
    @Local private var busy = false
    @Environment(\.dismiss) private var dismiss

    package init(steward: StewardStore, page: JSON) {
        self.steward = steward
        self.page = page
    }

    package var body: some View {
        SheetLayout(title: L.text("改「\(page["title"].str)」"), subtitle: L.tilde(page["path"].str), scrolls: false) {
            TextArea(text: $text, minHeight: 360, mono: true, label: L.text("这一页的 Markdown"))
        } footer: {
            SheetActions(primary: L.text("保存"), dirty: text != page["text"].str, busy: busy, disabled: text == page["text"].str) {
                $busy.run {
                    if await steward.saveWikiPage(page["name"].str, text: text, base: base) { dismiss() }
                }
            }
        }
        .frame(minWidth: 640, idealWidth: 720, minHeight: 480, idealHeight: 620)
        .onAppear {
            text = page["text"].str
            base = page["text"].str
        }
    }
}
