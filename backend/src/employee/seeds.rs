//! The default digital employees built into Janus: their files and pictures, read once. Only
//! data: creating and updating the employees from them is `sync_seeds`'s; data upgrades read them
//! too (`store::migrations`).
// @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees

use crate::employee::file::EmployeeFile;

/// A default employee, created on a first start with no agent bound yet.
pub(crate) struct EmployeeSeed {
    /// What its file says, every field filled in.
    pub(crate) file: EmployeeFile,
    /// Whether it proposes digital employees in a chat; a default employee's file says so with
    /// `proposeEmployees: true`, which only default employees are read for.
    pub(crate) propose_employees: bool,
    /// Its picture, a square PNG.
    pub(crate) avatar: &'static [u8],
}

/// The default employees, two files each in `backend/src/assets/employees/`: `<id>.md` with the metadata in a `---`
/// header and the employee's instructions as the body, and `<id>.png`, its picture (256×256). They
/// are built into Janus,
/// in this order: the 产品研发 group, a lead and the specialists (research and market, PRD,
/// engineering, QA) a default team starts with, each named after the Chinese entrepreneur it
/// stands for; then the 对话 group, 老友 to talk something through with in a chat and 招聘顾问,
/// who designs digital employees in one.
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

impl EmployeeSeed {
    /// An employee file (`EmployeeFile`) that also names its `id`, `duty`, `color` and `initials`: a default
    /// employee leaves nothing to fill in.
    pub(crate) fn parse(text: &str, avatar: &'static [u8]) -> Result<EmployeeSeed, String> {
        let file = EmployeeFile::parse(text)?;
        for (key, value) in
            [("id", &file.id), ("duty", &file.duty), ("color", &file.color), ("initials", &file.initials)]
        {
            if value.is_empty() {
                return Err(format!("缺少 {key}"));
            }
        }
        let propose_employees = crate::base::front_matter::field(text, "proposeEmployees").is_some_and(|v| v == "true");
        Ok(EmployeeSeed { file, propose_employees, avatar })
    }
}
