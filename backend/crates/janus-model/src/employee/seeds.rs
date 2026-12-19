//! A default digital employee as Janus reads it from its file: every field filled in. Which ones
//! there are and their files are the service's (`employee::seeds`); creating and updating the
//! employees from them is `sync_seeds`'s, and data upgrades read them too (`store::migrations`).

use crate::employee::file::EmployeeFile;

/// A default employee, created on a first start with no agent bound yet.
pub struct EmployeeSeed {
    /// What its file says, every field filled in.
    pub file: EmployeeFile,
    /// Whether it proposes digital employees in a chat; a default employee's file says so with
    /// `proposeEmployees: true`, which only default employees are read for.
    pub propose_employees: bool,
    /// Its picture, a square PNG.
    pub avatar: &'static [u8],
}

impl EmployeeSeed {
    /// An employee file (`EmployeeFile`) that also names its `id`, `duty`, `color` and `initials`: a default
    /// employee leaves nothing to fill in.
    pub fn parse(text: &str, avatar: &'static [u8]) -> Result<EmployeeSeed, String> {
        let file = EmployeeFile::parse(text)?;
        for (key, value) in
            [("id", &file.id), ("duty", &file.duty), ("color", &file.color), ("initials", &file.initials)]
        {
            if value.is_empty() {
                return Err(format!("缺少 {key}"));
            }
        }
        let propose_employees = janus_base::front_matter::field(text, "proposeEmployees").is_some_and(|v| v == "true");
        Ok(EmployeeSeed { file, propose_employees, avatar })
    }
}
