//! The default employees that always stay: 老友, 招聘顾问 and 接口人, whom other parts of Janus lead
//! to. The person changes everything about them but where they are listed: they are not deleted,
//! archived or merged away, and their group, 「对话」, comes first and keeps its name. They are told
//! by the default they came from (`SeedMark`), never by a name, which the person may change. One
//! archived or deleted before this was so stays as it is.

use super::Employee;
use janus_base::lang::Lang;
use janus_base::tr;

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

#[cfg(test)]
mod tests;
