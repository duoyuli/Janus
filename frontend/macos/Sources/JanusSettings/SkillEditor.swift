import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// A skill written in Janus: name, when to use it and how, when new; the whole SKILL.md when edited.
package struct SkillEditor: View {
    let store: AppStore
    let library: LibraryStore
    let draft: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var d: JSON
    @Local private var saving = false

    package init(store: AppStore, library: LibraryStore, draft: JSON) {
        self.store = store
        self.library = library
        self.draft = draft
        _d = Local(initialValue: draft)
    }

    package var body: some View {
        let editing = d["id"].truthy
        let unnamed = d["name"].str.trimmingCharacters(in: .whitespaces).isEmpty
        SheetLayout(title: editing ? L.text("编辑 Skill") : L.text("新建 Skill"), scrolls: false) {
            VStack(alignment: .leading, spacing: 18) {
                FormField(L.text("名称"), hint: L.text("小写字母、数字和 -")) {
                    TextField("release-notes", text: field("name")).field().font(.mono).accessibilityLabel(L.text("名称"))
                }
                if !editing {
                    FormField(L.text("什么时候用"), hint: L.text("Agent 靠这一句决定要不要读它。")) {
                        TextField(L.text("例如：写发布说明时使用"), text: field("description")).field().accessibilityLabel(L.text("什么时候用"))
                    }
                }
                FormField(editing ? "SKILL.md" : L.text("怎么做"), hint: editing ? L.text("名称以上面填的为准。") : "") {
                    TextArea(text: field("content"), minHeight: 240, mono: true, label: editing ? "SKILL.md" : L.text("怎么做"))
                }
            }
        } footer: {
            SheetActions(primary: L.text("保存"), dirty: d != draft, busy: saving, disabled: unnamed, help: unnamed ? L.text("先填写名称") : "") { save() }
        }
        .frame(minWidth: 580, idealWidth: 640, minHeight: 480, idealHeight: 580)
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
