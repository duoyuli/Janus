import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// The library's skills: how the GitHub sources keep up, once there are any; then only choosing
/// skills: the ways to add one (a GitHub link pasted or dropped, a folder, the editor), and the
/// skills under where they came from.
// @project-doc docs/domains/20261116-resource_library.md#sources
struct SkillTab: View {
    let store: AppStore
    let library: LibraryStore
    let query: String
    @Local private var link = ""
    @Local private var adding = false
    @Local private var checking = false
    @Local private var dropping = false
    @Local private var folder: FolderImport = .idle
    /// Groups opened or closed by hand; the rest follow `openByDefault`.
    @Local private var groupsOpen: [String: Bool] = [:]
    /// Sources whose skills not yet imported are listed to pick from.
    @Local private var choosing: Set<String> = []
    /// The source just added: everything it offers starts chosen.
    @Local private var added = ""

    /// Groups up to this size start open; bigger ones start folded.
    private static let openByDefault = 12

    /// Copying skills from a folder: picking it, reading what it offers, choosing, copying. The
    /// preview stays while copying, and comes back with any warnings after.
    private enum FolderImport {
        case idle
        case scanning
        case choosing(JSON)
        case importing(JSON)
        var busy: Bool { switch self { case .scanning, .importing: true; default: false } }
        var preview: JSON? { switch self { case .choosing(let p), .importing(let p): p; default: nil } }
    }

    var body: some View {
        let groups = Library.skillGroups(library.library, skills: library.items(.skill))
        let shown = groups.filter { g in query.isEmpty || g.items.contains { $0.found(query) } }
        VStack(alignment: .leading, spacing: 0) {
            if !library.librarySources.isEmpty { keepingUp.padding(.bottom, 20) }
            HStack(spacing: 8) {
                TextField(L.text("粘贴 GitHub 链接：仓库，或其中一个目录"), text: $link)
                    .field().accessibilityLabel(L.text("GitHub 链接"))
                    .onSubmit(addSource).disabled(adding)
                Button(adding ? L.text("正在拉取…") : L.text("导入")) { addSource() }
                    .buttonStyle(.fill)
                    .disabled(adding || link.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            .help(L.text("只读取仓库、列出其中的 Skill，不执行任何文件。看过再选要导入的。"))
            HStack(spacing: 8) {
                Button(L.text("从文件夹导入")) { scanFolder() }.disabled(folder.busy)
                Button(L.text("新建 Skill")) { store.show(.skill(["name": "", "description": "", "content": ""])) }
                if folder.busy { ProgressView().controlSize(.small) }
            }
            .buttonStyle(.line).controlSize(.small)
            .padding(.top, 8)
            if let preview = folder.preview {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(preview["path"].str).font(.mono).textSelection(.enabled)
                        Spacer()
                        Button(L.text("取消")) { folder = .idle }.buttonStyle(.textLink)
                    }
                    OfferList(offered: preview, chosen: true) { importFolder(preview, $0) }
                }
                .inset().disabled(folder.busy)
                .padding(.top, 12)
            }
            if shown.isEmpty {
                EmptyNote(groups.isEmpty ? L.text("还没有 Skill。粘贴一个 GitHub 链接，或者从下面的推荐里挑。") : L.text("没有匹配的 Skill"))
                    .padding(.horizontal, 8).padding(.top, 20)
            }
            ForEach(shown) { group($0) }
        }
        .background { if dropping { RoundedRectangle(cornerRadius: Radius.pane).fill(Color.up).padding(-12) } }
        .dropDestination(for: URL.self) { urls, _ in
            guard let u = urls.first, !adding else { return false }
            link = u.absoluteString
            addSource()
            return true
        } isTargeted: { dropping = $0 }
    }

    /// Whether the sources update on their own, and looking for updates now.
    private var keepingUp: some View {
        let title = L.text("自动更新 GitHub 来源")
        return SettingsRow(title, L.text("每 6 小时看一次有没有新提交。关着时只告诉你有更新，由你决定更不更新")) {
            HStack(spacing: 8) {
                if library.sourceUpdates.count > 1 {
                    Button(L.text("更新全部 \(library.sourceUpdates.count) 个来源")) { Task { await library.updateSources() } }
                }
                Button(checking ? L.text("正在检查…") : L.text("检查更新")) { $checking.run { await library.checkSources() } }.disabled(checking)
                Toggle(title, isOn: Binding(get: { library.autoUpdateSources }, set: { on in Task { await library.setAutoUpdateSources(on) } }))
                    .padding(.leading, 6)
            }
            .buttonStyle(.line).controlSize(.small)
        }
    }

    // MARK: Groups

    /// One place skills came from, with its skills; a GitHub source also with its updates and the
    /// skills still to import.
    private func group(_ g: SkillGroup) -> some View {
        let key = LibraryView.key(g.origin)
        let open = !query.isEmpty || groupsOpen[key] ?? (g.items.count <= Self.openByDefault)
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 10) {
                FoldButton(open: open, hoverable: false) { groupsOpen[key] = !open } label: {
                    Text(title(g.origin)).font(.section).lineLimit(1).truncationMode(.middle)
                    Text(verbatim: "\(g.items.count)").font(.note).foregroundStyle(Color.faint).monospacedDigit()
                }
                .accessibilityValue(open ? L.text("已展开") : L.text("已收起"))
                Spacer(minLength: 0)
                if case .source(let id) = g.origin { sourceActions(id, empty: g.items.isEmpty) }
            }
            .padding(.leading, 8).frame(minHeight: 30)
            if case .source(let id) = g.origin, let p = Problem(library.source(id)["problem"]) {
                ProblemNote(problem: p, store: store, here: .library).padding(.vertical, 8)
            }
            if open {
                ForEach(g.items.filter { $0.found(query) }, id: \.self) { i in
                    LibraryRow(store: store, library: library, item: i) {
                        IconButton(symbol: "xmark", label: L.text("移除 \(i["name"].str)"), size: 11) { library.remove(i) }
                    }
                }
                if case .source(let id) = g.origin { pending(id) }
            }
        }
        .padding(.top, 26)
    }

    private func title(_ origin: SkillGroup.Origin) -> String {
        switch origin {
        case .source(let id): library.source(id)["name"].str
        case .folder(let path): (path as NSString).abbreviatingWithTildeInPath
        case .created: L.text("在 Janus 里新建的")
        }
    }

    @ViewBuilder private func sourceActions(_ id: String, empty: Bool) -> some View {
        let s = library.source(id)
        if library.updatingSources.contains(id) { ProgressView().controlSize(.small) }
        else if s["updateAvailable"].truthy {
            Text(L.text("有更新")).font(.note).foregroundStyle(Color.dim)
            Button(L.text("更新这个来源")) { Task { await library.updateSources([id]) } }.buttonStyle(.line).controlSize(.small)
        }
        MoreMenu {
            if let url = URL(string: s["url"].str) { Link(L.text("打开仓库"), destination: url) }
            Button(L.text("删除来源…")) { library.removeSource(s) }.disabled(!empty)
            if !empty { Text(L.text("还有从它导入的 Skill 时不能删除")) }
        }
        .help(s["caption"].str)
    }

    /// The skills a source offers that are not in the library, to pick from.
    @ViewBuilder private func pending(_ id: String) -> some View {
        let s = library.source(id), rest = s["pending"].array
        if !rest.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Button(choosing.contains(id) ? L.text("收起未导入的 Skill") : L.text("还有 \(rest.count) 个没导入")) {
                    choosing.formSymmetricDifference([id])
                }
                .buttonStyle(.textLink).font(.note)
                if choosing.contains(id) {
                    OfferList(offered: ["offers": .array(rest), "warnings": s["warnings"]], chosen: added == id) { paths in
                        Task { await library.importOffers(id, paths) }
                    }
                    .inset()
                }
            }
            .padding(.horizontal, 8).padding(.top, 10)
        }
    }

    // MARK: Adding

    private func addSource() {
        let url = link.trimmingCharacters(in: .whitespaces)
        guard !url.isEmpty, !adding else { return }
        $adding.run {
            do {
                let s = try await library.addLibrarySource(url), id = s["id"].str
                link = ""
                added = id
                groupsOpen[LibraryView.key(.source(id))] = true
                choosing.insert(id)
                store.show(L.text("找到 \(s["offers"].array.count) 个 Skill，选择要导入的"))
            } catch { store.fail(error) }
        }
    }

    private func scanFolder() {
        guard !folder.busy, let u = chooseFolder(prompt: L.text("查找 Skill"), message: L.text("选择一个 Skill 文件夹，或包含多个 Skill 的父文件夹")) else { return }
        let before = folder
        folder = .scanning
        Task {
            do { folder = .choosing(try await library.scanSkillFolder(u.path)) }
            catch {
                folder = before
                store.fail(error)
            }
        }
    }

    private func importFolder(_ preview: JSON, _ paths: [String]) {
        guard case .choosing = folder else { return }
        folder = .importing(preview)
        Task {
            do {
                let result = try await library.importSkills(from: preview["path"], paths)
                if result["warnings"].strings.isEmpty {
                    folder = .idle
                } else {
                    var left = preview
                    left["imported"] = .array(preview["imported"].array + result["imported"].array)
                    left["warnings"] = result["warnings"]
                    folder = .choosing(left)
                }
            } catch {
                folder = .choosing(preview)
                store.fail(error)
            }
        }
    }
}

/// The skills a folder or a repository offers, to choose from: `offers`, those `imported` already
/// (by path), and the `warnings` reading it gave.
private struct OfferList: View {
    let offered: JSON
    let take: ([String]) -> Void
    @Local private var picks: Set<String>

    /// `chosen`: everything offered starts chosen.
    init(offered: JSON, chosen: Bool, take: @escaping ([String]) -> Void) {
        self.offered = offered
        self.take = take
        _picks = Local(initialValue: chosen ? Set(offered["offers"].array.map { $0["path"].str }) : [])
    }

    var body: some View {
        let imported = Dictionary(offered["imported"].array.map { ($0["path"].str, $0["name"].str) }) { a, _ in a }
        let offers = offered["offers"].array
        let available = offers.map { $0["path"].str }.filter { imported[$0] == nil }
        let chosen = available.filter(picks.contains)
        VStack(alignment: .leading, spacing: 8) {
            ForEach(offers, id: \.self) { o in
                let path = o["path"].str
                Toggle(isOn: Binding(get: { imported[path] != nil || picks.contains(path) }, set: { _ in picks.formSymmetricDifference([path]) })) {
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(spacing: 6) {
                            Text(o["name"].str).font(.mono)
                            if let name = imported[path] {
                                Text(name == o["name"].str ? L.text("已导入") : L.text("已导入为 \(name)")).font(.note).foregroundStyle(Color.faint)
                            }
                        }
                        Text([o["description"].str, path].filter { !$0.isEmpty }.joined(separator: " · ")).font(.note).foregroundStyle(Color.faint).lineLimit(2)
                    }
                }
                .toggleStyle(.checkbox).disabled(imported[path] != nil)
            }
            ForEach(offered["warnings"].strings, id: \.self) { Text(L.catalogText($0)).font(.note).foregroundStyle(Color.you) }
            if !available.isEmpty {
                HStack {
                    Button(chosen.count == available.count ? L.text("全不选") : L.text("全选")) {
                        picks = chosen.count == available.count ? [] : Set(available)
                    }
                    .buttonStyle(.textLink)
                    Spacer()
                    Button(L.text("导入 \(chosen.count) 个")) { take(chosen) }.buttonStyle(.fill).controlSize(.small).disabled(chosen.isEmpty)
                }
            }
        }
    }
}
