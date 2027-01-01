//! An Agent out of quota in a record, the same for a goal run and a Solo: its members stop
//! (`stop_for_quota`), and go on once it is settled (`settle_quota`), on another Agent (for this
//! record only; the digital employees stay as they are) or on the same one. A member that changed
//! Agents takes its session along when it can (`bring_session`). What stopping and going on mean
//! for the work is each holder's.

use crate::registry::Registry;
use crate::{Ctx, Holder, HubState, Member, RecordSnapshot, Sessions};
use anyhow::{Context, Result, bail};
use janus_agents::Agent;
use janus_agents::kinds::AgentKind;
use janus_agents::quota::{Needs, choices};
use janus_agents::session_options::{member_session, session_label};
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use janus_base::zh;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_library::employee::Employee;
use janus_model::record::Actor;
use janus_model::record::LogOwner;
use janus_model::record::crew::CrewChanged;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::quota::{Moved, RanOut, Settled, open};
use serde::Deserialize;
use serde_json::json;
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::sync::{Arc, MutexGuard};

/// How a wait for quota is answered: `to` names the Agent its members go on on, none the same one.
#[derive(Clone, Copy, Debug)]
pub struct Answer<'a> {
    pub key: &'a str,
    pub to: Option<&'a str>,
    /// The person wants `to` used from now on, without asking.
    pub always: bool,
    /// Nobody was asked.
    pub automatic: bool,
}

/// A session of a member that may have changed Agents since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brought {
    /// It was opened on the Agent the member is on now.
    Stayed,
    /// It was another Agent's of the same kind; its record is where this one finds it now.
    Carried,
    /// It cannot go on on this Agent.
    Left,
}

/// What `members` ask of the Agent they move to. Only a goal run's lead needs one that can lead: a
/// Solo's one member is alone.
pub fn needs<M: Borrow<Member>>(members: &[M], owner: LogOwner) -> Needs {
    let mut models: Vec<String> = members.iter().map(|m| m.borrow().model.clone()).filter(|m| !m.is_empty()).collect();
    models.sort();
    models.dedup();
    let plan = members.iter().any(|m| janus_agents::plan_mode::plans(&m.borrow().session));
    Needs { lead: owner == LogOwner::Run && members.iter().any(|m| m.borrow().lead), plan, models }
}

/// The Agent session `sid` of member `id` lives with, when it changed Agents since the session was
/// last opened: the one it left first.
fn left_with(events: &[Event], id: &str, sid: &str) -> Option<String> {
    since_opened(events, sid).iter().filter(|e| e.kind() == EventKind::QuotaSettled).find_map(|e| {
        let s: Settled = serde_json::from_value(e.data.clone()?).ok()?;
        (s.to.is_some() && s.members.iter().any(|m| m == id)).then_some(s.agent)
    })
}

/// Whether member `id` left the team since session `sid` was last opened: who came back since was
/// taken in anew, on any Agent.
fn left_since(events: &[Event], id: &str, sid: &str) -> bool {
    since_opened(events, sid).iter().filter(|e| e.kind() == EventKind::RunCrewChanged).any(|e| {
        let changed = e.data.as_ref().and_then(|d| CrewChanged::deserialize(d).ok());
        changed.is_some_and(|c| c.left.iter().any(|m| m.id == id))
    })
}

/// The events since session `sid` was last opened; none when it never was.
fn since_opened<'a>(events: &'a [Event], sid: &str) -> &'a [Event] {
    let opened = events.iter().rposition(|e| {
        matches!(e.kind(), EventKind::AttemptStarted | EventKind::MemberStatus | EventKind::SessionRewind)
            && e.data.as_ref().is_some_and(|d| d["session"] == sid)
    });
    opened.map_or(&[], |at| &events[at..])
}

impl Sessions {
    /// Agent `agent` failed a session of `h` with `error`: its quota is out. Its members stop until
    /// that is settled: the wait is open from here, once per Agent however many of its sessions
    /// find out. None when nobody is on it any more: who it was already goes on elsewhere. Under
    /// the holder's lock `st`, with whatever the holder decides about the work that broke off.
    pub fn stop_for_quota<H: Holder + ?Sized>(
        &self,
        h: &H,
        st: &mut HubState<H::Own>,
        agent: &str,
        error: &str,
    ) -> Option<RanOut> {
        if let Some(wait) = st.quota.iter().find(|w| w.agent == agent) {
            return Some(wait.clone());
        }
        let wait = ran_out(&h.hub().members(), agent, error)?;
        self.emit(h, wait.event());
        st.quota.push(wait.clone());
        Some(wait)
    }

    /// `stop_for_quota` for record `id` of `held`, which may have left memory with the session that
    /// broke off.
    pub fn stop_record_for_quota<H: Holder>(
        &self,
        held: &Registry<H>,
        id: &str,
        agent: &str,
        error: &str,
    ) -> Result<Option<RanOut>> {
        if let Some(h) = held.get(id) {
            return Ok(self.stop_for_quota(&*h, &mut h.hub().st.lock().unwrap(), agent, error));
        }
        if let Some(wait) = open(&self.k.db.events(id, 0)?).into_iter().find(|w| w.agent == agent) {
            return Ok(Some(wait));
        }
        let row = self.k.db.record(id)?.context("没有这个记录")?;
        let here: Vec<Member> = stored_members(&row)?.into_iter().filter(|m| !m.left).collect();
        let wait = ran_out(&here, agent, error);
        if let Some(wait) = &wait {
            self.record(id, wait.event())?;
        }
        Ok(wait)
    }

    /// Agent `agent` was found out of quota by record `id` of `held`, which `wait` is open for, if
    /// any of its members is still on it: kept on the Agent (`Agent::out_of_quota_at`), and settled
    /// here when the person set who stands in for it. Says whether it was. Without the holder's lock.
    pub fn out_of_quota<H: Holder>(&self, held: &Registry<H>, id: &str, agent: &str, wait: Option<&RanOut>) -> bool {
        janus_base::config::logged(self.agents.ran_out(agent), "keeping that an Agent is out of quota");
        let Some(wait) = wait else { return false };
        let use_stand_in = || -> Result<bool> {
            let Some(to) = self.stand_in_of(held, id, wait)? else { return Ok(false) };
            self.settle_quota(held, id, Answer { key: &wait.key, to: Some(&to), always: false, automatic: true })?;
            Ok(true)
        };
        janus_base::config::logged(use_stand_in(), "moving to an Agent's stand-in").unwrap_or(false)
    }

    /// Settle wait `a.key` of record `id` of `held`: its members are on the Agent the answer names
    /// from now on, in memory and in the record's snapshot, and what that says of the Agents (it has
    /// quota again, who stands in for it) is kept with them. The holder then lets the work go on.
    /// An answer names an Agent that can take them over (`janus_agents::quota::choices`).
    pub fn settle_quota<H: Holder>(&self, held: &Registry<H>, id: &str, a: Answer<'_>) -> Result<Settled> {
        // Two answers never both find the wait open.
        let _one_at_a_time = self.changing_members();
        let row = self.k.db.record(id)?.context("没有这个记录")?;
        let live = held.get(id);
        let (waits, members) = match &live {
            Some(h) => (h.hub().st.lock().unwrap().quota.clone(), h.hub().everyone()),
            None => (open(&self.k.db.events(id, 0)?), stored_members(&row)?.into_iter().map(Arc::new).collect()),
        };
        let wait = waits.into_iter().find(|w| w.key == a.key).context("没有这个等额度的请求")?;
        let to = a.to.map(str::trim).filter(|to| !to.is_empty());
        if a.always && to.is_none() {
            bail!("「以后都这样换」要先选换成哪个 Agent");
        }
        // Those on it now: someone who joined on it since stops with the others, one who left does not.
        let on_it = |m: &Member| !m.left && m.agent == wait.agent;
        let theirs: Vec<Arc<Member>> = members.iter().filter(|m| on_it(m)).cloned().collect();
        let choice = match to {
            None => None,
            Some(to) => {
                let able = choices(&self.k, &wait.agent, &needs(&theirs, row.kind.owner()), Lang::Zh)?;
                Some(able.into_iter().find(|c| c.agent == to).with_context(|| {
                    zh!("不能换成 {to}：要换成通过了检查、额度没有用完的另一个 Agent，负责人还要支持 /goal")
                })?)
            }
        };
        let settled = Settled {
            key: wait.key.clone(),
            agent: wait.agent.clone(),
            agent_name: wait.agent_name.clone(),
            members: theirs.iter().map(|m| m.id.clone()).collect(),
            names: theirs.iter().map(|m| m.name.clone()).collect(),
            to: to.map(str::to_owned),
            to_name: choice.as_ref().map(|c| c.name.clone()).unwrap_or_default(),
            same_kind: choice.as_ref().is_none_or(|c| c.same_kind),
            always: a.always,
            automatic: a.automatic,
        };
        let mut moved = members;
        if let Some(to) = to {
            for m in moved.iter_mut().filter(|m| on_it(m)) {
                *m = Arc::new(self.member_on(m, to)?);
            }
            let new: Vec<Member> =
                moved.iter().filter(|m| settled.members.contains(&m.id)).map(|m| (**m).clone()).collect();
            // A skill goes where each kind of agent reads it.
            self.rebundle_members(&row.kind.dirs(&self.k.cfg.layout, id), &new, self.k.run_lang(id))?;
            self.k.db.set_snapshot(id, row.kind.owner(), &with_members(&row.snapshot, &new))?;
        }
        match &live {
            Some(h) => {
                // Changed and recorded under one lock: nobody starts on the new Agent before the
                // log says they moved, which is how their sessions are found (`left_with`).
                let mut st = h.hub().st.lock().unwrap();
                h.hub().set_members(moved);
                st.quota.retain(|w| w.key != settled.key);
                self.emit(&**h, settled.event());
            }
            None => {
                self.record(id, settled.event())?;
            }
        }
        match (&settled.to, settled.always) {
            (None, _) => self.agents.quota_back(&settled.agent)?,
            (Some(to), true) => self.agents.stand_in(&settled.agent, to)?,
            (Some(_), false) => {}
        }
        Ok(settled)
    }

    /// The turn at changing who a record's members are or what they run on: one change at a time,
    /// each on top of the one before.
    pub fn changing_members(&self) -> MutexGuard<'_, ()> {
        self.changing_members.lock().unwrap()
    }

    /// Whether the person set who stands in for `agent` in `h`, and that one can take its members now.
    pub fn has_stand_in<H: Holder + ?Sized>(&self, h: &H, agent: &str) -> bool {
        let members: Vec<Arc<Member>> = h.hub().members().into_iter().filter(|m| m.agent == agent).collect();
        let found = self.agents.stand_in_for(agent, &needs(&members, h.hub().log.owner()));
        janus_base::config::logged(found, "reading an Agent's stand-in").flatten().is_some()
    }

    /// The Agent the members of `wait` in record `id` go to without asking, when the person set one
    /// (`Agent::stand_in`) that can take them.
    pub fn stand_in_of<H: Holder>(&self, held: &Registry<H>, id: &str, wait: &RanOut) -> Result<Option<String>> {
        let row = self.k.db.record(id)?.context("没有这个记录")?;
        let members: Vec<Arc<Member>> = match held.get(id) {
            Some(h) => h.hub().members(),
            None => stored_members(&row)?.into_iter().map(Arc::new).collect(),
        };
        let theirs: Vec<Arc<Member>> = members.into_iter().filter(|m| !m.left && m.agent == wait.agent).collect();
        self.agents.stand_in_for(&wait.agent, &needs(&theirs, row.kind.owner()))
    }

    /// Member `m` as it goes on on Agent `to`: the same person with the same instructions and
    /// resources. On another account of its kind the model, effort and controls stay, as far as it
    /// offers them; on another kind they are the Agent's defaults.
    pub fn member_on(&self, m: &Member, to: &str) -> Result<Member> {
        let agent = self.agents.agent(to)?;
        let (model, effort, session) = kept_on(&agent, m.kind, (&m.model, &m.effort, &m.session));
        Ok(Member {
            model,
            effort,
            permission: session_label(&session, agent.controls()),
            session,
            kind: agent.kind,
            prompt: agent.prompt.clone(),
            agent: agent.id,
            agent_name: agent.name,
            ..m.clone()
        })
    }

    /// Digital employee `e`, about to be alone in a chat, on Agent `to` this once (`member_on`).
    pub fn employee_on(&self, e: Employee, to: &str) -> Result<Employee> {
        self.can_take_over(&e.agent, to, &Needs::default())?;
        let (was, agent) = (self.agents.agent(&e.agent)?, self.agents.agent(to)?);
        let (model, effort, session) = kept_on(&agent, was.kind, (&e.model, &e.effort, &e.session));
        Ok(Employee { agent: agent.id, model, effort, session, ..e })
    }

    /// Whether Agent `to` can take over the work of `from`, which `needs` this of it.
    pub fn can_take_over(&self, from: &str, to: &str, needs: &Needs) -> Result<()> {
        if !choices(&self.k, from, needs, Lang::Zh)?.iter().any(|c| c.agent == *to) {
            bail!(zh!("不能把 {from} 换成 {to}：要换成通过了检查、额度没有用完的另一个 Agent，负责人还要支持 /goal"));
        }
        Ok(())
    }

    /// Put `members` of a record about to start on the Agents `swap` names for theirs (Agent out of
    /// quota to the one used this time), before their skills are bundled. `owner` is what starts: a
    /// goal run's lead goes only to an Agent that can lead.
    pub fn swap_agents(&self, members: &mut [Member], swap: &BTreeMap<String, String>, owner: LogOwner) -> Result<()> {
        // Everyone moves once, from where they are now.
        let now = members.to_vec();
        for (from, to) in swap {
            let theirs: Vec<Member> = now.iter().filter(|m| m.agent == *from).cloned().collect();
            if theirs.is_empty() || from == to {
                continue;
            }
            self.can_take_over(from, to, &needs(&theirs, owner))?;
            for m in theirs {
                let at = members.iter().position(|x| x.id == m.id).expect("one of them");
                members[at] = self.member_on(&m, to)?;
            }
        }
        Ok(())
    }

    /// Session `sid` of `m`, about to be loaded, as record `events` say where it was: brought over
    /// to the Agent the member is on now when it changed Agents since. One from before the member
    /// left the team and came back is not theirs to go on in.
    pub fn bring_session(&self, events: &[Event], m: &Member, sid: &str) -> Brought {
        if left_since(events, &m.id, sid) {
            return Brought::Left;
        }
        let Some(from) = left_with(events, &m.id, sid).filter(|from| *from != m.agent) else { return Brought::Stayed };
        if !self.agents.agent(&from).is_ok_and(|a| a.kind == m.kind) {
            return Brought::Left;
        }
        let (old, new) = (self.agents.agent_config(&from), self.agents.agent_config(&m.agent));
        match janus_agents::agent_records::carry(m.kind, &old, &new, sid) {
            Ok(true) => Brought::Carried,
            Ok(false) => Brought::Left,
            Err(err) => {
                janus_base::config::log(format!("could not carry session {sid} from {from} to {}: {err}", m.agent));
                Brought::Left
            }
        }
    }

    /// Member `m` opened its session on the Agent it moved to: on record which of the two it was, the
    /// same session (`carried`) or a new one told where things stand. Nothing when it did not move.
    pub fn record_moved<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, m: &Member, brought: Brought, carried: bool) {
        if brought == Brought::Stayed {
            return;
        }
        let moved = Moved {
            member: m.id.clone(),
            name: m.name.clone(),
            agent: m.agent.clone(),
            agent_name: m.agent_name.clone(),
            carried,
        };
        self.emit(
            h,
            ev(EventKind::SessionMoved, Actor::Janus, moved.text(Lang::Zh))
                .to(Actor::of(&m.id))
                .scope(ctx.subtask, ctx.attempt)
                .data(json!(moved)),
        );
    }

    /// A turn of `ctx`'s session that began at `started` ended with `text`: its Agent answered, so
    /// it has quota. What an agent says about its quota instead of failing is no answer: a line of
    /// it, not an answer that mentions a quota.
    pub(crate) fn turn_answered<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>, started: i64, text: &str) {
        /// Longer than any agent's notice of its quota, in characters.
        const NOTICE: usize = 300;
        let text = text.trim();
        let notice = text.chars().count() <= NOTICE && janus_base::problem::agent::out_of_quota(text);
        if text.is_empty() || notice {
            return;
        }
        let Some(m) = h.hub().member(ctx.member) else { return };
        janus_base::config::logged(self.agents.answered(&m.agent, started), "keeping that an Agent has quota again");
        // Someone went on on it without answering: nothing waits for it any more.
        let mut st = h.hub().st.lock().unwrap();
        let Some(at) = st.quota.iter().position(|w| w.agent == m.agent && w.at < started) else { return };
        let wait = st.quota.remove(at);
        let settled = Settled {
            key: wait.key,
            agent: wait.agent,
            agent_name: wait.agent_name,
            members: wait.members,
            names: wait.names,
            to: None,
            to_name: String::new(),
            same_kind: true,
            always: false,
            automatic: true,
        };
        self.emit(h, settled.event());
        drop(st);
        h.quota_settled();
    }
}

/// Everyone record `row`'s snapshot has.
fn stored_members(row: &RecordRow) -> Result<Vec<Member>> {
    Ok(RecordSnapshot::of(&row.snapshot)?.members.unwrap_or_default())
}

/// The model, effort and controls (`was`) someone who was on an Agent of `kind` has on `agent`: on
/// another account of the same kind their own, as far as it offers them; else its defaults.
fn kept_on(
    agent: &Agent,
    kind: AgentKind,
    was: (&str, &str, &serde_json::Value),
) -> (String, String, serde_json::Value) {
    let keeps = agent.kind == kind;
    let (model, effort, session) = was;
    let kept = member_session(if keeps { session } else { &serde_json::Value::Null }, agent);
    let session = janus_agents::plan_mode::in_plan_mode(kept, agent, janus_agents::plan_mode::plans(session));
    if keeps && agent.offers_model(model) {
        return (model.to_string(), effort.to_string(), session);
    }
    (String::new(), String::new(), session)
}

/// What Janus tells a conversation whose turn broke off for quota, once it can go on: the turn
/// itself is in its session, or in the history a new one starts with.
pub fn go_on_words(l: Lang) -> &'static str {
    l.pick(
        "[Janus] 你上一轮没做完就停了，因为你用的账号额度用完了；现在可以接着做。从停下的地方继续回应用户的上一条消息，不要重做已经完成的部分。",
        "[Janus] Your last turn stopped before it was done, because the account you ran on was out of quota; you can go on now. Continue with the user's last message from where you stopped; do not redo finished parts.",
    )
}

/// The wait for `agent`, of its `members`; none when it has none.
fn ran_out<M: Borrow<Member>>(members: &[M], agent: &str, error: &str) -> Option<RanOut> {
    let theirs: Vec<&Member> = members.iter().map(Borrow::borrow).filter(|m| m.agent == agent).collect();
    Some(RanOut {
        key: janus_base::util::new_id("quota"),
        agent: agent.into(),
        agent_name: theirs.first()?.agent_name.clone(),
        members: theirs.iter().map(|m| m.id.clone()).collect(),
        names: theirs.iter().map(|m| m.name.clone()).collect(),
        error: janus_base::text::clip(error, 400),
        at: now_ms(),
    })
}

/// Snapshot `kept` with `changed` in place of the members of the same ids.
pub(crate) fn with_members(kept: &serde_json::Value, changed: &[Member]) -> serde_json::Value {
    let mut snapshot = kept.clone();
    for m in snapshot["members"].as_array_mut().into_iter().flatten() {
        if let Some(new) = changed.iter().find(|c| m["id"] == c.id.as_str()) {
            *m = json!(new);
        }
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::sessions;
    use janus_agents::testkit::test_agent;
    use janus_base::testkit::scratch;
    use janus_library::testkit::test_employee;
    use janus_store::ConfigKind;

    fn event(seq: i64, kind: EventKind, data: serde_json::Value) -> Event {
        Event { seq, ..ev(kind, Actor::Janus, "").data(data).into_event("r", LogOwner::Run) }
    }

    /// A session is where its member was when it was last opened, whatever moved since: the Agent
    /// of the first swap after that.
    #[test]
    fn a_session_is_with_the_agent_it_was_last_opened_on() {
        let swap = |seq, from: &str, to: Option<&str>, who: &str| {
            let s = Settled {
                key: format!("k{seq}"),
                agent: from.into(),
                agent_name: from.into(),
                members: vec![who.into()],
                names: vec![who.into()],
                to: to.map(str::to_owned),
                to_name: String::new(),
                same_kind: true,
                always: false,
                automatic: false,
            };
            event(seq, EventKind::QuotaSettled, json!(s))
        };
        let opened = |seq, sid: &str| event(seq, EventKind::AttemptStarted, json!({ "session": sid }));
        let mut log = vec![opened(1, "s1"), swap(2, "a", None, "m1"), swap(3, "x", Some("y"), "m2")];
        assert_eq!(left_with(&log, "m1", "s1"), None, "it went on on the same Agent, and the other is not it");
        log.extend([swap(4, "a", Some("b"), "m1"), swap(5, "b", Some("c"), "m1")]);
        assert_eq!(left_with(&log, "m1", "s1").as_deref(), Some("a"), "never opened on b");
        assert_eq!(left_with(&log, "m1", "s2"), None, "no such session");
        log.push(opened(6, "s1"));
        assert_eq!(left_with(&log, "m1", "s1"), None);
    }

    /// Starting on other Agents: another account keeps the model it offers, another kind takes its
    /// defaults, and an Agent that cannot take someone over is refused.
    #[test]
    fn members_start_on_the_agents_swapped_in() {
        let dir = scratch::dir("session-quota");
        let s = sessions(&dir);
        let options = |models: &[&str]| json!({ "model": { "id": "model", "options": models.iter().map(|m| json!({ "value": m })).collect::<Vec<_>>() }, "controls": [] });
        let agent = |id: &str, kind: &str, extra| {
            s.k.db.put_config(ConfigKind::Agent, id, &test_agent(id, kind, extra), 1).unwrap();
        };
        agent("cx", "codex", json!({ "outOfQuotaAt": 5, "options": options(&["big"]) }));
        agent("cx2", "codex", json!({ "name": "另一个", "options": options(&["big"]) }));
        agent("cx3", "codex", json!({ "options": options(&["small"]) }));
        agent("cc", "claude", json!({}));
        agent("pi", "pi", json!({}));
        for (id, lead) in [("lead", true), ("m1", false)] {
            let e = test_employee(id, json!({ "agent": "cx", "model": "big", "effort": "high", "lead": lead }));
            s.k.db.put_config(ConfigKind::Employee, id, &e, 1).unwrap();
        }
        let crew = || -> Vec<Member> {
            let person = |id: &str, lead| {
                s.employee_member(&s.library.employee(id).unwrap(), &s.library.items().unwrap(), lead).unwrap()
            };
            vec![person("lead", true), person("m1", false)]
        };
        let swap = |to: &str| BTreeMap::from([("cx".to_string(), to.to_string())]);
        let on = |to: &str, owner| {
            let mut members = crew();
            s.swap_agents(&mut members, &swap(to), owner).map(|()| members)
        };
        let moved = on("cx2", LogOwner::Run).unwrap();
        for m in &moved {
            assert_eq!((m.agent.as_str(), m.agent_name.as_str()), ("cx2", "另一个"));
            assert_eq!((m.model.as_str(), m.effort.as_str()), ("big", "high"));
        }
        assert_eq!(on("cx3", LogOwner::Run).unwrap()[1].model, "", "it has no such model");
        let other = on("cc", LogOwner::Run).unwrap();
        assert_eq!((other[0].model.as_str(), other[0].effort.as_str(), other[0].kind.as_str()), ("", "", "claude"));
        assert!(on("pi", LogOwner::Run).is_err(), "it cannot lead a goal");
        assert!(on("pi", LogOwner::Solo).is_ok(), "a chat has no goal");
        for bad in ["nobody", ""] {
            assert!(on(bad, LogOwner::Run).is_err(), "{bad:?}");
        }
        s.agents.ran_out("cx2").unwrap();
        assert!(on("cx2", LogOwner::Run).is_err(), "it is out itself");
        // Someone on none of the Agents named stays as they are.
        let mut members = crew();
        s.swap_agents(&mut members, &BTreeMap::from([("cc".to_string(), "cx3".to_string())]), LogOwner::Run).unwrap();
        assert!(members.iter().all(|m| m.agent == "cx"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
