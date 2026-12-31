//! Which of the default employees that always stay someone is (`Fixed`), and the work only that one
//! has. It is who they are, not a setting: nobody is given it, and it is taken from nobody.

use janus_base::wire_enum;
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
