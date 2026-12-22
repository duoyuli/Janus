//! Someone who already does what a new digital employee is for: the editor points them out, so the
//! person can use them instead. Duties are compared by their words, with no model.

use super::Employee;
use crate::skill::quality::words;

/// Two duties are alike when they share this much of the shorter one's words. A duty is one
/// sentence, and one that says more than the other may still cover it.
const ALIKE: f64 = 0.4;
/// A duty with fewer words than this says too little to compare.
const COMPARABLE: usize = 3;

/// The one of `employees` at work whose duty reads most like `duty`, other than `id` itself.
// @project-doc docs/domains/20261031-agents_and_employees.md#similar_duty
pub fn similar<'a>(id: &str, duty: &str, employees: &'a [impl AsRef<Employee>]) -> Option<&'a Employee> {
    let draft = words(duty);
    if draft.len() < COMPARABLE {
        return None;
    }
    let mut best: Option<(f64, &Employee)> = None;
    for employee in employees.iter().map(AsRef::as_ref).filter(|e| e.id != id && !e.archived()) {
        let other = words(&employee.duty);
        if other.len() < COMPARABLE {
            continue;
        }
        let shared = draft.intersection(&other).count() as f64 / draft.len().min(other.len()) as f64;
        if shared >= ALIKE && best.is_none_or(|(s, _)| shared > s) {
            best = Some((shared, employee));
        }
    }
    best.map(|(_, employee)| employee)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn employee(id: &str, duty: &str) -> Employee {
        Employee { id: id.into(), duty: duty.into(), ..Employee::default() }
    }

    /// The closest of those who read alike; not itself, someone archived, or a duty that says too
    /// little.
    #[test]
    fn a_duty_someone_has_already_is_found() {
        let mut all = vec![
            employee("dev", "写方案、写代码、补测试"),
            employee("qa", "独立验证别人的改动，只看不改"),
            employee("short", "测试"),
        ];
        let found = |all: &[Employee], id: &str, duty: &str| similar(id, duty, all).map(|e| e.id.clone());
        assert_eq!(found(&all, "", "写前端代码、补测试").as_deref(), Some("dev"));
        assert_eq!(found(&all, "", "验证改动、跑测试，只看不改").as_deref(), Some("qa"));
        assert_eq!(found(&all, "", "写公众号和更新说明"), None);
        assert_eq!(found(&all, "", "测试"), None);
        assert_eq!(found(&all, "dev", "写方案、写代码、补测试"), None, "not itself");
        all[0].archived_at = Some(1);
        assert_eq!(found(&all, "", "写前端代码、补测试"), None, "not someone archived");
    }

    /// The default employees do different things, and are not taken for each other.
    #[test]
    fn the_default_employees_are_not_alike() {
        let all: Vec<Employee> =
            crate::testkit::assets().employees.iter().map(|e| employee(&e.file.id, &e.file.duty)).collect();
        for e in &all {
            assert_eq!(similar(&e.id, &e.duty, &all).map(|s| &s.id), None, "{}", e.id);
        }
    }
}
