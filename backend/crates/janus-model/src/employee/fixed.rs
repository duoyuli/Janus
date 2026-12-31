//! Which of the default employees that always stay someone is (`Fixed`), and the work only that one
//! has. It is who they are, not a setting: nobody is given it, and it is taken from nobody.

use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use serde_json::Value;

wire_enum! {
    /// One of the default digital employees that always stay, by the id of its default.
    pub enum Fixed {
        /// 老友, to talk something through with.
        Friend = "friend",
        /// 招聘顾问, that designs and tidies up the others.
        Recruiter = "recruiter",
        /// 项目主控, that has work done for the person and answers for it.
        ProjectHub = "project-hub",
    }
}

impl Fixed {
    /// Those among `members`, the members a record's snapshot keeps.
    pub fn among(members: &Value) -> impl Iterator<Item = Fixed> {
        members.as_array().into_iter().flatten().filter_map(|m| Fixed::parse(m["fixed"].as_str()?))
    }

    /// Whether its chats propose digital employees and changes to them (`propose_employees`,
    /// `propose_tidy`), which the person saves.
    pub fn proposes(self) -> bool {
        self == Fixed::Recruiter
    }

    /// Whether its chats in a project hand work out to others (`dispatch`).
    pub fn dispatches(self) -> bool {
        self == Fixed::ProjectHub
    }
}

/// What 项目主控 is called in Chinese and in English until the person names it, as its file says too.
const PROJECT_HUB: (&str, &str) = ("项目主控", "Project Hub");

/// What 项目主控 is called in `lang` until the person names it.
pub fn project_hub_name(lang: Lang) -> &'static str {
    lang.pick(PROJECT_HUB.0, PROJECT_HUB.1)
}

/// 项目主控, called `name`, as a sentence says who it is: 「项目主控」, and with its name only once the
/// person gave it one, 「项目主控「小林」」. A record keeps the name in the language it began in, so its
/// own name in either language is none.
pub fn project_hub_called(name: &str, lang: Lang) -> String {
    match name.is_empty() || name == PROJECT_HUB.0 || name == PROJECT_HUB.1 {
        true => lang.pick(PROJECT_HUB.0, "the project hub").into(),
        false => tr!(lang, "项目主控「{name}」", "the project hub “{name}”"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_hub_is_named_only_once_the_person_names_it() {
        for own in ["项目主控", "Project Hub", ""] {
            assert_eq!(project_hub_called(own, Lang::Zh), "项目主控");
            assert_eq!(project_hub_called(own, Lang::En), "the project hub");
        }
        assert_eq!(project_hub_called("小林", Lang::Zh), "项目主控「小林」");
        assert_eq!(project_hub_called("Ada", Lang::En), "the project hub “Ada”");
    }
}
