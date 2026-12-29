//! The groups digital employees are listed under, the same in the settings, the start page and
//! the project editor.

use super::Employee;
use super::fixed::{group_in, is_fixed_group};
use janus_base::lang::Lang;
use serde::Serialize;

/// The digital employees of one group, as the lists show them.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EmployeeGroup {
    /// The group's name; empty for the employees in no group.
    pub group: String,
    /// Its name as the lists show it.
    pub title: String,
    /// It comes first and keeps its name (`fixed`).
    pub fixed: bool,
    /// Its employees by id, in the order they are listed.
    pub employees: Vec<String>,
}

/// The groups digital employees are listed under: the one of those that always stay, the other named
/// ones by name (numbers by value, case ignored), then the employees in no group. Settings, the start page and the project editor
/// list them this way.
pub fn employee_groups(employees: &[impl AsRef<Employee>], lang: Lang) -> Vec<EmployeeGroup> {
    let employees: Vec<&Employee> = employees.iter().map(AsRef::as_ref).collect();
    let mut named: Vec<&str> =
        employees.iter().map(|employee| group_in(&employee.group, lang)).filter(|g| !g.is_empty()).collect();
    named.sort_by(|a, b| is_fixed_group(b).cmp(&is_fixed_group(a)).then_with(|| natural(a, b)));
    named.dedup();
    if employees.iter().any(|employee| employee.group.is_empty()) {
        named.push("");
    }
    named
        .into_iter()
        .map(|g| EmployeeGroup {
            group: g.into(),
            title: if g.is_empty() { lang.pick("未分组", "No Group").into() } else { g.into() },
            fixed: is_fixed_group(g),
            employees: employees
                .iter()
                .filter(|employee| group_in(&employee.group, lang) == g)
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
            json!({ "id": "old", "name": "老友", "agent": "", "group": "对话" }),
        ]
        .into_iter()
        .map(with)
        .collect();
        let groups = employee_groups(&employees, Lang::En);
        let names: Vec<(&str, &str)> = groups.iter().map(|g| (g.group.as_str(), g.title.as_str())).collect();
        assert_eq!(names, [("Chats", "Chats"), ("组9", "组9"), ("组10", "组10"), ("", "No Group")]);
        assert_eq!(groups.iter().map(|g| g.fixed).collect::<Vec<_>>(), [true, false, false, false]);
        assert_eq!(
            (&groups[0].employees[..], &groups[3].employees[..]),
            (&["old".to_string()][..], &["x".to_string()][..])
        );
    }
}
