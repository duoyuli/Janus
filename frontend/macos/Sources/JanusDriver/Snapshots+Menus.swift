import AppKit
import JanusBase
import JanusSettings
import JanusState
import SwiftUI

/// The menus of a list's rows by whom they belong to, not by where they are (lists change order under a
/// full run).
// @project-doc docs/operations/20261217-macos_tests.md#snapshot_commands
extension Snapshots {
    /// The menu of a row in Settings › 数字员工和团队, `employee:<id>` or `preset:<id>`: its items'
    /// titles, a separator's empty. `choose` runs the item of that title, as a click on it does.
    func rowMenu(_ whose: String, choose: String?, store: AppStore, agents: AgentsStore) -> [String] {
        let of = whose.split(separator: ":", maxSplits: 1).map(String.init)
        guard of.count == 2 else { return [] }
        let menu: NSMenu
        if of[0] == "employee", let e = store.employee(of[1]) {
            menu = NSHostingMenu(rootView: EmployeeMenu(store: store, agents: agents, employee: e))
        } else if of[0] == "preset", let p = store.preset(of[1]) {
            menu = NSHostingMenu(rootView: PresetMenu(store: store, preset: p))
        } else {
            return []
        }
        menu.update()
        return run(menu, choose)
    }
}
