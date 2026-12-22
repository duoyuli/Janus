import JanusBase
import JanusDesign
import JanusState
import JanusWire

/// Which digital employees the list shows: those with these words in their name or duty, of one part.
package struct EmployeeFilter: Equatable {
    enum Part: CaseIterable { case all, idle, spare }

    var query = ""
    var part = Part.all

    func keeps(_ e: Employee) -> Bool {
        let q = query.trimmingCharacters(in: .whitespaces)
        let kept = switch part {
        case .all: true
        case .idle: e.json["usage"]["idle"].truthy
        case .spare: e.spare
        }
        return kept && (q.isEmpty || e.name.localizedCaseInsensitiveContains(q) || e.duty.localizedCaseInsensitiveContains(q))
    }
}

/// Who is in the list of Settings › 数字员工和团队, in its order, and which of them its page shows.
extension AgentsStore {
    /// The groups with who is listed in each, in the order the server gives (those most at work lately first).
    var listedSections: [(group: String, employees: [Employee])] {
        root.employeeSections.map { ($0.group, $0.employees.filter(filter.keeps)) }.filter { !$0.1.isEmpty }
    }
    /// The archived ones, under everyone else.
    var listedArchived: [Employee] { filter.part == .all ? root.employees.filter { $0.archived && filter.keeps($0) } : [] }

    /// The one the page shows: the one chosen, else the first there is.
    package var shownEmployee: Employee? {
        root.employee(root.settingsEmployee ?? "")
            ?? root.employeeSections.lazy.compactMap(\.employees.first).first ?? root.employees.first
    }

    /// Delete `employee`, once the person agrees. One still in use says where and what to do instead,
    /// in the server's words, before anything is asked: read again first, as a Loop made meanwhile
    /// sends no news of the setup. The page goes on to the next in the list when it showed the one
    /// deleted, and otherwise stays.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_delete
    package func remove(_ employee: Employee) async {
        await root.loadSetup()
        guard let employee = root.employee(employee.id) else { return }
        if let why = employee.inUse { return root.fail(why) }
        if edit(of: employee).dirty, !confirmDiscard() { return }
        let asked = question(L.text("删除「\(employee.name)」？"), L.text("历史版本也会删掉，找不回来。只是不常用的话，归档就行。"), ok: L.text("删除"))
        guard root.services.effects.ask(asked) else { return }
        let shown = shownEmployee?.id == employee.id
        let next = self.next(after: employee.id)
        do {
            try await root.delete(.employees, employee.id)
            if shown { root.settingsEmployee = next }
            root.show(L.text("已删除 \(employee.name)"))
        } catch { root.fail(error) }
    }

    /// Who comes after `id` in the list as it is shown, or before it at the end; the first when it is
    /// not listed.
    func next(after id: String) -> String? {
        let listed = (listedSections.flatMap(\.employees) + listedArchived).map(\.id)
        guard let i = listed.firstIndex(of: id) else { return listed.first }
        return i + 1 < listed.count ? listed[i + 1] : i > 0 ? listed[i - 1] : nil
    }
}
