import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// Adding or editing an MCP server. The server is a form or, switched at the top, the same server
/// as JSON in Claude Code's `.mcp.json` shape: a valid edit there is the form's at once, and one
/// that isn't keeps the editor from going back to the form or saving. What the server is for stays
/// below either. A new server's JSON may hold several servers (a README's
/// `mcpServers`); saving adds them all. Values show and change like the rest of the server: they
/// are read when the editor opens and sent as they stand.
package struct McpEditor: View {
    let store: AppStore
    let library: LibraryStore
    /// The server the editor opens on, as the service wrote it out.
    let start: McpEdit
    /// The server as the library lists it; nil for a new one.
    let item: JSON?
    /// Opens on the JSON rather than the form.
    var json = false
    /// What to fill in, said over the form: a recommended server that needs a key.
    var note = ""
    /// Deletes the server, after asking; nil for a new one.
    var remove: (() -> Void)?

    enum Mode: Hashable { case form, json }

    @Environment(\.dismiss) private var dismiss
    @Local private var d = McpDraft()
    @Local private var mode: Mode = .form
    /// The command line as typed, so typing a space doesn't get tidied away.
    @Local private var line = ""
    @Local private var text = ""
    /// Why the JSON isn't one server's, while it isn't.
    @Local private var bad = ""
    /// The servers a new server's JSON holds, when it holds more than one, by name.
    @Local private var several: [String] = []
    /// Why the form didn't show, once it was asked for with several servers; they can still be added.
    @Local private var noForm = ""
    /// Edits sent to the service; an answer to an older one is dropped.
    @Local private var sent = 0
    @Local private var saving = false

    package init(store: AppStore, library: LibraryStore, start: McpEdit, item: JSON?, json: Bool = false, note: String = "", remove: (() -> Void)? = nil) {
        self.store = store
        self.library = library
        self.start = start
        self.item = item
        self.json = json
        self.note = note
        self.remove = remove
    }

    package var body: some View {
        SheetLayout(title: d.name.isEmpty ? (item == nil ? L.text("添加 MCP 服务器") : L.text("MCP 服务器")) : d.name) {
            EmptyView()
        } trailing: {
            Segmented([Mode.form, .json], selection: Binding(get: { mode }, set: switchTo), label: L.text("编辑方式")) { m in
                m == .form ? L.text("表单") : "JSON"
            }
        } content: {
            VStack(alignment: .leading, spacing: 18) {
                if !note.isEmpty { Note(text: note) }
                if mode == .json { jsonFields } else { formFields }
                if several.isEmpty {
                    FormField(L.text("什么时候用"), hint: L.text("可以不填。Agent 靠它判断要不要用这个服务器。")) {
                        TextField(L.text("例如：店里的数据库，只读"), text: $d.description).field().accessibilityLabel(L.text("什么时候用"))
                    }
                }
            }
        } footer: {
            if let remove { SheetDelete(title: L.text("从资源库删除…")) { dismiss(); remove() } }
            SheetActions(primary: several.isEmpty ? L.text("保存") : L.text("添加 \(several.count) 个服务器"), dirty: d != start.draft || text != start.text,
                         busy: saving, disabled: !bad.isEmpty, help: bad) { save() }
        }
        .frame(minWidth: 580, idealWidth: 640, minHeight: 440, idealHeight: 560)
        .onAppear {
            d = start.draft
            line = start.line
            text = start.text
            if json { mode = .json }
        }
    }

    // MARK: Parts

    @ViewBuilder private var formFields: some View {
        FormField(L.text("名称"), hint: L.text("字母、数字、- 和 _。Agent 用这个名字称呼它。")) {
            TextField(L.text("例如 github"), text: $d.name).field().font(.mono).accessibilityLabel(L.text("名称"))
        }
        FormField(L.text("怎样连接")) {
            Segmented([McpDraft.Transport.stdio, .http, .sse], selection: $d.transport, label: L.text("怎样连接")) { t in
                switch t {
                case .stdio: L.text("命令")
                case .http: "HTTP"
                case .sse: "SSE"
                }
            }
        }
        if d.transport == .stdio {
            FormField(L.text("命令"), hint: L.text("像在终端里那样写，含空格的参数加引号。")) {
                TextField("npx -y @modelcontextprotocol/server-github", text: $line)
                    .field().font(.mono).accessibilityLabel(L.text("命令"))
                    .onChange(of: line) { takeLine() }
            }
            FormField(L.text("环境变量"), hint: valuesHint) { pairs(key: "GITHUB_TOKEN") }
        } else {
            FormField(L.text("地址")) {
                TextField("https://example.com/mcp", text: $d.url).field().font(.mono).accessibilityLabel(L.text("地址"))
            }
            FormField(L.text("请求头"), hint: valuesHint) { pairs(key: "Authorization") }
        }
    }

    private var valuesHint: String { L.text("值只存在这台 Mac 上，不进数据库、记录和日志。") }

    @ViewBuilder private var jsonFields: some View {
        FormField("JSON", hint: item == nil ? L.text("和 .mcp.json 的格式一样，也认 VS Code 的 servers。可以一次粘贴多个。") : L.text("和 .mcp.json 的格式一样，值也在里面。")) {
            TextArea(text: $text, minHeight: 230, maxHeight: 230, mono: true, invalid: !bad.isEmpty, label: "JSON")
                .onChange(of: text) { read() }
        }
        if !bad.isEmpty { Text(bad).font(.note).foregroundStyle(Color.del).fixedSize(horizontal: false, vertical: true) }
        if !several.isEmpty {
            Note(text: L.text("里面有 \(several.count) 个服务器：\(several.joined(separator: L.text("、")))。保存时全部添加，重名的自动加后缀。"))
            if !noForm.isEmpty { Text(noForm).font(.note).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true) }
        }
    }

    /// Name and value rows for the environment (stdio) or the headers (http, sse).
    private func pairs(key: String) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(d.vars.indices, id: \.self) { i in
                HStack(spacing: 6) {
                    TextField(key, text: varName(i)).field().font(.mono).frame(width: 200).accessibilityLabel(L.text("名称"))
                    TextField(L.text("值"), text: varValue(i)).field().font(.mono).accessibilityLabel(L.text("值"))
                    IconButton(symbol: "xmark", label: L.text("移除这个变量和它的值"), size: .small) { d.vars.remove(at: i) }
                }
            }
            Button(L.text("加一个")) { d.vars.append(McpDraft.Var(name: "")) }.buttonStyle(.textLink)
        }
    }

    private func varName(_ i: Int) -> Binding<String> {
        Binding(get: { i < d.vars.count ? d.vars[i].name : "" }, set: { if i < d.vars.count { d.vars[i].name = $0 } })
    }

    private func varValue(_ i: Int) -> Binding<String> {
        Binding(get: { i < d.vars.count ? d.vars[i].value : "" }, set: { if i < d.vars.count { d.vars[i].value = $0 } })
    }

    // MARK: Actions

    /// Going to JSON writes the form out; back to the form needs the JSON to be one server. The
    /// service writes the server either way.
    private func switchTo(_ next: Mode) {
        guard next != mode else { return }
        if next == .form, !(bad.isEmpty && several.isEmpty) {
            if bad.isEmpty { noForm = L.text("这里有多个服务器，表单一次只能编辑一个") }
            return
        }
        Task {
            guard let e = try? await library.mcpEdit(d) else { return }
            if next == .json { text = e.text; bad = "" } else { line = e.line }
            mode = next
        }
    }

    /// The typed command line taken apart by the service.
    private func takeLine() {
        sent += 1
        let mine = sent, typed = line
        Task {
            guard let e = try? await library.mcpEdit(d, line: typed), mine == sent else { return }
            d.command = e.draft.command
            d.args = e.draft.args
        }
    }

    /// Reads the JSON as it is typed: one server goes into the form at once.
    private func read() {
        sent += 1
        let mine = sent, typed = text
        Task {
            guard let e = try? await library.mcpEdit(d, text: typed), mine == sent else { return }
            noForm = ""
            if let error = e.error {
                bad = error
                if e.several.isEmpty && item == nil { several = [] }
                return
            }
            bad = ""
            several = e.several
            if e.several.isEmpty { d = e.draft }
        }
    }

    private func save() {
        $saving.run {
            do {
                var saved: [JSON] = []
                var warnings: [String] = []
                if several.isEmpty {
                    let body = try await library.mcpEdit(d).body
                    saved = [try await library.saveMcp(d.id, body)]
                } else {
                    let r = try await library.importMcp(text)
                    saved = r["resources"].array
                    warnings = r["warnings"].strings
                }
                let names = saved.map { $0["name"].str }.joined(separator: L.text("、"))
                store.show(warnings.isEmpty ? L.text("已保存 \(names)") : L.text("已添加 \(names)；跳过：\(warnings.joined(separator: L.text("；")))"))
                dismiss()
            } catch { store.fail(error) }
        }
    }
}
