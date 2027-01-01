//! A member went on in a new session because its agent could not go back into the one it had
//! (`session.replaced`): which member, and why, said to the person where it happened.

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};
use serde_json::json;

wire_enum! {
    /// Why the earlier session could not go on.
    pub enum Lost {
        /// The agent says it has no such session: its record was deleted, or cleaned up by the agent.
        Gone = "gone",
        /// The work moved to another folder, and the agent takes no session along.
        Moved = "moved",
        /// The agent declares neither `session/resume` nor `session/load`.
        Unsupported = "unsupported",
    }
}

/// What a `session.replaced` says. It names no session under `session`, which would read as the one
/// that is open (`last_lead_session`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Replaced {
    pub member: String,
    pub agent_name: String,
    pub why: Lost,
    /// The session that did not go on.
    pub earlier: String,
    /// The new one was told what was said so far; else only where the work stands.
    pub history: bool,
}

impl Replaced {
    pub fn text(&self, l: Lang) -> String {
        let agent = &self.agent_name;
        let why = match self.why {
            Lost::Gone => tr!(l, "{agent} 找不到原来的会话了", "{agent} no longer has the earlier one"),
            Lost::Moved => tr!(
                l,
                "换了文件夹，{agent} 不能把原来的会话带过去",
                "the folder changed, and {agent} cannot take a session along"
            ),
            Lost::Unsupported => {
                tr!(l, "{agent} 不支持回到原来的会话", "{agent} cannot go back into an earlier one")
            }
        };
        match self.history {
            true => tr!(
                l,
                "换了新会话：{why}。最近的对话已经告诉它，更早的细节它不记得",
                "New session: {why}. It was told the recent conversation, and does not remember earlier details"
            ),
            false => tr!(
                l,
                "换了新会话：{why}。现在的进展已经告诉它，之前的细节它不记得",
                "New session: {why}. It was told where things stand, and does not remember earlier details"
            ),
        }
    }

    pub fn event(&self) -> Ev {
        ev(EventKind::SessionReplaced, Actor::Janus, self.text(Lang::Zh)).to(Actor::of(&self.member)).data(json!(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_why_and_reads_back() {
        let mut r = Replaced {
            member: "lead".into(),
            agent_name: "Codex".into(),
            why: Lost::Gone,
            earlier: "s-1".into(),
            history: true,
        };
        assert_eq!(r.text(Lang::Zh), "换了新会话：Codex 找不到原来的会话了。最近的对话已经告诉它，更早的细节它不记得");
        let e = r.event();
        let data = e.data.clone().unwrap();
        assert_eq!(data["why"], "gone");
        assert!(data["session"].is_null(), "it would read as the session that is open");
        assert_eq!(Replaced::deserialize(&data).unwrap(), r);
        (r.why, r.history) = (Lost::Moved, false);
        assert!(r.text(Lang::En).starts_with("New session: the folder changed"), "{}", r.text(Lang::En));
    }
}
