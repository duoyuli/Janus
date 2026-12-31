//! The default employees that always stay: 老友, 招聘顾问 and 项目主控, whom other parts of Janus lead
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

    /// Whether it is listed in that group, by the person or for good: they are for talking to alone,
    /// and are not brought into a team (`Library::checked_team`).
    pub(crate) fn chats_alone(&self) -> bool {
        self.fixed().is_some() || is_fixed_group(&self.group)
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

/// Why `people`, all of whom chat alone (`Employee::chats_alone`), cannot be in a team, and what the
/// person can do about each: one of their own can be moved to another group. `None` for nobody.
pub(crate) fn not_in_a_team(people: &[&Employee], lang: Lang) -> Option<String> {
    let names = |fixed: bool| {
        let of = people.iter().filter(|e| e.fixed().is_some() == fixed);
        of.map(|e| tr!(lang, "「{}」", "“{}”", e.name)).collect::<Vec<_>>().join(lang.pick("", ", "))
    };
    let (shipped, own) = (names(true), names(false));
    let group = fixed_group(lang);
    let mut said = vec![];
    if !shipped.is_empty() {
        said.push(tr!(
            lang,
            "{shipped}在「{group}」分组里，只用来单独对话，不能加进队伍，请先移掉",
            "{shipped}: in the “{group}” group, for talking to one on one, so not in a team. Remove them first"
        ));
    }
    if !own.is_empty() {
        said.push(tr!(
            lang,
            "{own}在「{group}」分组里，不能加进队伍，请先移掉，或者到数字员工页换个分组再加",
            "{own}: in the “{group}” group, so not in a team. Remove them first, or move them to another group on the digital employees page"
        ));
    }
    (!said.is_empty()).then(|| said.join(lang.pick("；", ". ")))
}

impl Library {
    /// 招聘顾问 as `lang` calls it, while a chat with it can start: not archived, with an Agent.
    pub fn recruiter(&self, lang: Lang) -> Result<Option<Employee>> {
        let at_work = self.employees_at_work(lang)?;
        Ok(at_work.into_iter().find(|e| e.fixed() == Some(Fixed::Recruiter) && !e.agent.is_empty()))
    }

    /// 项目主控 as `lang` calls it, archived or not, with an Agent or none; `None` once deleted.
    pub fn project_hub(&self, lang: Lang) -> Result<Option<Employee>> {
        Ok(self.everyone(lang)?.into_iter().find(|e| e.fixed() == Some(Fixed::ProjectHub)))
    }
}

/// The way straight into a new chat with 项目主控 in a project (`projectHub` of `GET /api/setup`): who
/// it is, what it does in a line, and what a menu calls it.
#[derive(Serialize)]
pub struct ProjectHubEntry {
    pub employee: String,
    pub line: String,
    pub talk: String,
}

/// 项目主控 of `employees`, `None` once it is archived or gone.
pub fn project_hub(employees: &[EmployeeView], lang: Lang) -> Option<ProjectHubEntry> {
    let of = |e: &Employee| e.fixed() == Some(Fixed::ProjectHub) && !e.archived();
    let e = employees.iter().map(|v| &v.employee).find(|e| of(e))?;
    let line = lang.pick("说要什么，它派人做并核对", "It gets what you ask done and checked");
    Some(ProjectHubEntry {
        employee: e.id.clone(),
        line: line.into(),
        talk: tr!(lang, "和{}聊", "Chat with {}", e.name),
    })
}

#[cfg(test)]
mod tests;
