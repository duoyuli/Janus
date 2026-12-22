import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// One memory, to read and change: its kind, its title, the line a search shows and the memory itself;
/// who wrote it last and where, and its earlier versions. Deleting it, or adding it to the shared
/// context, which everyone working in the project then follows as the person's own.
// @project-doc docs/domains/20261123-project_memory.md#memory_review
package struct MemoryEditor: View {
    let store: AppStore
    let memory: MemoryStore
    let original: JSON
    @Environment(\.dismiss) private var dismiss
    @Local private var kind: String
    @Local private var title: String
    @Local private var hook: String
    @Local private var text: String
    @Local private var saving = false
    @Local private var showHistory = false

    package init(store: AppStore, memory: MemoryStore, original: JSON) {
        self.store = store
        self.memory = memory
        self.original = original
        _kind = Local(wrappedValue: original["kind"].str)
        _title = Local(wrappedValue: original["title"].str)
        _hook = Local(wrappedValue: original["hook"].str)
        _text = Local(wrappedValue: original["body"].str)
    }

    private var dirty: Bool { ["kind", "title", "hook", "body"].contains { draft[$0] != original[$0] } }
    private var valid: Bool { ![title, hook, text].contains { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty } }
    private var draft: JSON { ["kind": JSON(kind), "title": JSON(title), "hook": JSON(hook), "body": JSON(text)] }

    package var body: some View {
        let kinds = memory.memories[original["project"].str]?["kinds"].array ?? []
        SheetLayout(title: L.text("修改记忆"), subtitle: MemoryText.source(original)) {
            VStack(alignment: .leading, spacing: 18) {
                if !kinds.isEmpty {
                    FormField(L.text("类型")) {
                        Segmented(kinds.map { $0["id"].str }, selection: $kind, label: L.text("类型")) { id in kinds.first { $0["id"].str == id }?["label"].str ?? id }
                    }
                }
                FormField(L.text("标题")) { TextField("", text: $title).field().accessibilityLabel(L.text("标题")) }
                FormField(L.text("一句话摘要"), hint: L.text("查到这条时，先看到的是这一行。")) {
                    TextField("", text: $hook).field().accessibilityLabel(L.text("一句话摘要"))
                }
                FormField(L.text("正文")) { TextArea(text: $text, minHeight: 130, maxHeight: 300, label: L.text("正文")) }
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(MemoryText.facts(original), id: \.self) { Text($0).fixedSize(horizontal: false, vertical: true) }
                    Text(L.text("做事的人读到它会先核对再用。要每次都照做的，加进共享资料。")).fixedSize(horizontal: false, vertical: true)
                }
                .font(.note).foregroundStyle(Color.faint)
            }
        } footer: {
            SheetDelete(title: L.text("删除…")) { Task { if await memory.deleteMemory(original) { dismiss() } } }
            Button(L.text("历史版本…")) { showHistory = true }
                .buttonStyle(.line)
                .popover(isPresented: $showHistory, width: Popover.wide, arrowEdge: .top) {
                    MemoryHistory(store: store, memory: memory, entry: original) { showHistory = false; dismiss() }
                }
            Button(L.text("加进共享资料…")) { addToSharedContext() }
                .buttonStyle(.line)
                .disabled(!valid)
                .help(L.text("作为一行加进共享资料，保存后每个人做事都按它来"))
            SheetActions(primary: L.text("保存"), dirty: dirty, busy: saving, disabled: !dirty || !valid,
                         help: valid ? "" : L.text("标题、摘要和正文都要写")) {
                $saving.run { if await memory.saveMemory(original, draft) { dismiss() } }
            }
        }
        .frame(width: 640).frame(minHeight: 480, idealHeight: 640)
    }

    /// Open the shared context in this sheet's place with the memory added, saving first what was
    /// changed here: the line is the server's, of the memory as saved.
    private func addToSharedContext() {
        $saving.run {
            if dirty { guard await memory.saveMemory(original, draft) else { return } }
            await memory.addToSharedContext(memory.memoryList(of: original["project"].str).first { $0["id"] == original["id"] } ?? original)
        }
    }
}

/// The versions of a memory, newest first, in a popover of its sheet: each with what ended it, and
/// a button that puts it back (`restored` then closes the sheet, whose fields hold the old text).
private struct MemoryHistory: View {
    let store: AppStore
    let memory: MemoryStore
    let entry: JSON
    let restored: () -> Void
    @Local private var history: Loadable<JSON> = .loading

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(L.text("历史版本")).font(.section)
            LoadableView(state: history, style: .note, store: store, retry: { await load() }) { versions($0["versions"].array) }
        }
        .task { await load() }
    }

    private func load() async {
        if let read = await Loadable.read(L.text("读取历史版本失败"), { try await memory.memoryHistory(entry["id"].str) }) { history = read }
    }

    @ViewBuilder private func versions(_ versions: [JSON]) -> some View {
        if versions.isEmpty {
            EmptyNote(L.text("这条记忆还没有改过。"))
        } else {
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(versions, id: \.self) { v in
                        Line {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(v["title"].str)
                                Text(v["body"].str).font(.note).foregroundStyle(Color.dim).lineLimit(6)
                                Text(v["ended"].str).font(.note).foregroundStyle(Color.faint)
                                Text(MemoryText.source(v)).font(.note).foregroundStyle(Color.faint)
                            }
                        } trail: {
                            Button(L.text("恢复")) { Task { if await memory.restoreMemory(entry, seq: v["seq"].int) { restored() } } }
                                .buttonStyle(.textLink).help(L.text("恢复这一版"))
                        }
                    }
                }
            }
            .frame(maxHeight: 380)
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}
