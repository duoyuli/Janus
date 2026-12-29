//! A default digital employee as Janus reads it from its file. The files
//! are built in by `janus-assets` (`EMPLOYEE_FILES`); creating and updating the employees from them
//! is the service's (`sync_seeds`), and data upgrades read them too.

use crate::employee::file::EmployeeFile;
use janus_base::lang::Lang;

/// A default employee, created on a first start with no agent bound yet.
#[derive(Clone)]
pub struct EmployeeSeed {
    /// Its id, which its file is named after.
    pub id: String,
    /// What its file says.
    pub file: EmployeeFile,
    /// What it is called in English (`nameEn` in its file); `file.name` is its Chinese name.
    pub name_en: String,
    /// Whether it proposes digital employees in a chat; a default employee's file says so with
    /// `proposeEmployees: true`, which only default employees are read for.
    pub propose_employees: bool,
    /// Whether it dispatches work in a chat (`canDispatch: true`, read the same way).
    pub can_dispatch: bool,
    /// Its picture, a square PNG.
    pub avatar: &'static [u8],
}

impl EmployeeSeed {
    /// What it is called in `lang`, until the person names it.
    pub fn name(&self, lang: Lang) -> &str {
        lang.pick(&self.file.name, &self.name_en)
    }

    /// Employee file `<id>.md` (`EmployeeFile`), which also has its `nameEn` and a `duty`: what a
    /// default employee is told apart by and given work by.
    pub fn parse(id: &str, text: &str, avatar: &'static [u8]) -> Result<EmployeeSeed, String> {
        let file = EmployeeFile::parse(text)?;
        let name_en = janus_base::front_matter::field(text, "nameEn").unwrap_or_default();
        for (key, value) in [("nameEn", &name_en), ("duty", &file.duty)] {
            if value.is_empty() {
                return Err(format!("缺少 {key}"));
            }
        }
        let on = |key: &str| janus_base::front_matter::field(text, key).is_some_and(|v| v == "true");
        Ok(EmployeeSeed {
            id: id.to_string(),
            file,
            name_en,
            propose_employees: on("proposeEmployees"),
            can_dispatch: on("canDispatch"),
            avatar,
        })
    }

    /// Every default employee of `files` (id, text, picture), in their order. A file that does not
    /// read is a fault of the build, named with what is wrong.
    pub fn all(files: &'static [(&str, &str, &[u8])]) -> Vec<EmployeeSeed> {
        files
            .iter()
            .map(|(id, text, avatar)| {
                EmployeeSeed::parse(id, text, avatar).unwrap_or_else(|err| panic!("employees/{id}.md：{err}"))
            })
            .collect()
    }
}
