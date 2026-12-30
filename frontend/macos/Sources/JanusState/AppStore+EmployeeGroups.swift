import AppKit
import Foundation
import JanusBase
import JanusDesign
import JanusWire

/// Digital employees by group: how the lists order them.
extension AppStore {

    /// The groups digital employees are listed under, in the server's order (`employeeGroups` of
    /// `GET /api/setup`): named ones, then "" (no group).
    package var employeeGroups: [String] { servedEmployeeGroups.map { $0["group"].str } }

    /// The digital employees group by group, in `employeeGroups` order, those most at work lately first: how Settings › 数字员工, the
    /// start page and the team editor list them.
    package var employeeSections: [(group: String, employees: [Employee])] {
        servedEmployeeGroups.map { g in (g["group"].str, g["employees"].strings.compactMap { employee($0) }) }
    }

    /// The groups whose people may join a team, by the name the server gives each: not the one that
    /// always stays (`fixed`), whose people each talk with the person alone.
    package var teamGroups: [(group: String, title: String, employees: [Employee])] {
        servedEmployeeGroups.filter { !$0["fixed"].truthy }.map { g in
            (g["group"].str, g["title"].str, g["employees"].strings.compactMap { employee($0) })
        }
    }

    /// Whether `group` is the one that comes first and keeps its name, as the server says.
    package func isFixed(group: String) -> Bool { servedEmployeeGroups.contains { $0["group"].str == group && $0["fixed"].truthy } }

    /// A group's name as the lists show it.
    package static func groupTitle(_ group: String) -> String { group.isEmpty ? L.text("未分组") : group }
}
