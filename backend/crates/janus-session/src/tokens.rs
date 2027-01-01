//! The tokens a session uses, put on record (`session.usage`) as its agent says it used them: each
//! model call as it ends, so a turn that is stopped or whose agent dies has those it got to. What an
//! agent says of a whole turn when the prompt comes back, and of the session so far, is only looked at
//! for what it did not say call by call (Claude Code's compaction and the small calls it makes for
//! itself); an agent that says nothing call by call has the whole turn put on record then. The ledger
//! adds up what is on record (`janus_agents::usage`).

use crate::Sessions;
use crate::*;
use janus_agents::kinds::{AgentKind, Said};
use janus_agents::usage::Tokens;
use janus_kernel::records::RecordsDb;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Tokens by model; those the agent named no model for under an empty name.
type Rows = BTreeMap<String, Tokens>;

/// What is known of one native session's tokens, kept between its turns (`Hub::tokens`).
#[derive(Default)]
pub struct Spent {
    /// The turn under way has tokens on record: what comes next goes on with it.
    opened: bool,
    /// On record since the last prompt came back: what its agent then says of the prompt covers it.
    prompt: Rows,
    /// The session so far as its agent last said, until the prompt comes back.
    said: Option<Rows>,
    /// The session so far as its agent said it before that (`data.reached`), and what went on record
    /// since; read off the log once, when a session is taken up again.
    reached: Option<Rows>,
    since: Rows,
    looked: bool,
}

/// One turn of a session: however it ends, the next one starts anew.
pub(crate) struct TokensTurn<'a, H: Holder + ?Sized> {
    sessions: &'a Sessions,
    h: &'a H,
    ctx: &'a Ctx<'a>,
    kind: AgentKind,
    sid: &'a str,
}

impl<H: Holder + ?Sized> Drop for TokensTurn<'_, H> {
    fn drop(&mut self) {
        // What it said of the session in a turn no prompt came back from (one of its own, one that failed).
        self.sessions.prompt_tokens(self.h, self.kind, self.sid, &Value::Null, self.ctx);
        if let Some(spent) = self.h.hub().tokens.lock().unwrap().get_mut(self.sid) {
            spent.opened = false;
        }
    }
}

impl Sessions {
    pub(crate) fn tokens_turn<'a, H: Holder + ?Sized>(
        &'a self,
        h: &'a H,
        ctx: &'a Ctx<'a>,
        kind: AgentKind,
        sid: &'a str,
    ) -> TokensTurn<'a, H> {
        TokensTurn { sessions: self, h, ctx, kind, sid }
    }

    /// Put on record the tokens notification `method` says session `sid` used, in a turn or between two:
    /// its own, or those of a subagent of its, which come under a session id of their own.
    // @project-doc docs/interfaces/20261213-usage.md#usage_records
    pub(crate) fn tokens_said<H: Holder + ?Sized>(
        &self,
        h: &H,
        kind: AgentKind,
        sid: &str,
        (method, params): (&str, &Value),
        ctx: &Ctx<'_>,
    ) {
        let Some(said) = said(kind, method, params) else { return };
        let own = params["sessionId"] == sid;
        let log = || {
            let read = self.k.db.events_of(&h.hub().id, EventKind::SessionUsage, 0);
            janus_base::config::logged(read, "reading the tokens a session used").unwrap_or_default()
        };
        let data = h.hub().tokens.lock().unwrap().entry(sid.to_owned()).or_default().said(sid, said, own, log);
        if let Some(data) = data {
            self.show(h, (EventKind::SessionUsage, String::new(), data), ctx);
        }
    }

    /// The prompt came back as `res`: put on record what it and the session's total say was used beyond
    /// what is on record already.
    pub(crate) fn prompt_tokens<H: Holder + ?Sized>(
        &self,
        h: &H,
        kind: AgentKind,
        sid: &str,
        res: &Value,
        ctx: &Ctx<'_>,
    ) {
        let (turn, cost) = of_prompt(kind, res);
        let data = h.hub().tokens.lock().unwrap().entry(sid.to_owned()).or_default().prompt_over(sid, &turn, cost);
        if let Some(data) = data {
            self.show(h, (EventKind::SessionUsage, String::new(), data), ctx);
        }
    }
}

impl Spent {
    /// What to put on record for what the agent `said`; `own` unless it is of a subagent's session. `log`
    /// reads the holder's `session.usage` events.
    fn said(&mut self, sid: &str, said: Said, own: bool, log: impl FnOnce() -> Vec<Event>) -> Option<Value> {
        let rows = match said {
            Said::Call(model, tokens) => Rows::from([(model.unwrap_or_default(), tokens)]),
            Said::Turn(tokens) if own => missing(&Rows::from([(String::new(), tokens)]), &self.prompt),
            Said::Session(rows) if own => {
                if !std::mem::replace(&mut self.looked, true) {
                    (self.reached, self.since) = on_record(&log(), sid);
                }
                self.said = Some(rows.into_iter().collect());
                return None;
            }
            Said::Turn(_) | Said::Session(_) => return None,
        };
        self.record(sid, rows)
    }

    /// What to put on record as a prompt comes back, of which the agent says it used `turn`.
    fn prompt_over(&mut self, sid: &str, turn: &Rows, cost: Option<Value>) -> Option<Value> {
        let mut rows = missing(turn, &self.prompt);
        let mut reached = None;
        if let Some(said) = self.said.take() {
            add(&mut self.since, &rows);
            // Nothing to measure it from, or it started again: it is what the next one is measured from.
            if let Some(before) = self.reached.as_ref().filter(|before| total(before) <= total(&said)) {
                add(&mut rows, &missing(&less(&said, before), &self.since));
            }
            reached = Some(written(&said));
            self.reached = Some(said);
        }
        let mut data = self.record(sid, rows);
        self.prompt.clear();
        if let Some(reached) = reached {
            self.since.clear();
            data.get_or_insert_with(|| json!({ "session": sid }))["reached"] = reached;
        }
        if let Some(cost) = cost {
            data.get_or_insert_with(|| json!({ "session": sid }))["turnCost"] = cost;
        }
        data
    }

    /// `rows` of session `sid` as they go on record: the data of a `session.usage`, `None` when there is
    /// nothing in them.
    fn record(&mut self, sid: &str, rows: Rows) -> Option<Value> {
        let rows: Rows = rows.into_iter().filter(|(_, t)| t.total.is_some_and(|n| n > 0)).collect();
        if rows.is_empty() {
            return None;
        }
        add(&mut self.prompt, &rows);
        add(&mut self.since, &rows);
        let mut data = json!({ "session": sid, "models": written(&rows) });
        if std::mem::replace(&mut self.opened, true) {
            data["sameTurn"] = json!(true);
        }
        Some(data)
    }
}

/// What a notification says was used: ACP's `token_usage`, one model call; its `usage_update`, which can
/// carry the session's total; or what the kind says in its own way (`Profile::tokens_said`).
fn said(kind: AgentKind, method: &str, params: &Value) -> Option<Said> {
    if let Some(read) = kind.profile().tokens_said {
        return read(method, params);
    }
    let u = &params["update"];
    match u["sessionUpdate"].as_str().filter(|_| method == "session/update")? {
        "token_usage" => Some(Said::Call(u["model"].as_str().map(str::to_owned), of_acp(&u["usage"])?)),
        "usage_update" => {
            let rows = u["cumulativeUsage"]["models"].as_array()?.iter();
            let rows = rows.filter_map(|r| Some((r["model"].as_str()?.to_owned(), of_acp(&r["usage"])?))).collect();
            Some(Said::Session(rows))
        }
        _ => None,
    }
}

/// ACP's count of model calls, whose input has what was read from and written to the cache in it: Janus
/// counts those apart.
fn of_acp(usage: &Value) -> Option<Tokens> {
    let n = |k: &str| usage[k].as_i64();
    let (read, written) = (n("cachedReadTokens"), n("cachedWriteTokens"));
    let (input, output) = (n("inputTokens")?, n("outputTokens")?);
    Some(Tokens {
        input: Some((input - read.unwrap_or(0) - written.unwrap_or(0)).max(0)),
        output: Some(output),
        cached_read: read,
        cached_write: written,
        thought: n("thoughtTokens"),
        total: n("totalTokens").or(Some(input + output)),
    })
}

/// What the `session/prompt` response says of its prompt: the tokens by model, and its cost when the
/// agent gives one of the turn alone. `_meta.quota.model_usage`, which the Claude Code and Codex runtimes
/// send, also counts subagents and compaction; ACP's `usage` stands where there is none. Grok says it in
/// a place and shape of its own (`Profile::turn_usage`).
fn of_prompt(kind: AgentKind, res: &Value) -> (Rows, Option<Value>) {
    let mut rows = Rows::new();
    if let Some(read) = kind.profile().turn_usage {
        let Some(turn) = read(res) else { return (rows, None) };
        rows.extend(turn.models);
        return (rows, turn.cost);
    }
    for row in res.pointer("/_meta/quota/model_usage").and_then(Value::as_array).into_iter().flatten() {
        if row["token_count"].is_object() {
            let model = row["model"].as_str().unwrap_or_default().to_owned();
            rows.entry(model).or_default().add(&Tokens::of_prompt(&row["token_count"]));
        }
    }
    if rows.is_empty() && res["usage"].is_object() {
        rows.insert(String::new(), Tokens::of_prompt(&res["usage"]));
    }
    (rows, None)
}

fn total(rows: &Rows) -> i64 {
    rows.values().filter_map(|t| t.total).sum()
}

fn add(to: &mut Rows, rows: &Rows) {
    for (model, tokens) in rows {
        to.entry(model.clone()).or_default().add(tokens);
    }
}

fn less(rows: &Rows, other: &Rows) -> Rows {
    let of = |model: &String| other.get(model).copied().unwrap_or_default();
    rows.iter().map(|(model, tokens)| (model.clone(), tokens.less(&of(model)))).collect()
}

/// What of `said`, a sum over many calls, is not on record. An agent may name a model otherwise in its
/// sums than in its calls (Claude Code: as it was asked for, and as the response names it), or name none in
/// its calls (Codex, Grok): what is on record under a name the sum does not have is taken off the sum's
/// largest models first, and where one name of each is left over, they are one model, which goes by the
/// name its calls had.
fn missing(said: &Rows, on_record: &Rows) -> Rows {
    if total(said) <= total(on_record) {
        return Rows::new();
    }
    let mut apart = Tokens::default();
    less(on_record, said).values().for_each(|t| apart.add(t));
    let mut left: Vec<(String, Tokens)> = less(said, on_record).into_iter().collect();
    left.sort_by_key(|(_, t)| std::cmp::Reverse(t.total));
    for (_, tokens) in &mut left {
        let rest = tokens.less(&apart);
        apart = apart.less(tokens);
        *tokens = rest;
    }
    let only = |of: &Rows, other: &Rows| {
        let mut names = of.keys().filter(|m| !other.contains_key(*m));
        names.next().cloned().filter(|_| names.next().is_none())
    };
    if let (Some(summed), Some(called)) = (only(said, on_record), only(on_record, said)) {
        left.iter_mut().filter(|(m, _)| *m == summed).for_each(|(m, _)| m.clone_from(&called));
    }
    left.into_iter().collect()
}

fn written(rows: &Rows) -> Value {
    let row = |(model, tokens): (&String, &Tokens)| {
        let mut row = tokens.write();
        if !model.is_empty() {
            row["model"] = json!(model);
        }
        row
    };
    rows.iter().map(row).collect()
}

/// What `log` has of session `sid`'s total as its agent last said it, and of the tokens since.
fn on_record(log: &[Event], sid: &str) -> (Option<Rows>, Rows) {
    let (mut reached, mut since) = (None, Rows::new());
    let rows = |v: &Value| Tokens::rows(v).into_iter().map(|(m, t)| (m.unwrap_or_default(), t)).collect::<Rows>();
    for d in log.iter().filter_map(|e| e.data.as_ref()).filter(|d| d["session"] == sid) {
        match d["reached"].is_array() {
            true => (reached, since) = (Some(rows(&json!({ "models": d["reached"] }))), Rows::new()),
            false => add(&mut since, &rows(d)),
        }
    }
    (reached, since)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(input: i64, output: i64) -> Tokens {
        Tokens { input: Some(input), output: Some(output), total: Some(input + output), ..Tokens::default() }
    }

    fn rows(of: &[(&str, i64)]) -> Rows {
        of.iter().map(|(m, n)| (m.to_string(), tokens(n - n / 10, n / 10))).collect()
    }

    fn call(model: &str, n: i64) -> Said {
        Said::Call((!model.is_empty()).then(|| model.to_owned()), rows(&[("", n)])[""])
    }

    fn session(of: &[(&str, i64)]) -> Said {
        Said::Session(rows(of).into_iter().collect())
    }

    /// The models and totals of what goes on record, and whether it goes on with the turn.
    fn on(data: &Option<Value>) -> (Vec<(String, i64)>, bool) {
        let Some(d) = data else { return (vec![], false) };
        let rows = Tokens::rows(d).into_iter().map(|(m, t)| (m.unwrap_or_default(), t.total.unwrap())).collect();
        (rows, d["sameTurn"] == true)
    }

    fn row(model: &str, n: i64) -> (String, i64) {
        (model.to_owned(), n)
    }

    /// The stand-in for the log: events as `data` has them, oldest first.
    fn log(data: &[Option<Value>]) -> Vec<Event> {
        let ev = |d: &Value| {
            janus_model::record::log::ev(EventKind::SessionUsage, janus_model::record::Actor::Lead, "").data(d.clone())
        };
        data.iter().flatten().map(|d| ev(d).into_event("r", janus_model::record::LogOwner::Run)).collect()
    }

    #[test]
    fn acp_counts_the_cache_in_its_input() {
        let update = json!({ "sessionId": "s", "update": { "sessionUpdate": "token_usage", "model": "opus", "usage": {
            "inputTokens": 5400, "outputTokens": 100, "totalTokens": 5500, "cachedReadTokens": 5000, "cachedWriteTokens": 300, "thoughtTokens": 40 } } });
        let Some(Said::Call(model, t)) = said(AgentKind::Claude, "session/update", &update) else { panic!() };
        assert_eq!((model.as_deref(), t.input, t.total), (Some("opus"), Some(100), Some(5500)));
        assert_eq!((t.cached_read, t.cached_write, t.thought), (Some(5000), Some(300), Some(40)));
        let context = json!({ "update": { "sessionUpdate": "usage_update", "used": 9, "size": 10 } });
        assert!(said(AgentKind::Claude, "session/update", &context).is_none(), "context is no consumption");
    }

    /// Grok tells each model call apart from ACP, its input without the cache; the turn's sum is with it.
    #[test]
    fn groks_calls_add_up_to_its_turn() {
        let call = |input: i64, output: i64, read: i64| {
            json!({ "sessionId": "s", "update": { "sessionUpdate": "response_completed", "usage": { "input_tokens": input,
                "output_tokens": output, "cache_read_input_tokens": read, "cache_creation_input_tokens": 0, "reasoning_tokens": 5 } } })
        };
        let mut spent = Spent::default();
        for c in [call(14319, 124, 2176), call(5470, 372, 16384), call(811, 45, 21760)] {
            let s = said(AgentKind::Grok, "_x.ai/session_notification", &c).unwrap();
            spent.said("s", s, true, Vec::new).unwrap();
        }
        let turn = json!({ "inputTokens": 60920, "outputTokens": 541, "totalTokens": 61461, "cachedReadTokens": 40320, "cacheCreationTokens": 0, "reasoningTokens": 15 });
        let res = json!({ "_meta": { "modelId": "grok-4.7", "usage": { "inputTokens": 60920, "outputTokens": 541, "totalTokens": 61461,
            "cachedReadTokens": 40320, "modelUsage": { "grok-4.7-build": turn }, "costUsdTicks": 10_000_000_000i64 } } });
        let (turn, cost) = of_prompt(AgentKind::Grok, &res);
        assert_eq!(total(&turn), total(&spent.prompt));
        let over = spent.prompt_over("s", &turn, cost).unwrap();
        assert_eq!(over, json!({ "session": "s", "turnCost": { "amount": 1.0, "currency": "USD" } }), "its cost alone");
    }

    /// Antigravity tells the turn so far: each time what it did not say before.
    #[test]
    fn a_running_total_of_the_turn_counts_what_it_rose_by() {
        let so_far = |input: i64, output: i64| {
            let usage = json!({ "inputTokens": input, "outputTokens": output, "totalTokens": input + output });
            let u = json!({ "sessionUpdate": "usage_update", "used": 1, "_meta": { "antigravity": { "turnUsage": usage } } });
            said(AgentKind::Antigravity, "session/update", &json!({ "sessionId": "s", "update": u })).unwrap()
        };
        let mut spent = Spent::default();
        assert_eq!(on(&spent.said("s", so_far(100, 10), true, Vec::new)), (vec![row("", 110)], false));
        assert_eq!(on(&spent.said("s", so_far(300, 30), true, Vec::new)), (vec![row("", 220)], true));
        assert!(spent.said("s", so_far(300, 30), true, Vec::new).is_none());
        let (turn, _) = of_prompt(
            AgentKind::Antigravity,
            &json!({ "usage": { "inputTokens": 300, "outputTokens": 40, "totalTokens": 340 } }),
        );
        assert_eq!(on(&spent.prompt_over("s", &turn, None)), (vec![row("", 10)], true));
        // The next prompt starts from nothing.
        assert_eq!(on(&spent.said("s", so_far(50, 5), true, Vec::new)).0, [row("", 55)]);
    }

    /// An agent that says nothing call by call has its whole turn on record as it ends.
    #[test]
    fn a_turn_said_only_as_it_ends_counts_whole() {
        let mut spent = Spent::default();
        let res = json!({ "usage": null, "_meta": { "quota": { "model_usage": [
            { "model": "a", "token_count": { "totalTokens": 30, "inputTokens": 20, "outputTokens": 10 } },
            { "model": "b", "token_count": { "totalTokens": 5, "inputTokens": 5, "outputTokens": 0 } } ] } } });
        let (turn, _) = of_prompt(AgentKind::Opencode, &res);
        assert_eq!(on(&spent.prompt_over("s", &turn, None)), (vec![row("a", 30), row("b", 5)], false));
        assert!(spent.prompt_over("s", &of_prompt(AgentKind::Opencode, &json!({ "usage": null })).0, None).is_none());
    }

    /// Claude Code's sums have the compaction and the small calls it did not tell one by one, and call the
    /// model as it was asked for.
    #[test]
    fn what_the_sums_have_beyond_the_calls_is_added_once() {
        let mut spent = Spent::default();
        let mut all = vec![
            spent.said("s", call("model-a", 1000), true, Vec::new),
            spent.said("s", call("model-a", 200), false, Vec::new),
            spent.said("s", session(&[("auto/model-a", 1500)]), true, Vec::new),
        ];
        assert_eq!((on(&all[0]).1, on(&all[1]).1), (false, true), "a subagent's call is the session's");
        let over = spent.prompt_over("s", &rows(&[("auto/model-a", 1500)]), None);
        assert_eq!(on(&over), (vec![row("model-a", 300)], true));
        assert_eq!(over.as_ref().unwrap()["reached"][0]["totalTokens"], 1500);
        all.push(over);
        spent.opened = false;

        // The turn's sum misses a compaction that the session's has.
        all.push(spent.said("s", call("model-a", 100), true, Vec::new));
        spent.said("s", session(&[("auto/model-a", 2300)]), true, Vec::new);
        let over = spent.prompt_over("s", &rows(&[("auto/model-a", 150)]), None);
        assert_eq!(on(&over), (vec![row("model-a", 700)], true), "50 of the turn's and 650 of the session's");
        all.push(over);

        // Taken up again after Janus started anew, with a turn that broke off in between.
        let mut again = Spent::default();
        all.push(again.said("s", call("model-a", 40), true, Vec::new));
        let read = log(&all);
        again.said("s", session(&[("auto/model-a", 2600)]), true, || read);
        let over = again.prompt_over("s", &rows(&[("auto/model-a", 40)]), None);
        assert_eq!(on(&over).0, [row("model-a", 260)], "2600 less the 2300 reached and the 40 since");
        all.push(over);
        let sum: i64 = all.iter().flat_map(|d| on(d).0).map(|(_, n)| n).sum();
        assert_eq!(sum, 2600, "what is on record is what the agent says the session used");
    }

    /// A session total with nothing before it to measure from, or one that started again, adds nothing.
    #[test]
    fn a_total_that_starts_again_adds_nothing() {
        let mut spent = Spent::default();
        spent.said("s", session(&[("a", 9000)]), true, Vec::new);
        assert!(on(&spent.prompt_over("s", &Rows::new(), None)).0.is_empty());
        spent.said("s", session(&[("a", 100)]), true, Vec::new);
        let over = spent.prompt_over("s", &Rows::new(), None);
        assert!(on(&over).0.is_empty() && over.unwrap()["reached"][0]["totalTokens"] == 100);
        spent.said("s", session(&[("a", 700)]), false, Vec::new);
        assert!(spent.prompt_over("s", &Rows::new(), None).is_none(), "a subagent's total is not the session's");
    }

    #[test]
    fn models_named_apart_are_matched() {
        let on_record = rows(&[("", 1000)]);
        assert_eq!(total(&missing(&rows(&[("gpt", 1000)]), &on_record)), 0, "Codex names none in its calls");
        let more = missing(&rows(&[("big", 1200), ("small", 100)]), &on_record);
        assert_eq!((more["big"].total, more["small"].total), (Some(200), Some(100)));
        let more = missing(&rows(&[("gpt", 1100)]), &on_record);
        assert_eq!(more[""].total, Some(100), "one of each is the same model");
    }
}
