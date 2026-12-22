import JanusBase
import JanusDesign
import JanusState
import SwiftUI

/// In place of a digital employee's form: every version, newest first; one opened shows what it
/// changed from the one before, and can be put back. The words are the server's
/// (`backend/crates/janus-library/src/employee/history/`).
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_history
struct EmployeeHistoryView: View {
    let store: AppStore
    let agents: AgentsStore
    let edit: EmployeeEdit

    var body: some View {
        let history = agents.employeeHistory
        VStack(alignment: .leading, spacing: 12) {
            if let version = history.opened {
                HStack(spacing: 8) {
                    Button(L.text("全部版本")) { Task { await agents.openEmployeeVersion(edit.id, nil) } }.buttonStyle(.line)
                    Spacer(minLength: 0)
                    if let version = history.restorable {
                        Button(L.text("恢复到这一版")) { restore(version) }
                            .buttonStyle(.primary)
                            .help(L.text("把这一版存成新的一版，现在的内容也留在历史里"))
                    }
                }
                .controlSize(.small)
                LoadableView(state: history.revision, style: .note, store: store,
                             retry: { await agents.openEmployeeVersion(edit.id, version) }) { opened($0) }
            } else {
                LoadableView(state: history.list, style: .note, store: store, retry: { await agents.loadEmployeeHistory(edit.id) }) { list in
                    VStack(spacing: 0) { ForEach(list["versions"].array, id: \.self) { row($0) } }
                }
            }
        }
    }

    /// Put `version` back, letting go of what was typed here first.
    private func restore(_ version: Int) {
        guard !edit.dirty || confirmDiscard() else { return }
        Task { await agents.restoreEmployee(edit.id, version: version) }
    }

    private func row(_ v: JSON) -> some View {
        Line(action: { Task { await agents.openEmployeeVersion(edit.id, v["version"].int) } }) {
            VStack(alignment: .leading, spacing: 3) {
                heading(v)
                if !v["reason"].str.isEmpty { Text(v["reason"].str).font(.note).lineLimit(3) }
                Text(v["changed"].str).font(.note).foregroundStyle(Color.faint).lineLimit(2)
            }
        }
        .help(L.text("看这一版和上一版的不同"))
    }

    /// 「第 3 版」 with 「当前版本」 on the newest, who saved it, and when.
    private func heading(_ v: JSON) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(v["title"].str).font(.ui(14, .medium))
            if v["current"].bool == true { Tag(L.text("当前版本")) }
            Text(v["by"].str).font(.note).foregroundStyle(Color.dim).lineLimit(1)
            Spacer(minLength: 8)
            Text(v["when"].str).font(.mono(12)).foregroundStyle(Color.faint)
        }
    }

    private func opened(_ v: JSON) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            heading(v)
            if !v["reason"].str.isEmpty { Text(v["reason"].str).fixedSize(horizontal: false, vertical: true) }
            let fields = v["fields"].array
            if !fields.isEmpty {
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 12, verticalSpacing: 7) {
                    ForEach(fields, id: \.self) { f in
                        GridRow {
                            Text(f["label"].str).foregroundStyle(Color.faint)
                            Text(f["before"].str).foregroundStyle(Color.dim).strikethrough()
                            Image(systemName: "arrow.right").font(.system(size: 10)).foregroundStyle(Color.faint)
                            Text(f["after"].str)
                        }
                    }
                }
                .textSelection(.enabled)
            }
            let prompt = v["prompt"].array
            if !prompt.isEmpty {
                Text(L.text("指令")).font(.ui(13, .semibold))
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(prompt.enumerated()), id: \.offset) { _, line in promptLine(line) }
                }
                .inset()
            }
        }
    }

    /// One line of the instructions compared: added with 「+」, removed with 「−」, the unchanged
    /// lines between left out as the server's 「…… 3 行没变」.
    @ViewBuilder private func promptLine(_ line: JSON) -> some View {
        let change = line["change"].str
        if change == "skipped" {
            Text(line["text"].str).font(.note).foregroundStyle(Color.faint).padding(.vertical, 2)
        } else {
            let tint: Color = change == "added" ? .add : change == "removed" ? .del : .clear
            Text(verbatim: (change == "added" ? "+ " : change == "removed" ? "− " : "  ") + line["text"].str)
                .font(.mono)
                .foregroundStyle(change == "same" ? Color.dim : .ink)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 1)
                .background(tint.opacity(0.12))
        }
    }
}
