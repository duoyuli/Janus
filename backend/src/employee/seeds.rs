//! The default digital employees built into Janus: their files and pictures, read once
//! (`EmployeeSeed`). Only data: creating and updating the employees from them is `sync_seeds`'s;
//! data upgrades read them too (`store::migrations`).

use janus_model::employee::seeds::EmployeeSeed;

/// The default employees, two files each in `backend/src/assets/employees/`: `<id>.md` with the metadata in a `---`
/// header and the employee's instructions as the body, and `<id>.png`, its picture (256×256). They
/// are built into Janus,
/// in this order: the 产品研发 group, a lead and the specialists (research and market, PRD,
/// engineering, QA) a default team starts with, each named after the Chinese entrepreneur it
/// stands for; then the 对话 group, 老友 to talk something through with in a chat and 招聘顾问,
/// who designs digital employees in one.
// @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees
pub(crate) const EMPLOYEE_FILES: &[(&str, &str, &[u8])] = &[
    (
        "zhang-yiming",
        include_str!("../assets/employees/zhang-yiming.md"),
        include_bytes!("../assets/employees/zhang-yiming.png"),
    ),
    (
        "li-yanhong",
        include_str!("../assets/employees/li-yanhong.md"),
        include_bytes!("../assets/employees/li-yanhong.png"),
    ),
    (
        "zhang-xiaolong",
        include_str!("../assets/employees/zhang-xiaolong.md"),
        include_bytes!("../assets/employees/zhang-xiaolong.png"),
    ),
    (
        "qiu-bojun",
        include_str!("../assets/employees/qiu-bojun.md"),
        include_bytes!("../assets/employees/qiu-bojun.png"),
    ),
    ("lei-jun", include_str!("../assets/employees/lei-jun.md"), include_bytes!("../assets/employees/lei-jun.png")),
    ("friend", include_str!("../assets/employees/friend.md"), include_bytes!("../assets/employees/friend.png")),
    (
        "recruiter",
        include_str!("../assets/employees/recruiter.md"),
        include_bytes!("../assets/employees/recruiter.png"),
    ),
];

pub(crate) static SEEDS: std::sync::LazyLock<Vec<EmployeeSeed>> = std::sync::LazyLock::new(|| {
    EMPLOYEE_FILES
        .iter()
        .map(|(file, text, avatar)| {
            EmployeeSeed::parse(text, avatar)
                .unwrap_or_else(|err| panic!("backend/src/assets/employees/{file}.md：{err}"))
        })
        .collect()
});
