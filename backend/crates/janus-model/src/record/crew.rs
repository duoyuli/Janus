//! The people of a goal run changed after it was handed over (`run.crew_changed`): who came, who
//! left, and whether someone else leads (only while it waits to start).

use super::events::EventKind;
use super::log::{Ev, ev};
use crate::record::Actor;
use janus_base::lang::Lang;
use janus_base::text::joined_zh;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CrewChanged {
    pub joined: Vec<InCrew>,
    pub left: Vec<InCrew>,
    /// Who leads from now on, when that is someone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
}

/// One who came or left: the member id, or, before the run has members, the id of who it is.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InCrew {
    pub id: String,
    pub name: String,
}

impl CrewChanged {
    /// What changed, without saying that the team did.
    pub fn what(&self, l: Lang) -> String {
        let names = |who: &[InCrew]| who.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(l.pick("、", ", "));
        let mut said = vec![];
        if let Some(lead) = &self.lead {
            said.push(tr!(l, "{}", "{} leads", l.pick(&joined_zh(&[lead, "当负责人"]), lead)));
        }
        if !self.joined.is_empty() {
            let who = names(&self.joined);
            said.push(tr!(l, "{}", "{} joined", l.pick(&joined_zh(&[&who, "加入"]), &who)));
        }
        if !self.left.is_empty() {
            let who = names(&self.left);
            said.push(tr!(l, "{}", "{} left", l.pick(&joined_zh(&[&who, "离开"]), &who)));
        }
        said.join(l.pick("，", "; "))
    }

    pub fn text(&self, l: Lang) -> String {
        let what = self.what(l);
        tr!(l, "队伍改了：{what}", "The team changed: {what}")
    }

    pub fn event(&self) -> Ev {
        ev(EventKind::RunCrewChanged, Actor::User, self.text(Lang::Zh)).to(Actor::Lead).data(json!(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_says_who_came_and_who_left() {
        let who = |name: &str| vec![InCrew { id: name.into(), name: name.into() }];
        let both = CrewChanged { joined: who("开发"), left: who("测试"), lead: None };
        assert_eq!(both.text(Lang::Zh), "队伍改了：开发加入，测试离开");
        let lead = CrewChanged { lead: Some("产品".into()), ..Default::default() };
        assert_eq!(lead.text(Lang::Zh), "队伍改了：产品当负责人");
        assert_eq!(both.text(Lang::En), "The team changed: 开发 joined; 测试 left");
    }
}
