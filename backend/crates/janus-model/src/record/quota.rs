//! An Agent out of quota in a record: whose work waits for it (`quota.ran_out`), how that was
//! settled (`quota.settled`), and which waits are open as the log leaves them.

use super::events::EventKind;
use super::log::{Ev, Event, ev};
use crate::record::Actor;
use janus_base::lang::Lang;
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
    pub fn text(&self, l: Lang) -> String {
        let (agent, names) = (&self.agent_name, self.names.join(l.pick("、", ", ")));
        tr!(l, "{agent} 的额度用完了，{names}停在这里", "{agent} is out of quota; {names} stopped here")
    }

    pub fn event(&self) -> Ev {
        ev(EventKind::QuotaRanOut, Actor::Janus, self.text(Lang::Zh)).to(Actor::User).data(json!(self))
    }
}

/// How a wait for quota ended: the members go on on another Agent, or on the same one.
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
        if self.to.is_none() && self.automatic {
            return tr!(l, "{agent} 又有额度了，{names}接着做", "{agent} has quota again; {names} went on");
        }
        if self.to.is_none() {
            return tr!(l, "额度的事你处理好了，还用 {agent} 接着做", "You dealt with the quota; {agent} goes on");
        }
        let mut said = if self.automatic {
            tr!(
                l,
                "{agent} 的额度用完了，{names}按你的设置改用 {to} 接着做",
                "{agent} is out of quota; {names} went on on {to}, as you set"
            )
        } else {
            tr!(l, "{names}改用 {to} 接着做", "{names} went on on {to}")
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
        match self.carried {
            true => tr!(l, "{name}在 {agent} 上接着原来的会话", "{name} carries on in the same session on {agent}"),
            false => tr!(
                l,
                "原来的会话接不上，{name}在 {agent} 上开了新会话，带上了任务和已有改动",
                "The earlier session could not go on; {name} opened a new one on {agent} with the task and the changes so far"
            ),
        }
    }
}

/// Follow event `e` in the waits `open` as the events before it left them. A record that ended,
/// was handed over or was stopped waits for nothing any more.
// @project-doc docs/domains/20261031-run_lifecycle.md#quota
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
        EventKind::RunDelivered | EventKind::RunAccepted | EventKind::RunCancelled | EventKind::RunFailed => {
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
