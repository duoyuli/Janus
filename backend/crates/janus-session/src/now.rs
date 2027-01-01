//! How full an open session's context is and the call it is in (`janus_model::session::now`): kept in
//! memory with the open session, and shown from there. Each change is told over
//! the live frames, for a page to read its view again. An agent reports its context after every model
//! request, so the log has it once a turn (`session.usage`), which is what a page shows once the session
//! is closed and what the ledger, the lead and the audit log read.

use crate::acp::updates::Turn;
use crate::*;
use janus_base::util::now_ms;
use janus_model::record::events::EventKind;
use janus_model::session::SessionKey;
use janus_model::session::now::{ContextRead, InCall, Now};
use serde_json::{Value, json};

/// How long a turn may go on with its newest context reading not on record: a restart loses no more.
const RECORD_EVERY_MS: i64 = 5 * 60_000;
/// How often a page is told that a call still goes on, for when the member last did something.
const CALL_EVERY_MS: i64 = 10_000;

/// The context readings of a turn that are not on record yet (`usage_update`), as the one reading that
/// stands for them: the newest of each count, and the fullest the context was.
#[derive(Default)]
pub struct Unrecorded {
    held: Option<Held>,
}

struct Held {
    since: i64,
    context: ContextRead,
    peak: Option<i64>,
    cost: Value,
}

impl Held {
    fn data(self) -> Value {
        let ContextRead { used, size, .. } = self.context;
        let mut data = json!({ "used": used, "size": size, "cost": self.cost });
        if let Some(peak) = self.peak.filter(|p| used.is_some_and(|u| *p > u)) {
            data["peak"] = json!(peak);
        }
        data
    }
}

impl Unrecorded {
    /// Take in one `usage_update`, and give what is to go on record before it: the readings so far once
    /// they are `RECORD_EVERY_MS` old, or when the agent's cumulative cost starts anew, which the ledger
    /// can only tell from both sides of it. A cost of 0 after one is a failed result, not a new start.
    fn take_in(&mut self, u: &Value, now: i64) -> Option<Value> {
        let cost = Some(&u["cost"]).filter(|c| c.is_object());
        let amount = |c: &Value| c["amount"].as_f64().unwrap_or(0.0);
        let before = self.held.take_if(|h| {
            now - h.since >= RECORD_EVERY_MS
                || cost.is_some_and(|c| {
                    h.cost.is_object()
                        && amount(c) > 0.0
                        && (amount(c) < amount(&h.cost) || c["currency"] != h.cost["currency"])
                })
        });
        let held = self.held.get_or_insert_with(|| Held {
            since: now,
            context: ContextRead::default(),
            peak: None,
            cost: Value::Null,
        });
        held.context.read(u["used"].as_i64(), u["size"].as_i64(), now);
        held.peak = held.peak.max(held.context.used);
        if let Some(cost) = cost.filter(|c| held.cost.is_null() || amount(c) > 0.0) {
            held.cost = cost.clone();
        }
        before.map(Held::data)
    }

    fn take(&mut self) -> Option<Value> {
        self.held.take().map(Held::data)
    }
}

impl Sessions {
    /// The agent said how full its context is, in `turn`.
    pub(crate) fn context_said<H: Holder + ?Sized>(&self, h: &H, u: &Value, turn: &mut Turn, ctx: &Ctx<'_>) {
        if let Some(data) = turn.context.take_in(u, now_ms()) {
            self.show(h, (EventKind::SessionUsage, String::new(), data), ctx);
        }
        self.keep_context(h, u, ctx);
    }

    /// The turn is over: its last context reading goes on record.
    pub(crate) fn record_context<H: Holder + ?Sized>(&self, h: &H, turn: &mut Turn, ctx: &Ctx<'_>) {
        if let Some(data) = turn.context.take() {
            self.show(h, (EventKind::SessionUsage, String::new(), data), ctx);
        }
    }

    /// What session `sid` says while no turn of Janus's runs: another command list (a skill it found, the
    /// list after a load), or how full its context is, which is on record from its last turn. Another
    /// session of the same agent's has a context of its own.
    pub(crate) fn said_between_turns<H: Holder + ?Sized>(&self, h: &H, sid: &str, params: &Value, ctx: &Ctx<'_>) {
        let u = &params["update"];
        match u["sessionUpdate"].as_str() {
            Some("usage_update") if params["sessionId"].as_str() != Some(sid) => {}
            Some("usage_update") => self.keep_context(h, u, ctx),
            _ => self.record_commands(h, u, ctx),
        }
    }

    fn keep_context<H: Holder + ?Sized>(&self, h: &H, u: &Value, ctx: &Ctx<'_>) {
        let changed = h.hub().with_open(&ctx.session(), |s| {
            let context = s.context.get_or_insert_default();
            let before = (context.used, context.size);
            context.read(u["used"].as_i64(), u["size"].as_i64(), now_ms());
            before != (context.used, context.size)
        });
        if changed == Some(true) {
            self.tell_now(h, ctx);
        }
    }

    /// The agent is in `call`.
    pub(crate) fn in_call<H: Holder + ?Sized>(&self, h: &H, call: InCall, turn: &mut Turn, ctx: &Ctx<'_>) {
        let changed = h.hub().with_open(&ctx.session(), |s| {
            let new = s.call.as_ref() != Some(&call);
            s.call = Some(call);
            new
        });
        if changed == Some(true) || now_ms() - turn.last_status >= CALL_EVERY_MS {
            turn.last_status = now_ms();
            self.tell_now(h, ctx);
        }
    }

    /// Call `id` ended; with none, every call did. Its record follows, so a page needs no word of it.
    pub(crate) fn out_of_call<H: Holder + ?Sized>(&self, h: &H, id: Option<&str>, ctx: &Ctx<'_>) {
        h.hub().with_open(&ctx.session(), |s| {
            s.call.take_if(|c| id.is_none_or(|id| c.id == id));
        });
    }

    fn tell_now<H: Holder + ?Sized>(&self, h: &H, ctx: &Ctx<'_>) {
        self.live(h, ctx, json!({ "kind": "now" }));
    }
}

impl<X> Hub<X> {
    fn with_open<T>(&self, session: &SessionKey, f: impl FnOnce(&mut OpenSession) -> T) -> Option<T> {
        self.st.lock().unwrap().sessions.get_mut(session).map(f)
    }

    /// Its open sessions as they are now.
    pub fn now(&self) -> Vec<Now> {
        let mut open: Vec<Now> = {
            let st = self.st.lock().unwrap();
            let now = |(session, s): (&SessionKey, &OpenSession)| Now {
                session: session.clone(),
                member: s.member.clone(),
                heard: 0,
                context: s.context,
                call: s.call.clone(),
                steers: s.steerable(),
            };
            st.sessions.iter().map(now).collect()
        };
        // One lock at a time: the watchdog's is taken with no other held.
        let watch = self.watch.lock().unwrap();
        for s in &mut open {
            s.heard = watch.get(&s.session).map_or(0, |w| w.last_ms);
        }
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(t: &mut Unrecorded, now: i64, used: i64, cost: Value) -> Option<Value> {
        t.take_in(&json!({ "used": used, "size": 200_000, "cost": cost }), now)
    }

    /// A turn's readings are one record: the newest, with the fullest beside it once it was compacted.
    #[test]
    fn a_turns_readings_are_one_record() {
        let mut t = Unrecorded::default();
        assert!(t.take().is_none(), "nothing said, nothing to record");
        for (at, used) in [(1, 52_000), (2, 180_000), (3, 40_000), (4, 0)] {
            assert!(read(&mut t, at, used, Value::Null).is_none());
        }
        assert_eq!(t.take().unwrap(), json!({ "used": 40_000, "size": 200_000, "cost": null, "peak": 180_000 }));
        assert!(t.take().is_none(), "recorded once");
    }

    /// In a turn that goes on for long, what a restart would lose is no older than `RECORD_EVERY_MS`.
    #[test]
    fn a_long_turn_is_recorded_as_it_goes() {
        let mut t = Unrecorded::default();
        assert!(read(&mut t, 0, 10, Value::Null).is_none());
        assert!(read(&mut t, RECORD_EVERY_MS - 1, 20, Value::Null).is_none());
        assert_eq!(read(&mut t, RECORD_EVERY_MS, 30, Value::Null).unwrap()["used"], 20);
        assert_eq!(t.take().unwrap()["used"], 30);
    }

    /// The cost before it starts anew is on record, so the ledger adds both parts.
    #[test]
    fn a_cost_that_starts_anew_keeps_what_came_before() {
        let usd = |amount: f64| json!({ "amount": amount, "currency": "USD" });
        let mut t = Unrecorded::default();
        assert!(read(&mut t, 1, 1, usd(0.1)).is_none());
        assert!(read(&mut t, 2, 2, usd(0.3)).is_none());
        assert!(read(&mut t, 3, 3, usd(0.0)).is_none(), "a failed result");
        assert!(read(&mut t, 4, 4, Value::Null).is_none());
        assert_eq!(read(&mut t, 5, 5, usd(0.05)).unwrap()["cost"], usd(0.3));
        assert_eq!(t.take().unwrap()["cost"], usd(0.05));
    }
}
