//! The default employees that always stay: 老友, 招聘顾问 and 接口人, whom other parts of Janus lead
//! to. The person changes everything about them but where they are listed: they are not deleted,
//! archived or merged away, and their group, 「对话」, comes first and keeps its name. They are told
//! by the default they came from (`SeedMark`), never by a name, which the person may change. One
//! archived or deleted before this was so stays as it is.

use super::{Employee, EmployeeView};
use crate::Library;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_model::employee::fixed::Fixed;
use serde::Serialize;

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
    /// Which of those that always stay it is, and so what only that one does; `None` for anyone else.
    // @project-doc docs/domains/20261031-agents_and_employees.md#fixed_employees
    pub fn fixed(&self) -> Option<Fixed> {
        self.seed.as_ref().and_then(|s| Fixed::parse(&s.id))
    }

    /// The group it is listed under, as `lang` calls it, whatever its record says.
    pub(super) fn group_in(&self, lang: Lang) -> &str {
        if self.fixed().is_some() { fixed_group(lang) } else { group_in(&self.group, lang) }
    }

    /// Why it cannot go, when it is one that always stays.
    pub(crate) fn stays(&self, lang: Lang) -> Option<String> {
        self.fixed().map(|_| {
            tr!(
                lang,
                "「{}」是 Janus 自带的，不能删除、归档或并给别人；名字、指令和 Agent 都可以改",
                "“{}” comes with Janus and cannot be deleted, archived or merged into someone else; its name, instructions and Agent can be changed",
                self.name
            )
        })
    }
}

impl Library {
    /// 招聘顾问 as `lang` calls it, while a chat with it can start: not archived, with an Agent.
    pub fn recruiter(&self, lang: Lang) -> Result<Option<Employee>> {
        let at_work = self.employees_at_work(lang)?;
        Ok(at_work.into_iter().find(|e| e.fixed() == Some(Fixed::Recruiter) && !e.agent.is_empty()))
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
    let of = |e: &Employee| e.fixed() == Some(Fixed::Liaison) && !e.archived();
    let e = employees.iter().map(|v| &v.employee).find(|e| of(e))?;
    let line = lang.pick("说要什么，它派人做并核对", "It gets what you ask done and checked");
    Some(LiaisonEntry {
        employee: e.id.clone(), line: line.into(), talk: tr!(lang, "和{}聊", "Chat with {}", e.name)
    })
}

#[cfg(test)]
mod tests;
