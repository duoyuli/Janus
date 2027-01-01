//! An agent making room in its context, as it says so (`session.compaction`): by ACP's
//! `compaction_update`, or in a way of its own (`Profile::compaction`). One of its own accord and one the
//! person asked for (`/compact`) are told the same way.

use crate::Sessions;
use crate::*;
use janus_agents::kinds::{AgentKind, CompactionSaid};
use janus_base::lang::Lang;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::compaction::{Compaction, CompactionState};
use serde_json::{Value, json};

/// The compactions of one turn, each by the id its agent gives it and as last put on record.
#[derive(Default)]
pub struct Compactions(Vec<(Option<String>, Compaction)>);

impl Compactions {
    /// Which one is meant by `id`; without one, the one under way.
    fn find(&self, id: Option<&str>) -> Option<usize> {
        self.0.iter().rposition(|(known, c)| match id {
            Some(id) => known.as_deref() == Some(id),
            None => c.state == CompactionState::InProgress,
        })
    }

    /// The place of the compaction `said` tells of, as it now stands; `None` when that is on record already.
    /// What the agent leaves out stands.
    fn tell(&mut self, said: CompactionSaid) -> Option<usize> {
        let found = self.find(said.id.as_deref());
        let at = found.unwrap_or_else(|| {
            self.0.push((said.id, Compaction::new(said.state)));
            self.0.len() - 1
        });
        let known = &mut self.0[at].1;
        let now = Compaction {
            state: said.state,
            of: known.of,
            before: said.before.or(known.before),
            after: said.after.or(known.after),
            error: said.error.or_else(|| known.error.clone()),
        };
        let news = found.is_none() || *known != now;
        *known = now;
        news.then_some(at)
    }
}

impl Sessions {
    /// Put on record what the agent `said` of a compaction.
    pub(crate) fn compacting<H: Holder + ?Sized>(
        &self,
        h: &H,
        mut said: CompactionSaid,
        all: &mut Compactions,
        ctx: &Ctx<'_>,
    ) {
        said.error = said.error.map(|why| self.redacted(h, &why, ctx));
        if let Some(at) = all.tell(said) {
            self.compaction_on_record(h, all, at, ctx);
        }
    }

    /// The turn is over: a compaction that did not say how it ended was cut short.
    pub(crate) fn end_compactions<H: Holder + ?Sized>(&self, h: &H, all: &mut Compactions, ctx: &Ctx<'_>) {
        for at in 0..all.0.len() {
            if all.0[at].1.state == CompactionState::InProgress {
                all.0[at].1.state = CompactionState::Cancelled;
                self.compaction_on_record(h, all, at, ctx);
            }
        }
    }

    fn compaction_on_record<H: Holder + ?Sized>(&self, h: &H, all: &mut Compactions, at: usize, ctx: &Ctx<'_>) {
        let now = &mut all.0[at].1;
        let e = ev(EventKind::SessionCompaction, Actor::of(ctx.member), now.text(Lang::Zh));
        let seq = self.emit(h, e.data(json!(now)).scope(ctx.subtask, ctx.attempt));
        now.of.get_or_insert(seq);
    }
}

/// What a notification (its method and params) says of a compaction of session `sid`; a subagent's context is
/// its own.
pub(crate) fn said(kind: AgentKind, sid: &str, (method, params): (&str, &Value)) -> Option<CompactionSaid> {
    if params["sessionId"] != sid {
        return None;
    }
    if let Some(read) = kind.profile().compaction {
        return read(method, params);
    }
    let u = &params["update"];
    if method != "session/update" || u["sessionUpdate"] != "compaction_update" {
        return None;
    }
    // The official runtimes tell AIR clients, which Janus is, how big the context was: Claude Code's once it is
    // done, in an update of its own.
    let size = &u["_meta"]["jetbrains"]["air"]["contextCompaction"];
    Some(CompactionSaid {
        id: u["compactionId"].as_str().map(str::to_owned),
        state: CompactionState::parse(u["status"].as_str()?)?,
        before: size["preTokens"].as_i64(),
        after: size["postTokens"].as_i64(),
        error: u["error"].as_str().or(u["error"]["message"].as_str()).map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What goes on record as `kind` says `u` by `method`: its place, and the compaction as it then stands.
    fn told(all: &mut Compactions, kind: AgentKind, method: &str, u: Value) -> Option<(usize, Compaction)> {
        let params = json!({ "sessionId": "s1", "update": u });
        let at = all.tell(said(kind, "s1", (method, &params)).unwrap())?;
        let now = all.0[at].1.clone();
        all.0[at].1.of.get_or_insert(7);
        Some((at, now))
    }

    /// Claude Code says how big the context was in an update after the one that it is done; what it says
    /// again is not put on record again.
    #[test]
    fn what_comes_later_is_of_the_same_compaction() {
        let mut all = Compactions::default();
        let update =
            |status: &str| json!({ "sessionUpdate": "compaction_update", "compactionId": "c1", "status": status });
        let mut told = |u: Value| told(&mut all, AgentKind::Claude, "session/update", u).map(|(_, now)| now);
        assert_eq!(told(update("in_progress")), Some(Compaction::new(CompactionState::InProgress)));
        let done = told(update("completed")).unwrap();
        assert_eq!((done.state, done.of, done.before), (CompactionState::Completed, Some(7), None));
        let mut sized = update("completed");
        sized["_meta"] =
            json!({ "jetbrains": { "air": { "contextCompaction": { "preTokens": 13219, "postTokens": 3405 } } } });
        let now = told(sized.clone()).unwrap();
        assert_eq!((now.of, now.before, now.after), (Some(7), Some(13219), Some(3405)));
        assert_eq!(told(sized), None);
        assert_eq!(told(update("completed")), None, "what it leaves out stands");
    }

    /// Without ids, a word on a compaction is of the one under way, or of a new one when none is.
    #[test]
    fn grok_names_none_of_its_compactions() {
        let mut all = Compactions::default();
        let mut tell = |u: Value| told(&mut all, AgentKind::Grok, "_x.ai/session_notification", u).unwrap();
        let sized = json!({ "sessionUpdate": "auto_compact_completed", "tokens_before": 120, "tokens_after": 35 });
        assert_eq!(tell(json!({ "sessionUpdate": "auto_compact_started", "tokens_used": 120 })).0, 0);
        let (at, now) = tell(sized.clone());
        assert_eq!((at, now.state, now.before, now.after), (0, CompactionState::Completed, Some(120), Some(35)));
        assert_eq!(tell(sized).0, 1, "one that only says it is done");
        assert_eq!(tell(json!({ "sessionUpdate": "auto_compact_failed", "error": "boom" })).1.error.unwrap(), "boom");
    }
}
