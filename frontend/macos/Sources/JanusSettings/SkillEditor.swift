import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// A skill written in Janus: name, description and body when new; the whole SKILL.md when edited.
package struct SkillEditor: View {
    let store: AppStore
    let library: LibraryStore
    let draft: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var d: JSON = [:]
    @Local private var saving = false

    package init(store: AppStore, library: LibraryStore, draft: JSON) {
        self.store = store
        self.library = library
        self.draft = draft
    }

    package var body: some View {
        let editing = d["id"].truthy
        let unnamed = d["name"].str.trimmingCharacters(in: .whitespaces).isEmpty
        SheetLayout(title: editing ? L.text("编辑 Skill") : L.text("新建 Skill"), scrolls: false) {
            VStack(alignment: .leading, spacing: 10) {
                TextField(L.text("名称：小写字母、数字和 -，例如 release-notes"), text: field("name")).textFieldStyle(.roundedBorder)
                if !editing {
                    TextField(L.text("什么时候用，例如：写发布说明时使用"), text: field("description")).textFieldStyle(.roundedBorder)
                }
                Text(editing ? L.text("SKILL.md（名称以上面填写的为准）") : L.text("正文：Agent 使用这个 Skill 时读到的说明")).font(.caption).foregroundStyle(.secondary)
                TextArea(text: field("content"), minHeight: 260, mono: true, label: editing ? "SKILL.md" : L.text("正文"))
            }
        } footer: {
            SheetActions(primary: L.text("保存"), dirty: d != draft, busy: saving, disabled: unnamed, help: unnamed ? L.text("先填写名称") : "") { save() }
        }
        .frame(minWidth: 580, idealWidth: 640, minHeight: 460, idealHeight: 560)
        .onAppear { d = draft }
    }

    private func field(_ k: String) -> Binding<String> { Binding(get: { d[k].str }, set: { d[k] = JSON($0) }) }

    private func save() {
        $saving.run {
            do {
                let body: JSON = ["name": d["name"], "description": d["description"], "content": d["content"]]
                let item = try await library.saveSkill(d["id"].str, body)
                store.show(L.text("已保存 Skill \(item["name"].str)"))
                dismiss()
            } catch { store.fail(error) }
        }
    }
}
