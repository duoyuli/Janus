import AppKit
import JanusBase
import JanusDesign
import JanusState
import SwiftUI

// Wiki: the personal wiki the steward keeps from what its sources bring in, Markdown pages in a
// folder for each kind that the person can also edit in Obsidian.
// Every word, state and line is the server's (`wiki`, `GET /api/steward/wiki/page`); these only
// lay it out and send what the person does.

/// Wiki: a field to find a page, a new page, a look over what came in now; the pages on the left
/// (the person's own first, the others by kind) and the one open beside them. The suggestions on what
/// the person wrote are on their pages, with a line each here until then. When it looks and what it
/// syncs to are in the steward's settings; here only what went wrong with them, or waits on the person.
struct StewardWiki: View {
    let store: AppStore
    let steward: StewardStore
    let view: JSON
    @Local private var adding = false
    @Local private var query = ""
    /// The kinds whose rest the person opened past the first few.
    @Local private var whole: Set<String> = []

    var body: some View {
        let wiki = view["wiki"], status = wiki["status"], remote = wiki["remote"]
        HStack(spacing: 8) {
            TextField(L.text("在 Wiki 里找"), text: $query).field()
            Button(L.text("新建页")) { adding = true }
                .popover(isPresented: $adding, width: Popover.width) { NewWikiPage(steward: steward, kinds: wiki["kinds"].array) { adding = false } }
            if let action = status["action"].string {
                Button(action) { Task { await steward.organizeStewardNow() } }.disabled(status["busy"].truthy)
            }
        }
        .buttonStyle(.line).controlSize(.small)
        .padding(.bottom, 12)
        if let f = Problem(status["failure"]) { ProblemNote(problem: f, store: store).padding(.bottom, 12) }
        // What only the person can settle about the sync is asked here too, where its pages are.
        WikiSyncNotes(store: store, steward: steward, remote: remote)
        let suggestions = wiki["suggestions"].array.filter { $0["page"].str != steward.stewardWikiName }
        if !suggestions.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                BlockTitle(L.text("要你看一眼的"), waiting: suggestions.count)
                ForEach(suggestions, id: \.["id"].str) { s in
                    Line { Task { await steward.openWikiPage(s["page"].str) } } content: { TwoLines(s["page"].str, s["line"].str) }
                }
            }
            .padding(.bottom, 16)
        }
        if let empty = wiki["empty"].string {
            EmptyNote(empty)
        } else {
            HStack(alignment: .top, spacing: 18) {
                pages(wiki).frame(width: 184)
                Group {
                    if let page = steward.stewardWikiPage, steward.stewardWikiName != nil {
                        StewardWikiPage(store: store, steward: steward, page: page)
                    } else {
                        EmptyNote(L.text("在左边选一页看"))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .task {
                if steward.stewardWikiName == nil, let me = wiki["me"]["name"].string { await steward.openWikiPage(me) }
            }
        }
    }

    /// The pages of a kind the list shows. The one `open` beside it is always among them: a link may lead into
    /// a folded kind, and a page falls back among the rest once it is seen.
    static func listed(_ group: JSON, folded: Bool, whole: Bool, open: (JSON) -> Bool) -> [JSON] {
        let top = group["top"].array, rest = group["rest"].array
        if folded { return (top + rest).filter(open) }
        return top + (whole ? rest : rest.filter(open))
    }

    /// How many the list does not show until the rest is asked for: the page `open` beside it is there already.
    static func left(_ group: JSON, open: (JSON) -> Bool) -> Int { group["rest"].array.count { !open($0) } }

    /// The pages: the person's own, then each kind under its name, folded or with its latest few and the
    /// rest at a click.
    private func pages(_ wiki: JSON) -> some View {
        let q = query.trimmingCharacters(in: .whitespaces)
        let match = { (p: JSON) in q.isEmpty || p["title"].str.localizedCaseInsensitiveContains(q) }
        return VStack(alignment: .leading, spacing: 1) {
            if !wiki["me"].isNull, match(wiki["me"]) { WikiListRow(steward: steward, page: wiki["me"], me: true) }
            ForEach(wiki["groups"].array, id: \.["kind"].str) { g in
                let kind = g["kind"].str, open = !q.isEmpty || !steward.wikiFolded.contains(kind)
                let whole = !q.isEmpty || whole.contains(kind)
                let shown = Self.listed(g, folded: !open, whole: whole, open: steward.shows).filter(match)
                if q.isEmpty || !shown.isEmpty {
                    WikiKind(group: g, open: open, toggle: q.isEmpty ? { withAnimation(Motion.quick) { steward.foldWiki(kind) } } : nil)
                    ForEach(shown, id: \.["name"].str) { WikiListRow(steward: steward, page: $0) }
                    let left = Self.left(g, open: steward.shows)
                    if open, !whole, left > 0 {
                        Button { withAnimation(Motion.quick) { _ = self.whole.insert(kind) } } label: {
                            Text(L.text("还有 \(left) 个")).font(.note).foregroundStyle(Color.faint).wikiRow()
                        }
                        .buttonStyle(.plain)
                        .hoverable(Radius.control)
                    }
                }
            }
        }
    }
}

private extension View {
    /// The room of a page's line in the list: its words start under the name of its kind.
    func wikiRow() -> some View {
        padding(.leading, 26).padding(.trailing, 8).frame(maxWidth: .infinity, minHeight: 28, alignment: .leading).contentShape(Rectangle())
    }
}

/// The name of a kind of pages over them, with how many are new to the person and how many there are. A
/// click folds them; while the list is searched all that match show, and there is nothing to fold (`toggle` nil).
private struct WikiKind: View {
    let group: JSON
    let open: Bool
    let toggle: (() -> Void)?
    @Local private var id = UUID()

    var body: some View {
        let name = group["label"].str
        let line = HStack(spacing: 6) {
            Image(systemName: "chevron.down").font(.icon(.small, .semibold)).foregroundStyle(Color.faint)
                .rotationEffect(.degrees(open ? 0 : -90)).frame(width: 12).opacity(toggle == nil ? 0 : 1).accessibilityHidden(true)
            Text(name).font(.note.weight(.semibold)).lineLimit(1)
            Spacer(minLength: 0)
            Group {
                if let fresh = group["fresh"].string { Text(fresh).fontWeight(.medium).foregroundStyle(Color.accent) }
                Text(verbatim: "\(group["count"].int ?? 0)").foregroundStyle(Color.faint)
            }
            .font(.fine).lineLimit(1).fixedSize()
        }
        .padding(.horizontal, 8).frame(minHeight: 30).contentShape(Rectangle())
        Group {
            if let toggle {
                let label = open ? L.text("折叠 \(name)") : L.text("展开 \(name)")
                Button(action: toggle) { line }.buttonStyle(.plain).hoverable(Radius.control).help(label)
                    .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                    .probedButton(label, id: id, action: toggle)
            } else {
                line.accessibilityElement(children: .combine)
            }
        }
        .accessibilityAddTraits(.isHeader)
        .padding(.top, 8)
    }
}

/// A page in the list: its name, which stands out while the person has not seen what the steward changed
/// in it. The person's own (`me`) is over the kinds, has a picture and always stands out, so a word
/// at its end says so there.
private struct WikiListRow: View {
    let steward: StewardStore
    let page: JSON
    var me = false

    var body: some View {
        let picked = steward.shows(page), unseen = page["unseen"].truthy, title = page["title"].str
        Button { Task { await steward.openWikiPage(page["name"].str) } } label: {
            HStack(spacing: 5) {
                Text(title).font(unseen || me ? .strong : .text).foregroundStyle(unseen || me || picked ? Color.ink : .dim).lineLimit(1)
                if page["private"].truthy {
                    Image(systemName: "lock.fill").font(.icon(.mini)).foregroundStyle(Color.faint(on: picked)).accessibilityLabel(L.text("私有页"))
                }
                Spacer(minLength: 0)
                if me, unseen { Text(L.text("新")).font(.fine.weight(.medium)).foregroundStyle(Color.accent).accessibilityHidden(true) }
            }
            .wikiRow()
            .overlay(alignment: .leading) {
                if me {
                    Image(systemName: "person.crop.circle").font(.icon(.regular)).foregroundStyle(Color.faint(on: picked))
                        .frame(width: 12).padding(.leading, 8).accessibilityHidden(true)
                }
            }
            .background(picked ? Color.up2 : .clear, in: RoundedRectangle(cornerRadius: Radius.control))
        }
        .buttonStyle(.plain)
        .hoverable(Radius.control)
        .help(unseen ? L.text("\(title)，管家改过，你还没看") : title)
        .accessibilityLabel(unseen ? L.text("\(title)，管家改过，你还没看") : title)
        .accessibilityAddTraits(picked ? .isSelected : [])
    }
}

/// A page to start: its kind and its name.
private struct NewWikiPage: View {
    let steward: StewardStore
    let kinds: [JSON]
    let done: () -> Void
    @Local private var name = ""
    @Local private var kind: String?
    @Local private var busy = false

    var body: some View {
        let kind = kind ?? kinds.first?["kind"].str ?? ""
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Choice(label: L.text("类型"), choices: kinds.map { ($0["kind"].str, $0["label"].str) }, picked: kind, look: .field) { self.kind = $0 }
                TextField(L.text("页名，比如 某个项目"), text: $name).field().onSubmit { create(kind) }
            }
            HStack(spacing: 8) {
                Spacer(minLength: 0)
                Button(L.text("取消"), action: done).keyboardShortcut(.cancelAction)
                Button(L.text("创建")) { create(kind) }.buttonStyle(.primary).keyboardShortcut(.defaultAction)
                    .disabled(busy || name.trimmingCharacters(in: .whitespaces).isEmpty || kind.isEmpty)
            }
        }
    }

    private func create(_ kind: String) {
        let n = name.trimmingCharacters(in: .whitespaces)
        guard !n.isEmpty, !kind.isEmpty else { return }
        $busy.run { if await steward.createWikiPage(n, kind: kind) { done() } }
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
                piece.foregroundColor = Color.ink
                piece.underlineStyle = Text.LineStyle(pattern: .solid, color: .faint)
            }
            text += piece
        }
        return Text(text)
            .fixedSize(horizontal: false, vertical: true)
            .selectable()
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
/// open, links to other pages), the free lines the person wrote, the suggestions on it, the
/// follow-ups about it, the pages that mention it, and its history with the last change to undo.
/// Its own actions: edit its Markdown, open it in Obsidian or Finder, delete it.
private struct StewardWikiPage: View {
    let store: AppStore
    let steward: StewardStore
    let page: JSON
    @Environment(\.reveal) private var reveal
    @Environment(\.openURL) private var openURL
    @Local private var history = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            header
            if history { changes }
            if let tidy = page["tidy"].string { Note(text: tidy, tone: .amber) }
            if !page["summary"].str.isEmpty { words(page["summaryParts"].array, mine: page["summaryMine"].truthy, refs: []) }
            ForEach(Array(page["sections"].array.enumerated()), id: \.offset) { _, s in section(s) }
            // On the person's own page: what chats and tasks get of it (「关于你」), as the server says.
            if let about = page["aboutYou"].string {
                VStack(alignment: .leading, spacing: 4) {
                    Text(about).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
                    Button(L.text("在设置里改")) { store.openSettings(.privacy) }.buttonStyle(.textLink)
                }
                .font(.note)
            }
            ForEach(page["suggestions"].array, id: \.["id"].str) { WikiSuggestion(steward: steward, suggestion: $0, showPage: false) }
            let followUps = page["followUps"].array, backlinks = page["backlinks"].array
            if !followUps.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text(L.text("相关的跟进")).font(.strong)
                    ForEach(followUps, id: \.["id"].str) { f in
                        TwoLines(f["text"].str, f["due"].str)
                    }
                }
            }
            if !backlinks.isEmpty {
                FlowLayout(spacing: 8, lines: 2) {
                    Text(L.text("提到这一页的：")).foregroundStyle(Color.faint)
                    ForEach(backlinks, id: \.["name"].str) { b in
                        Button(b["title"].str) { Task { await steward.openWikiPage(b["name"].str) } }.buttonStyle(.textLink)
                    }
                }
                .font(.note)
            }
            Text(page["note"].str).font(.note).foregroundStyle(Color.faint).fixedSize(horizontal: false, vertical: true)
        }
        .onChange(of: page["name"].str) { history = false }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text(page["title"].str).font(.paneTitle).selectable().fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
                if page["private"].truthy {
                    Image(systemName: "lock.fill").font(.icon(.small)).foregroundStyle(Color.faint).accessibilityLabel(L.text("私有页"))
                }
            }
            Text(verbatim: ([page["meta"].str] + page["aliases"].strings).joined(separator: " · ")).font(.note).foregroundStyle(Color.faint)
            HStack(spacing: 6) {
                Button(L.text("修改")) { store.show(.wikiPage(page)) }.help(L.text("改这一页的 Markdown"))
                Button(L.text("历史")) { withAnimation(Motion.quick) { history.toggle() } }
                    .accessibilityValue(history ? L.text("已展开") : L.text("已收起"))
                Button { openInObsidian(page["path"].str) } label: { Text(verbatim: "Obsidian") }.help(L.text("在 Obsidian 中打开"))
                MoreMenu(label: L.text("这一页的操作")) {
                    Button(L.text("在 Finder 中显示")) { reveal(URL(fileURLWithPath: page["path"].str)) }
                    Button(L.text("删除这一页…")) { drop() }
                }
            }
            .buttonStyle(.line).controlSize(.small)
        }
    }

    private func drop() {
        guard confirm(L.text("删除「\(page["title"].str)」？"), L.text("管家之后不再用它；历史里还留着。"), ok: L.text("删除")) else { return }
        Task { await steward.deleteWikiPage(page["name"].str) }
    }

    private var changes: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(page["history"].array, id: \.["commit"].str) { h in
                Line {
                    TwoLines(h["line"].str, "\(h["who"].str) · \(h["at"].str)")
                } trail: {
                    if h["canUndo"].truthy {
                        AsyncButton(L.text("撤销")) { await steward.restoreWikiPage(page["name"].str, commit: h["commit"].str) }
                            .buttonStyle(.textLink).font(.note).foregroundStyle(Color.faint)
                            .help(L.text("撤销这次修改"))
                    }
                }
            }
        }
    }

    private func section(_ s: JSON) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if !s["heading"].str.isEmpty { Text(s["heading"].str).font(.strong).accessibilityAddTraits(.isHeader) }
            ForEach(s["items"].array, id: \.["id"].str) { item in
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(verbatim: "·").foregroundStyle(Color.faint)
                    words(item["parts"].array, mine: item["mine"].truthy, refs: item["refs"].array)
                }
            }
            ForEach(Array(s["notes"].array.enumerated()), id: \.offset) { _, n in
                Text(n.str).selectable().fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// Words of the page, then whether the person wrote them and what they rest on.
    private func words(_ parts: [JSON], mine: Bool, refs: [JSON]) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            WikiWords(steward: steward, parts: parts)
            // What the person wrote the steward does not change, only suggests.
            if mine { Tag(L.text("你")).help(L.text("你写的，管家不会改")) }
            HStack(spacing: 3) { ForEach(refs, id: \.["id"].str) { WikiRef(ref: $0) } }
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

/// A source of an item, as its number through the page; a click shows what it rests on: the
/// words, where they came from and when.
private struct WikiRef: View {
    let ref: JSON
    @Local private var open = false

    var body: some View {
        Button { open = true } label: {
            Text(verbatim: "\(ref["n"].int ?? 0)").font(.fine.monospacedDigit()).foregroundStyle(Color.faint).padding(.horizontal, 2)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverable(Radius.chip)
        .help(ref["quote"].str)
        .accessibilityLabel(L.text("出处 \(ref["n"].int ?? 0)"))
        .popover(isPresented: $open, width: Popover.width) {
            VStack(alignment: .leading, spacing: 6) {
                if !ref["title"].str.isEmpty { Text(ref["title"].str).font(.strong) }
                Text(ref["quote"].str).fixedSize(horizontal: false, vertical: true).selectable()
                Text(verbatim: [ref["source"].str, ref["at"].str].filter { !$0.isEmpty }.joined(separator: " · "))
                    .font(.note).foregroundStyle(Color.faint)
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
