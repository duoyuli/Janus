//! The groups digital employees are listed under, the same in the settings, the new-chat page and
//! the project editor.

use super::Employee;
use janus_base::lang::Lang;
use serde::Serialize;

/// The digital employees of one group, as the lists show them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EmployeeGroup {
    /// The group's name; empty for the employees in no group.
    pub group: String,
    /// Its name as the lists show it.
    pub title: String,
    /// Its employees by id, in the order they are listed.
    pub employees: Vec<String>,
}

/// The groups digital employees are listed under: named ones by name (numbers by value, case
/// ignored), then the employees in no group. Settings, the new-chat page and the project editor
/// list them this way.
// @project-doc docs/domains/20261031-agents_and_employees.md#employee_groups
pub fn employee_groups(employees: &[impl AsRef<Employee>], lang: Lang) -> Vec<EmployeeGroup> {
    let employees: Vec<&Employee> = employees.iter().map(AsRef::as_ref).collect();
    let mut named: Vec<&str> =
        employees.iter().map(|employee| employee.group.as_str()).filter(|g| !g.is_empty()).collect();
    named.sort_by(|a, b| natural(a, b));
    named.dedup();
    if employees.iter().any(|employee| employee.group.is_empty()) {
        named.push("");
    }
    named
        .into_iter()
        .map(|g| EmployeeGroup {
            group: g.into(),
            title: if g.is_empty() { lang.pick("未分组", "No Group").into() } else { g.into() },
            employees: employees
                .iter()
                .filter(|employee| employee.group == g)
                .map(|employee| employee.id.clone())
                .collect(),
        })
        .collect()
}

/// `a` before `b` as names read: case ignored, runs of digits by their value.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = vec![];
        for c in s.to_lowercase().chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((d, part)) if *d == digit => part.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    }
    let (x, y) = (parts(a), parts(b));
    for ((dx, px), (dy, py)) in x.iter().zip(y.iter()) {
        let o = match (dx, dy) {
            (true, true) => {
                let (nx, ny) = (px.trim_start_matches('0'), py.trim_start_matches('0'));
                nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny))
            }
            _ => px.cmp(py),
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::laid_over as with;
    use serde_json::json;

    #[test]
    fn groups_read_as_the_lists_show_them() {
        let employees: Vec<Employee> = [
            json!({ "id": "pm", "name": "负责人", "agent": "c1", "lead": true, "group": "组10" }),
            json!({ "id": "dev", "name": "开发", "agent": "c1", "group": "组9" }),
            json!({ "id": "x", "name": "X", "agent": "", "group": "" }),
        ]
        .into_iter()
        .map(with)
        .collect();
        let groups = employee_groups(&employees, Lang::En);
        let names: Vec<(&str, &str)> = groups.iter().map(|g| (g.group.as_str(), g.title.as_str())).collect();
        assert_eq!(names, [("组9", "组9"), ("组10", "组10"), ("", "No Group")]);
        assert_eq!(groups[2].employees, ["x"]);
    }
}
