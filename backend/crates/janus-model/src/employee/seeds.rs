//! A default digital employee as Janus reads it from its file: every field filled in. The files
//! are built in by `janus-assets` (`EMPLOYEE_FILES`); creating and updating the employees from them
//! is the service's (`sync_seeds`), and data upgrades read them too.

use crate::employee::file::EmployeeFile;
use janus_base::lang::Lang;

/// A default employee, created on a first start with no agent bound yet.
#[derive(Clone)]
pub struct EmployeeSeed {
    /// What its file says, every field filled in.
    pub file: EmployeeFile,
    /// What it is called in English (`nameEn` in its file); `file.name` is its Chinese name.
    pub name_en: String,
    /// Whether it proposes digital employees in a chat; a default employee's file says so with
    /// `proposeEmployees: true`, which only default employees are read for.
    pub propose_employees: bool,
    /// Its picture, a square PNG.
    pub avatar: &'static [u8],
}

impl EmployeeSeed {
    /// What it is called in `lang`, until the person names it.
    pub fn name(&self, lang: Lang) -> &str {
        lang.pick(&self.file.name, &self.name_en)
    }

    /// An employee file (`EmployeeFile`) that also names its `id`, `nameEn`, `duty`, `color` and `initials`: a default
    /// employee leaves nothing to fill in.
    pub fn parse(text: &str, avatar: &'static [u8]) -> Result<EmployeeSeed, String> {
        let file = EmployeeFile::parse(text)?;
        let name_en = janus_base::front_matter::field(text, "nameEn").unwrap_or_default();
        for (key, value) in [
            ("id", &file.id),
            ("nameEn", &name_en),
            ("duty", &file.duty),
            ("color", &file.color),
            ("initials", &file.initials),
        ] {
            if value.is_empty() {
                return Err(format!("缺少 {key}"));
            }
        }
        let propose_employees = janus_base::front_matter::field(text, "proposeEmployees").is_some_and(|v| v == "true");
        Ok(EmployeeSeed { file, name_en, propose_employees, avatar })
    }

    /// Every default employee of `files` (id, text, picture), in their order. A file that does not
    /// read is a fault of the build, named with what is wrong.
    pub fn all(files: &'static [(&str, &str, &[u8])]) -> Vec<EmployeeSeed> {
        files
            .iter()
            .map(|(id, text, avatar)| {
                EmployeeSeed::parse(text, avatar).unwrap_or_else(|err| panic!("employees/{id}.md：{err}"))
            })
            .collect()
    }
}
