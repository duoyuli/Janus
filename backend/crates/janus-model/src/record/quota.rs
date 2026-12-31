//! An Agent out of quota in a record: whose work waits for it (`quota.ran_out`), how that was
//! settled (`quota.settled`), and which waits are open as the log leaves them.

use super::crew::{CrewChanged, InCrew};
use super::events::EventKind;
use super::log::{Ev, Event, ev};
use crate::record::Actor;
use janus_base::lang::Lang;
use janus_base::text::joined_zh;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Agent `agent` ran out of quota in a record, and its members there stopped. Until it is settled
/// this is an open request of the person's, answered by its `key`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RanOut {
    pub key: String,
    pub agent: String,
    pub agent_name: String,
    /// Everyone on that Agent then, by member id, and what they are called.
    pub members: Vec<String>,
    pub names: Vec<String>,
    /// What the Agent failed with.
    pub error: String,
    /// When (ms): a turn begun after that which gets its answer says the quota is back.
    pub at: i64,
}

impl RanOut {
    /// Those who `left` the team wait for nothing here any more.
    pub fn leave(&mut self, left: &[InCrew]) {
        let theirs = std::mem::take(&mut self.members).into_iter().zip(std::mem::take(&mut self.names));
        (self.members, self.names) = theirs.filter(|(m, _)| !left.iter().any(|x| x.id == *m)).unzip();
    }

    pub fn text(&self, l: Lang) -> String {
        let (agent, names) = (&self.agent_name, self.names.join(l.pick("、", ", ")));
        match l {
            Lang::Zh => joined_zh(&[&format!("{agent} 的额度用完了，"), &names, "停在这里"]),
            Lang::En => format!("{agent} is out of quota; {names} stopped here"),
        }
    }

    pub fn event(&self) -> Ev {
        ev(EventKind::QuotaRanOut, Actor::Janus, self.text(Lang::Zh)).to(Actor::User).data(json!(self))
    }
}

/// How a wait for quota ended: the members go on on another Agent, or on the same one, or they all
/// left the team (no `members`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Settled {
    pub key: String,
    pub agent: String,
    pub agent_name: String,
    pub members: Vec<String>,
    pub names: Vec<String>,
    /// The Agent they go on on; none for the same one, which the person dealt with.
    pub to: Option<String>,
    pub to_name: String,
    /// It is of the same kind: the model and the settings stayed.
    pub same_kind: bool,
    /// The person wants it done this way from now on, without asking.
    pub always: bool,
    /// Nobody was asked: `to` is the Agent's stand-in, or the Agent answered again.
    pub automatic: bool,
}

impl Settled {
    pub fn text(&self, l: Lang) -> String {
        let (agent, to, names) = (&self.agent_name, &self.to_name, self.names.join(l.pick("、", ", ")));
        if self.members.is_empty() {
            return tr!(l, "等 {agent} 额度的人都离开了队伍", "Everyone who waited for {agent}'s quota left the team");
        }
        if self.to.is_none() && self.automatic {
            return match l {
                Lang::Zh => joined_zh(&[&format!("{agent} 又有额度了，"), &names, "接着做"]),
                Lang::En => format!("{agent} has quota again; {names} went on"),
            };
        }
        if self.to.is_none() {
            return tr!(l, "额度的事你处理好了，还用 {agent} 接着做", "You dealt with the quota; {agent} goes on");
        }
        let mut said = match (l, self.automatic) {
            (Lang::Zh, true) => {
                joined_zh(&[&format!("{agent} 的额度用完了，"), &names, &format!("按你的设置改用 {to} 接着做")])
            }
            (Lang::En, true) => format!("{agent} is out of quota; {names} went on on {to}, as you set"),
            (Lang::Zh, false) => joined_zh(&[&names, &format!("改用 {to} 接着做")]),
            (Lang::En, false) => format!("{names} went on on {to}"),
        };
        if !self.same_kind {
            said.push_str(l.pick("，模型和设置用它的默认值", ", with its default model and settings"));
        }
        if self.always {
            said.push_str(l.pick("；以后额度用完都这样换", "; it is done this way from now on"));
        }
        said
    }

    pub fn event(&self) -> Ev {
        let who = if self.automatic { Actor::Janus } else { Actor::User };
        ev(EventKind::QuotaSettled, who, self.text(Lang::Zh)).data(json!(self))
    }
}

/// A member's session, as it changed Agents (`session.moved`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub member: String,
    pub name: String,
    pub agent: String,
    pub agent_name: String,
    /// The same session goes on; else a new one was opened and told where things stand.
    pub carried: bool,
}

impl Moved {
    pub fn text(&self, l: Lang) -> String {
        let (name, agent) = (&self.name, &self.agent_name);
        match (l, self.carried) {
            (Lang::Zh, true) => joined_zh(&[name, &format!("在 {agent} 上接着原来的会话")]),
            (Lang::En, true) => format!("{name} carries on in the same session on {agent}"),
            (Lang::Zh, false) => {
                joined_zh(&["原来的会话接不上，", name, &format!("在 {agent} 上开了新会话，带上了任务和已有改动")])
            }
            (Lang::En, false) => format!(
                "The earlier session could not go on; {name} opened a new one on {agent} with the task and the changes so far"
            ),
        }
    }
}

/// Those who `left` the team wait no more in `open`: the waits nobody is left in end, as returned.
pub fn leave(open: &mut Vec<RanOut>, left: &[InCrew]) -> Vec<Settled> {
    open.iter_mut().for_each(|w| w.leave(left));
    let (over, still) = std::mem::take(open).into_iter().partition(|w| w.members.is_empty());
    *open = still;
    let over: Vec<RanOut> = over;
    let ended = over.into_iter().map(|w| Settled {
        key: w.key,
        agent: w.agent,
        agent_name: w.agent_name,
        members: vec![],
        names: vec![],
        to: None,
        to_name: String::new(),
        same_kind: true,
        always: false,
        automatic: true,
    });
    ended.collect()
}

/// Follow event `e` in the waits `open` as the events before it left them. A record that ended,
/// was handed over or was stopped waits for nothing any more.
pub fn follow(open: &mut Vec<RanOut>, e: &Event) {
    let of = |k: &str| e.data.as_ref().and_then(|d| d[k].as_str()).unwrap_or_default().to_string();
    match e.kind() {
        EventKind::QuotaRanOut => {
            if let Some(wait) = e.data.as_ref().and_then(|d: &Value| RanOut::deserialize(d).ok()) {
                open.retain(|w| w.agent != wait.agent);
                open.push(wait);
            }
        }
        EventKind::QuotaSettled => open.retain(|w| w.key != of("key")),
        EventKind::RunCrewChanged => {
            if let Some(c) = e.data.as_ref().and_then(|d: &Value| CrewChanged::deserialize(d).ok()) {
                open.iter_mut().for_each(|w| w.leave(&c.left));
            }
        }
        EventKind::RunDelivered | EventKind::RunCancelled | EventKind::RunRoundStopped | EventKind::RunFailed => {
            open.clear()
        }
        _ => {}
    }
}

/// The waits a record's `events` leave open, oldest first.
pub fn open(events: &[Event]) -> Vec<RanOut> {
    let mut waits = vec![];
    for e in events {
        follow(&mut waits, e);
    }
    waits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::LogOwner;

    fn ran_out(key: &str, agent: &str) -> RanOut {
        RanOut {
            key: key.into(),
            agent: agent.into(),
            agent_name: agent.to_uppercase(),
            members: vec!["dev".into(), "qa".into()],
            names: vec!["开发".into(), "测试".into()],
            error: "usage limit".into(),
            at: 1,
        }
    }

    #[test]
    fn a_name_in_latin_letters_stands_apart() {
        let zh = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            let out = RanOut { names: names.clone(), ..ran_out("k", "codex") }.text(Lang::Zh);
            let to = Settled { names, ..settled("k", Some("pi")) };
            let set = Settled { automatic: true, ..to.clone() }.text(Lang::Zh);
            let back = Settled { automatic: true, to: None, ..to.clone() }.text(Lang::Zh);
            [out, to.text(Lang::Zh), set, back]
        };
        assert_eq!(
            zh(&["小林", "Robin"]),
            [
                "CODEX 的额度用完了，小林、Robin 停在这里",
                "小林、Robin 改用 PI 接着做",
                "A 的额度用完了，小林、Robin 按你的设置改用 PI 接着做",
                "A 又有额度了，小林、Robin 接着做"
            ]
        );
        assert_eq!(zh(&["小林"])[0], "CODEX 的额度用完了，小林停在这里");
        let moved = |name: &str, carried| {
            Moved { member: "m".into(), name: name.into(), agent: "pi".into(), agent_name: "Pi".into(), carried }
                .text(Lang::Zh)
        };
        assert_eq!(moved("Robin", true), "Robin 在 Pi 上接着原来的会话");
        assert_eq!(moved("Robin", false), "原来的会话接不上，Robin 在 Pi 上开了新会话，带上了任务和已有改动");
        assert_eq!(moved("小林", true), "小林在 Pi 上接着原来的会话");
    }

    fn settled(key: &str, to: Option<&str>) -> Settled {
        Settled {
            key: key.into(),
            agent: "a".into(),
            agent_name: "A".into(),
            members: vec!["dev".into()],
            names: vec!["开发".into()],
            to: to.map(str::to_owned),
            to_name: to.unwrap_or_default().to_uppercase(),
            same_kind: true,
            always: false,
            automatic: false,
        }
    }

    fn log(evs: Vec<Ev>) -> Vec<Event> {
        evs.into_iter().map(|e| e.into_event("r", LogOwner::Run)).collect()
    }

    /// A wait is open from its Agent running out until it is settled or the record is over.
    #[test]
    fn a_wait_is_open_until_it_is_settled() {
        let keys = |evs: Vec<Ev>| open(&log(evs)).into_iter().map(|w| w.key).collect::<Vec<_>>();
        let (a, b) = (|| ran_out("q1", "a").event(), || ran_out("q2", "b").event());
        assert_eq!(keys(vec![a(), b()]), ["q1", "q2"]);
        assert_eq!(keys(vec![a(), b(), settled("q1", Some("c")).event()]), ["q2"]);
        assert_eq!(keys(vec![a(), settled("q9", None).event()]), ["q1"], "another request's answer");
        // One Agent has one wait: heard of again, the newer stands.
        assert_eq!(keys(vec![a(), ran_out("q3", "a").event()]), ["q3"]);
        assert!(keys(vec![a(), ev(EventKind::RunCancelled, Actor::User, "")]).is_empty());
        assert_eq!(keys(vec![ev(EventKind::RunDelivered, Actor::Janus, ""), b()]), ["q2"], "after a delivery");
    }

    /// Someone who left the team waits no more; a wait nobody is left in stays until it is settled.
    #[test]
    fn who_left_waits_for_nothing() {
        let gone = |ids: &[&str]| {
            let left = ids.iter().map(|id| InCrew { id: id.to_string(), name: id.to_string() }).collect();
            CrewChanged { left, ..Default::default() }.event()
        };
        let after = |evs| open(&log(evs)).into_iter().map(|w| (w.members, w.names)).collect::<Vec<_>>();
        let a = || ran_out("q1", "a").event();
        assert_eq!(after(vec![a(), gone(&["dev"])]), [(vec!["qa".to_string()], vec!["测试".to_string()])]);
        assert_eq!(after(vec![a(), gone(&["someone"])])[0].0, ["dev", "qa"]);
        let mut waits = open(&log(vec![a(), ran_out("q2", "b").event()]));
        waits[1].members.truncate(1);
        let over = leave(&mut waits, &[InCrew { id: "dev".into(), name: "开发".into() }]);
        assert_eq!((waits.len(), over.len(), over[0].key.as_str()), (1, 1, "q2"));
        let all_left = Settled { key: "q1".into(), ..over[0].clone() };
        assert_eq!(Settled { agent_name: "A".into(), ..all_left.clone() }.text(Lang::Zh), "等 A 额度的人都离开了队伍");
        assert_eq!(after(vec![a(), gone(&["dev", "qa"])]), [(vec![], vec![])]);
        assert!(after(vec![a(), gone(&["dev", "qa"]), all_left.event()]).is_empty());
    }

    #[test]
    fn a_settled_wait_says_how() {
        let text = |f: &dyn Fn(&mut Settled)| {
            let mut s = settled("q1", Some("b"));
            f(&mut s);
            s.text(Lang::Zh)
        };
        assert_eq!(settled("q1", None).text(Lang::Zh), "额度的事你处理好了，还用 A 接着做");
        assert_eq!(text(&|_| ()), "开发改用 B 接着做");
        assert!(text(&|s| s.same_kind = false).contains("默认值"));
        assert!(text(&|s| s.always = true).contains("以后"));
        assert!(text(&|s| s.automatic = true).starts_with("A 的额度用完了，开发按你的设置改用 B"));
    }
}
