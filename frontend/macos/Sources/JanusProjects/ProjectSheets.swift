import JanusBase
import JanusDesign
import JanusPeople
import JanusState
import JanusWire
import SwiftUI

/// A new project: a folder of this Mac, a repository cloned into one, or an empty one made for it,
/// and who its work goes to unless said otherwise.
// @project-doc docs/domains/20261031-agents_and_employees.md#projects
package struct NewProjectSheet: View {
    enum Source: CaseIterable { case folder, git, empty }

    let store: AppStore
    let start: StartStore
    @Environment(\.dismiss) private var dismiss
    @Local private var source = Source.folder
    @Local private var path = ""
    @Local private var url = ""
    @Local private var name = ""
    /// Where a clone or an empty folder goes: a folder that is there already.
    @Local private var into = L.tilde(FileManager.default.homeDirectoryForCurrentUser.path)
    @Local private var who: Who?
    @Local private var folder: JSON?
    @Local private var saving = false

    package init(store: AppStore, start: StartStore) {
        self.store = store
        self.start = start
    }

    package var body: some View {
        SheetLayout(title: L.text("新建项目"), subtitle: L.text("一个项目就是你电脑上的一个文件夹。")) {
            VStack(alignment: .leading, spacing: 18) {
                FormField(L.text("从哪里来")) {
                    Segmented(Source.allCases, selection: $source, label: L.text("从哪里来")) { s in
                        switch s {
                        case .folder: L.text("已有的文件夹")
                        case .git: L.text("克隆 Git 仓库")
                        case .empty: L.text("新建空文件夹")
                        }
                    }
                }
                switch source {
                case .folder:
                    FolderField(store: store, label: L.text("文件夹"), path: $path, found: $folder)
                case .git:
                    FormField(L.text("仓库地址"), hint: L.text("用你终端里已有的 Git 登录去克隆。")) {
                        TextField("https://github.com/…", text: $url).field().font(.mono).accessibilityLabel(L.text("仓库地址"))
                    }
                    FolderField(store: store, label: L.text("放在哪个文件夹下"), path: $into, found: $folder, plain: true)
                case .empty:
                    FormField(L.text("名字")) { TextField(L.text("文件夹和项目都用这个名字"), text: $name).field().accessibilityLabel(L.text("名字")) }
                    FolderField(store: store, label: L.text("放在哪个文件夹下"), path: $into, found: $folder, plain: true)
                }
                FormField(L.text("默认交给谁"), hint: L.text("每次开始前都能换。")) { WhoField(store: store, who: $who, label: L.text("默认交给谁")) }
            }
        } footer: {
            SheetActions(primary: source == .git ? L.text("开始克隆") : L.text("创建"), dirty: !(path + url + name).isEmpty, busy: saving,
                         disabled: missing != nil, help: missing ?? "") { save() }
        }
        .frame(width: 620).frame(minHeight: 400, idealHeight: 470)
        .onAppear { who = store.presets.first.map { .preset($0.id) } ?? store.anyone }
    }

    /// What is still to fill in; nil when it can be made.
    private var missing: String? {
        func blank(_ s: String) -> Bool { s.trimmingCharacters(in: .whitespaces).isEmpty }
        switch source {
        case .folder: if blank(path) { return L.text("先选一个文件夹") }
        case .git: if blank(url) { return L.text("先填仓库地址") }
        case .empty: if blank(name) { return L.text("先起个名字") }
        }
        return folder?["exists"].bool == false ? L.text("这个文件夹不存在") : nil
    }

    private func save() {
        var body: JSON = ["id": "", "name": "", "who": who?.json ?? .null]
        switch source {
        case .folder: body["path"] = JSON(path)
        case .git: body["from"] = ["git": ["url": JSON(url), "into": JSON(into)]]
        case .empty: body["from"] = ["new": ["name": JSON(name), "into": JSON(into)]]
        }
        $saving.run {
            do {
                let saved = try await store.save(.projects, body)
                await store.loadRuns()
                dismiss()
                // A clone goes on in the sidebar; the project comes once it is done.
                if source == .git { store.show(L.text("正在克隆，好了会出现在侧栏里")) } else { store.open(.start(.project(saved["id"].str))) }
            } catch { store.fail(error) }
        }
    }
}

/// A folder to type or pick, with what the server found there under it.
struct FolderField: View {
    let store: AppStore
    let label: String
    @Binding var path: String
    @Binding var found: JSON?
    /// Only a place to put things in: nothing is said of what it is.
    var plain = false
    var hint = ""

    var body: some View {
        FormField(label, hint: hint) {
            HStack(spacing: 8) {
                TextField("~/code/…", text: $path).field(invalid: found?["exists"].bool == false).font(.mono).accessibilityLabel(label)
                Button(L.text("选择…")) { if let u = chooseFolder(prompt: L.text("用这个文件夹"), start: path, create: true) { path = L.tilde(u.path) } }
                    .buttonStyle(.line)
            }
            if let found, found["exists"].bool == false || !plain {
                Text(found["text"].str).font(.note).foregroundStyle(found["exists"].bool == false ? Color.del : .dim)
            }
        }
        .task(id: path, debounce: .milliseconds(250)) {
            guard !path.trimmingCharacters(in: .whitespaces).isEmpty else { found = nil; return }
            found = try? await store.api.get("/api/projects/inspect?path=\(API.q(path))")
        }
    }
}

/// A project's settings: its name and folder, who its work goes to and who keeps its memory, and
/// what everyone working in it is given.
package struct ProjectSheet: View {
    let store: AppStore
    let project: Project
    /// Whether the steward may hand work to it, and the switch for that; nil before the steward is on.
    let steward: Binding<Bool>?
    @Environment(\.dismiss) private var dismiss
    @Local private var name = ""
    @Local private var path = ""
    @Local private var who: Who?
    @Local private var keeper: Who?
    @Local private var context = ""
    @Local private var about = true
    @Local private var commits = false
    @Local private var folder: JSON?
    @Local private var saving = false

    package init(store: AppStore, project: Project, steward: Binding<Bool>?) {
        self.store = store
        self.project = project
        self.steward = steward
    }

    private var body_: JSON {
        project.body { b in
            b["name"] = JSON(name)
            b["path"] = JSON(path)
            b["who"] = who?.json ?? .null
            b["keeper"] = keeper?.one?.json ?? .null
            b["sharedContext"] = JSON(context)
            b["aboutYou"] = JSON(about)
            b["readCommits"] = JSON(commits)
        }
    }

    package var body: some View {
        let long = context.count > store.sharedContextLimit
        SheetLayout(title: L.text("项目设置")) {
            VStack(alignment: .leading, spacing: 18) {
                FormField(L.text("名字")) { TextField("", text: $name).field().accessibilityLabel(L.text("名字")) }
                FolderField(store: store, label: L.text("文件夹"), path: $path, found: $folder, hint: L.text("换了以后，值班和新的事都在新文件夹里做。"))
                FormField(L.text("默认交给谁")) { WhoField(store: store, who: $who, label: L.text("默认交给谁")) }
                FormField(L.text("共享资料"), hint: L.text("在这里做事的每个人开工时都会读到。最多 \(store.sharedContextLimit) 字。")) {
                    TextArea(text: $context, placeholder: L.text("写给每个人看的背景：产品是什么、有哪些约定。"), minHeight: 96, maxHeight: 220, invalid: long, label: L.text("共享资料"))
                }
                FormField(L.text("谁来整理项目记忆")) {
                    WhoField(store: store, who: $keeper, teams: false, none: (L.text("跟着默认交给的人"), L.text("团队时是负责人")), label: L.text("谁来整理项目记忆"))
                }
                VStack(spacing: 0) {
                    row(L.text("带上「关于你」"), L.text("你做事的方式和偏好，来自管家的 Wiki"), $about)
                    row(L.text("整理记忆时读提交记录"), L.text("把仓库里新的提交也读一遍，记下值得留的"), $commits)
                    if let steward { row(L.text("管家能在这里派活和推进"), L.text("派活先问你"), steward) }
                }
            }
        } footer: {
            SheetDelete(title: L.text("移除项目…")) { Task { if await store.remove(project) { dismiss() } } }
            SheetActions(primary: L.text("保存"), dirty: body_ != project.body { _ in }, busy: saving,
                         disabled: name.trimmingCharacters(in: .whitespaces).isEmpty || long || folder?["exists"].bool == false) { save() }
        }
        .frame(width: 620).frame(minHeight: 480, idealHeight: 700)
        .onAppear {
            name = project.name
            path = project.path
            who = project.who
            keeper = project.keeper.map(Who.one)
            context = project.sharedContext
            about = project.aboutYou
            commits = project.readCommits
        }
    }

    private func row(_ title: String, _ detail: String, _ on: Binding<Bool>) -> some View {
        Line { TwoLines(title, detail) } trail: {
            Toggle(title, isOn: on).toggleStyle(.janus)
        }
    }

    private func save() {
        $saving.run {
            do {
                try await store.save(.projects, body_)
                await store.loadRuns()
                dismiss()
            } catch { store.fail(error) }
        }
    }
}

extension AppStore {
    /// Take project `project` out of the list, once the person agrees: its folder is not touched,
    /// and what was done in it stays. True when it went.
    package func remove(_ project: Project) async -> Bool {
        guard confirm(L.text("移除「\(project.name)」？"), L.text("文件夹不会动。值班会停掉，做过的事留在侧栏的「已移除」里，还能打开看。"), ok: L.text("移除")) else { return false }
        do {
            try await delete(.projects, project.id)
            await loadRuns()
            leave(.start(.project(project.id)))
            leave(.loops(project.id))
            leave(.project(project.id))
            return true
        } catch {
            fail(error)
            return false
        }
    }
}

/// What everyone working in a project is given to read first, in a sheet of its own: from the
/// project's page, or with a line of its memory added.
package struct SharedContextSheet: View {
    let store: AppStore
    let draft: SharedContextDraft
    @Environment(\.dismiss) private var dismiss
    @Local private var text = ""
    @Local private var saving = false

    package init(store: AppStore, draft: SharedContextDraft) {
        self.store = store
        self.draft = draft
    }

    package var body: some View {
        let long = text.count > store.sharedContextLimit, project = store.project(draft.project)
        SheetLayout(title: L.text("共享资料"), subtitle: L.text("产品是什么、有哪些约定、重要文件在哪。在 \(project?.name ?? "") 里做事的每个人开工时都会读到。"), scrolls: false) {
            VStack(alignment: .trailing, spacing: 8) {
                TextArea(text: $text, placeholder: L.text("写给每个人看的背景：产品是什么、有哪些约定。"), minHeight: 240, invalid: long, label: L.text("共享资料"))
                Text(verbatim: "\(text.count) / \(store.sharedContextLimit)").font(.mono).foregroundStyle(long ? Color.del : .faint)
            }
        } footer: {
            SheetActions(primary: L.text("保存"), dirty: text != project?.sharedContext, busy: saving, disabled: long || text == project?.sharedContext) {
                $saving.run {
                    await store.change(project: draft.project) { $0["sharedContext"] = JSON(text) }
                    if store.project(draft.project)?.sharedContext == text { dismiss() }
                }
            }
        }
        .frame(width: 620).frame(minHeight: 420, idealHeight: 480)
        .onAppear { text = draft.text }
    }
}

/// A team kept to be used again: its name, who is in it and who leads.
// @project-doc docs/domains/20261031-agents_and_employees.md#projects
package struct PresetSheet: View {
    let store: AppStore
    let start: StartStore
    let original: PresetDraft
    @Environment(\.dismiss) private var dismiss
    @Local private var draft: PresetDraft
    @Local private var adding = false
    @Local private var saving = false

    package init(store: AppStore, start: StartStore, original: PresetDraft) {
        self.store = store
        self.start = start
        self.original = original
        _draft = Local(wrappedValue: original)
    }

    package var body: some View {
        let missing = draft.name.trimmingCharacters(in: .whitespaces).isEmpty ? L.text("先起个名字")
            : draft.crew.sessions < 2 ? L.text("至少要有两个人") : draft.crew.lead == nil ? L.text("队伍里要有一位能当负责人的") : nil
        SheetLayout(title: original.id.isEmpty ? L.text("新建预设") : L.text("修改预设")) {
            VStack(alignment: .leading, spacing: 18) {
                FormField(L.text("名字")) { TextField(L.text("比如：发布小队"), text: $draft.name).field().accessibilityLabel(L.text("名字")) }
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text(L.text("成员")).font(.section)
                        Spacer(minLength: 8)
                        AddPeople(store: store, title: draft.crew.seats.isEmpty ? L.text("选人") : L.text("加人"), crew: $draft.crew, open: $adding)
                    }
                    if !draft.crew.seats.isEmpty { CrewRows(store: store, crew: $draft.crew, emptiable: true) }
                }
            }
        } footer: {
            if !original.id.isEmpty { SheetDelete(title: L.text("删除预设…")) { remove() } }
            SheetActions(primary: L.text("保存"), dirty: draft != original, busy: saving, disabled: missing != nil, help: missing ?? "") { save() }
        }
        .frame(width: 640).frame(minHeight: 360, idealHeight: 480)
    }

    private func save() {
        $saving.run {
            do {
                let saved = try await store.save(.presets, draft.body)
                start.kept(draft.crew, as: saved["id"].str)
                store.show(L.text("已保存「\(draft.name)」"))
                dismiss()
            } catch { store.fail(error) }
        }
    }

    private func remove() {
        let used = store.preset(original.id)?.usedBy ?? []
        guard confirm(L.text("删除「\(original.name)」？"), used.isEmpty ? L.text("做过的事不受影响。") : L.text("\(used.joined(separator: L.text("、")))默认交给它，删了以后要另选。"), ok: L.text("删除")) else { return }
        Task {
            do {
                try await store.delete(.presets, original.id)
                dismiss()
            } catch { store.fail(error) }
        }
    }
}

extension PresetDraft {
    /// What saving it sends (`POST /api/setup/presets`).
    package var body: JSON {
        var crew = crew
        crew.preset = nil
        var b = crew.json
        b["id"] = JSON(id)
        b["name"] = JSON(name)
        return b
    }
}
