import AppKit
import Foundation

/// Digital employees by group: how the lists order them, and renaming, binding and exporting a
/// whole group at once.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_groups
extension AppStore {
    /// The groups digital employees are listed under, in the server's order (`employeeGroups` of
    /// `GET /api/setup`): named ones, then "" (no group).
    var employeeGroups: [String] { servedEmployeeGroups.map { $0["group"].str } }

    /// The digital employees group by group, in `employeeGroups` order: how Settings › 数字员工, the
    /// new-chat page and the team editor list them.
    var employeeSections: [(group: String, employees: [Employee])] {
        servedEmployeeGroups.map { g in (g["group"].str, g["employees"].strings.compactMap { employee($0) }) }
    }

    /// A group's name as the lists show it.
    static func groupTitle(_ group: String) -> String { group.isEmpty ? L.text("未分组") : group }

    func renameEmployeeGroup(_ from: String, to: String) async {
        do {
            _ = try await api.post("/api/employee-groups/rename", ["from": JSON(from), "to": JSON(to)])
            await loadSetup()
        } catch { fail(error) }
    }

    /// Put a whole group on one agent; each takes the agent's default model unless it was on it already.
    func bindEmployeeGroup(_ group: String, agent: String) async {
        do {
            let bound = try await api.post("/api/employee-groups/bind", ["group": JSON(group), "agent": JSON(agent)])
            await loadSetup()
            show(L.text("\(Self.groupTitle(group)) 的 \(bound.array.count) 位数字员工改用 \(self.agent(agent)?["name"].str ?? agent)"))
        } catch { fail(error) }
    }

    /// Write a group's digital employees as employee files (`<id>.md`, and `<id>.png` for a picture)
    /// into a folder named after the group, inside a folder the person picks.
    func exportEmployeeGroup(_ group: String) async {
        guard let base = chooseFolder(prompt: L.text("导出到这里"), message: L.text("会在这里新建文件夹「\(group)」，每位数字员工一个 .md 文件"), create: true) else { return }
        let dir = base.appendingPathComponent(group, isDirectory: true)
        do {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let members = employees.filter { $0.group == group }
            for employee in members {
                let text = try await api.text("/api/employees/\(API.q(employee.id))/file")
                try text.write(to: dir.appendingPathComponent("\(employee.id).md"), atomically: true, encoding: .utf8)
                if !employee.avatar.isEmpty, let png = try? await api.data("/api/employees/\(API.q(employee.id))/avatar") {
                    try png.write(to: dir.appendingPathComponent("\(employee.id).png"))
                }
            }
            show(L.text("已导出 \(members.count) 位数字员工到 \(L.tilde(dir.path))"))
            NSWorkspace.shared.activateFileViewerSelecting([dir])
        } catch { fail(error, context: L.text("导出失败")) }
    }
}
