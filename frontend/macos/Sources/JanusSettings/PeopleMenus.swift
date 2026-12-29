import JanusBase
import JanusDesign
import JanusState
import JanusWire
import SwiftUI

/// What can be done to a digital employee: its row's 「…」 and right click, and the same over its page.
package struct EmployeeMenu: View {
    let store: AppStore
    let agents: AgentsStore
    let employee: Employee

    package init(store: AppStore, agents: AgentsStore, employee: Employee) {
        self.store = store
        self.agents = agents
        self.employee = employee
    }

    package var body: some View {
        if employee.archived {
            Button(L.text("恢复")) { Task { await agents.archive(employee.id, false) } }
        } else {
            Button(L.text("试聊")) { Task { await store.startsWork?.chat(with: .employee(employee.id)) } }
                .disabled(employee.unavailable != nil)
            if !employee.fixed { Button(L.text("归档")) { Task { await agents.archive(employee.id, true) } } }
        }
        Button(L.text("导出为文件…")) { Task { await agents.exportEmployee(employee) } }
        if !employee.fixed {
            Divider()
            Button(L.text("删除…"), role: .destructive) { Task { await agents.remove(employee) } }
        }
    }
}

/// What can be done to a team preset: its row's 「…」 and right click.
package struct PresetMenu: View {
    let store: AppStore
    let preset: Preset

    package init(store: AppStore, preset: Preset) {
        self.store = store
        self.preset = preset
    }

    package var body: some View {
        Button(L.text("修改…")) { store.show(.preset(PresetDraft(preset))) }
        Button(L.text("用它开始")) { store.startsWork?.prepare(.preset(preset.id), in: nil) }
        Divider()
        Button(L.text("删除…"), role: .destructive) { Task { _ = await store.remove(preset: preset.id) } }
    }
}

extension View {
    /// A row of a list with what can be done to it: a quiet 「…」 at its end, there for the keyboard and
    /// VoiceOver as well, and the same menu on a right click anywhere on it. The row leaves the 「…」
    /// its width (`RowMenu.width`); beside the row's own button, not in it, each takes its own clicks.
    func rowMenu(_ label: String, lit: Bool = false, @ViewBuilder items: () -> some View) -> some View {
        let items = items()
        return overlay(alignment: .trailing) { MoreMenu(label: label, color: .faint(on: lit)) { items } }.contextMenu { items }
    }
}

enum RowMenu {
    /// What a row leaves free at its end for its 「…」.
    static let width: CGFloat = 26
}
