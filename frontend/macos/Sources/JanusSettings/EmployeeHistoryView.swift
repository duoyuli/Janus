import JanusBase
import JanusDesign
import JanusSession
import JanusState
import SwiftUI

// The employee editor's 「历史版本」: every version, what each changed from the one before, and
// putting one back (docs/architecture/20261217-macos_settings.md#screens_settings_employees). The
// words are the server's (`backend/crates/janus-library/src/employee/history/`).

/// In place of the editor's form: the versions newest first; one opened shows what it changed from
/// the one before. Putting it back is the sheet's main button (`EmployeeEditor`).
struct EmployeeHistoryView: View {
    let store: AppStore
    let agents: AgentsStore
    let employee: String

    var body: some View {
        let history = agents.employeeHistory
        VStack(alignment: .leading, spacing: 12) {
            if let version = history.opened {
                Button { Task { await agents.openEmployeeVersion(employee, nil) } } label: {
                    Label(L.text("全部版本"), systemImage: "chevron.left")
                }
                .buttonStyle(.link)
                LoadableView(state: history.revision, style: .note, store: store,
                             retry: { await agents.openEmployeeVersion(employee, version) }) { revision in
                    opened(revision)
                }
            } else {
                LoadableView(state: history.list, style: .note, store: store, retry: { await agents.loadEmployeeHistory(employee) }) { list in
                    versions(list["versions"].array)
                }
            }
        }
    }

    @ViewBuilder private func versions(_ versions: [JSON]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(versions, id: \.self) { v in
                Button { Task { await agents.openEmployeeVersion(employee, v["version"].int) } } label: {
                    VStack(alignment: .leading, spacing: 3) {
                        heading(v, font: .callout.weight(.medium))
                        if !v["reason"].str.isEmpty { Text(v["reason"].str).font(.callout).lineLimit(3) }
                        Text(v["changed"].str).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    }
                    .padding(.vertical, 8)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(L.text("看这一版和上一版的不同"))
                if v != versions.last { Divider() }
            }
        }
    }

    /// 「第 3 版」 with 「当前版本」 on the newest, when it was saved, and who saved it.
    @ViewBuilder private func heading(_ v: JSON, font: Font) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(v["title"].str).font(font)
            if v["current"].bool == true { Tag(text: L.text("当前版本"), tone: .blue) }
            Text(v["by"].str).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 8)
            Text(v["when"].str).font(.caption).foregroundStyle(.secondary)
        }
    }

    @ViewBuilder private func opened(_ v: JSON) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            heading(v, font: .headline)
            if !v["reason"].str.isEmpty { Text(v["reason"].str).font(.callout).fixedSize(horizontal: false, vertical: true) }
            let fields = v["fields"].array
            if !fields.isEmpty {
                Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 10, verticalSpacing: 6) {
                    ForEach(fields, id: \.self) { f in
                        GridRow {
                            Text(f["label"].str).font(.caption).foregroundStyle(.secondary)
                            Text(f["before"].str).font(.callout).foregroundStyle(.secondary).strikethrough()
                            Image(systemName: "arrow.right").font(.caption).foregroundStyle(.tertiary)
                            Text(f["after"].str).font(.callout)
                        }
                    }
                }
                .textSelection(.enabled)
            }
            let prompt = v["prompt"].array
            if !prompt.isEmpty {
                Text(L.text("指令")).font(.headline)
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(prompt.enumerated()), id: \.offset) { _, line in promptLine(line) }
                }
                .padding(8)
                .background(Color.soft, in: RoundedRectangle(cornerRadius: Radius.control))
            }
        }
    }

    /// One line of the instructions compared: added green with 「+」, removed red with 「−」, the
    /// unchanged lines between left out as the server's 「…… 3 行没变」.
    @ViewBuilder private func promptLine(_ line: JSON) -> some View {
        let change = line["change"].str
        if change == "skipped" {
            Text(line["text"].str).font(.caption).foregroundStyle(.secondary).padding(.vertical, 2)
        } else {
            let tint: Color = change == "added" ? Tone.green.color : change == "removed" ? Tone.red.color : .clear
            Text(verbatim: (change == "added" ? "+ " : change == "removed" ? "− " : "  ") + line["text"].str)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(change == "same" ? Color.primary.opacity(0.75) : Color.primary)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 1)
                .background(tint.opacity(0.12))
        }
    }
}
