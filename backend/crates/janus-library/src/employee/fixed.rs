//! The default employees that always stay: 老友, 招聘顾问 and 接口人, whom other parts of Janus lead
//! to. The person changes everything about them but where they are listed: they are not deleted,
//! archived or merged away, and their group, 「对话」, comes first and keeps its name. They are told
//! by the default they came from (`SeedMark`), never by a name, which the person may change. One
//! archived or deleted before this was so stays as it is.

use super::{Employee, EmployeeView};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::Serialize;

/// The default digital employee to talk something through with.
const FRIEND: &str = "friend";
/// The default digital employee that designs and tidies up the others.
pub const RECRUITER: &str = "recruiter";
/// The default digital employee that has work done for the person and answers for it.
pub const LIAISON: &str = "liaison";

const FIXED: [&str; 3] = [FRIEND, RECRUITER, LIAISON];

/// The group they are listed under, in Chinese (as records keep it) and in English.
const GROUP: (&str, &str) = ("对话", "Chats");

pub(super) fn fixed_group(lang: Lang) -> &'static str {
    lang.pick(GROUP.0, GROUP.1)
}

/// Whether `group`, in either language, is the one that comes first and keeps its name.
pub(super) fn is_fixed_group(group: &str) -> bool {
    group == GROUP.0 || group == GROUP.1
}

/// `group` as `lang` calls it: only the fixed one has a name in each.
pub(super) fn group_in(group: &str, lang: Lang) -> &str {
    if is_fixed_group(group) { fixed_group(lang) } else { group }
}

impl Employee {
    /// Whether it is one of those that always stay.
    // @project-doc docs/domains/20261031-agents_and_employees.md#fixed_employees
    pub fn fixed(&self) -> bool {
        self.seed.as_ref().is_some_and(|s| FIXED.contains(&s.id.as_str()))
    }

    /// The group it is listed under, as `lang` calls it, whatever its record says.
    pub(super) fn group_in(&self, lang: Lang) -> &str {
        if self.fixed() { fixed_group(lang) } else { group_in(&self.group, lang) }
    }

    /// Why it cannot go, when it is one that always stays.
    pub(crate) fn stays(&self, lang: Lang) -> Option<String> {
        self.fixed().then(|| {
            tr!(
                lang,
                "「{}」是 Janus 自带的，不能删除、归档或并给别人；名字、指令和 Agent 都可以改",
                "“{}” comes with Janus and cannot be deleted, archived or merged into someone else; its name, instructions and Agent can be changed",
                self.name
            )
        })
    }
}

/// The way straight into a new chat with 接口人 in a project (`liaison` of `GET /api/setup`): who
/// it is, what it does in a line, and what a menu calls it.
#[derive(Serialize)]
pub struct LiaisonEntry {
    pub employee: String,
    pub line: String,
    pub talk: String,
}

/// 接口人 of `employees`, `None` once it is archived or gone.
pub fn liaison(employees: &[EmployeeView], lang: Lang) -> Option<LiaisonEntry> {
    let of = |e: &Employee| e.seed.as_ref().is_some_and(|s| s.id == LIAISON) && !e.archived();
    let e = employees.iter().map(|v| &v.employee).find(|e| of(e))?;
    // It has work done by others only while the person lets it.
    let line = if e.can_dispatch {
        lang.pick("说要什么，它派人做并核对", "It gets what you ask done and checked")
    } else {
        lang.pick("说说这个项目里的事", "Talk about this project")
    };
    Some(LiaisonEntry {
        employee: e.id.clone(), line: line.into(), talk: tr!(lang, "和{}聊", "Chat with {}", e.name)
    })
}

#[cfg(test)]
mod tests;
