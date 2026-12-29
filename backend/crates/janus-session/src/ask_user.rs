//! A holder's questions for the person, the lead's and a Loop's alike: handing one over
//! (`ask_user`) and withdrawing the ones the person answered in the conversation
//! (`settle_questions`).

use crate::{Ask, Holder, Owner, Sessions};
use janus_base::text::clip;
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use janus_model::session::first_asked::FirstAsked;
use janus_model::session::withdrawal::Withdrawal;
use serde_json::{Value, json};

impl Sessions {
    /// The lead's (or a Loop's) question for the person (`ask_user`): checked, put on record and
    /// left pending for the person's answer, which nobody awaits here. The question of a run a chat
    /// dispatched goes to that chat first (`first`): the record says so from the start, so it never
    /// shows in the person's inbox before. Its key.
    pub fn escalate<H: Holder + ?Sized>(
        &self,
        run: &H,
        args: &Value,
        first: Option<&FirstAsked>,
    ) -> std::result::Result<String, String> {
        let question = args["question"].as_str().unwrap_or("").trim();
        let why = args["why"].as_str().unwrap_or("").trim();
        if question.is_empty() || why.is_empty() {
            return Err(tr!(run.hub().lang, "question 和 why 都不能为空", "question and why cannot be empty"));
        }
        let options: Vec<String> = args["options"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let recommend = args["recommend"].as_str().unwrap_or("");
        let key = janus_base::util::new_id("q-lead-");
        // Nobody awaits the answer here: it reaches the lead through `wait`.
        self.add_pending(run, &key, Owner { session: SessionKey::Lead, attempt: 0 }, Ask::Question)
            .map_err(|e| format!("{e:#}"))?;
        let mut data = json!({
            "key": key, "question": question, "options": options, "recommend": recommend, "reason": why, "from": Actor::Lead
        });
        let asks = clip(question, 60);
        let said = match first {
            Some(first) => format!("负责人先问 {}：{asks}", first.name),
            None => format!("负责人请你决定：{asks}"),
        };
        if let Some(first) = first {
            data["firstAsked"] = json!(first);
        }
        self.emit(run, ev(EventKind::QuestionEscalated, Actor::Lead, said).to(Actor::User).data(data));
        Ok(key)
    }

    /// The lead's (or a Loop's) `settle_questions`: the person answered these questions it handed
    /// them (`keys`) in its conversation, so they leave the inbox (`Withdrawal::Replied`). Only its
    /// own questions still open are withdrawn (`Pending::outlives_session`); a key that names none
    /// (answered meanwhile, already withdrawn, or someone else's request) is left as it is and said
    /// so.
    pub fn settle_questions<H: Holder + ?Sized>(&self, run: &H, args: &Value) -> std::result::Result<String, String> {
        let lang = run.hub().lang;
        let mut keys = strings(&args["keys"]);
        let mut seen = std::collections::HashSet::new();
        keys.retain(|k| seen.insert(k.clone()));
        if keys.is_empty() {
            return Err(tr!(
                lang,
                "keys 要列出撤回的问题的 key",
                "keys must list the keys of the questions to withdraw"
            ));
        }
        let (settled, not_open): (Vec<String>, Vec<String>) = {
            let mut st = run.hub().st.lock().unwrap();
            let open = |k: &String| st.pending.get(k).is_some_and(|p| p.outlives_session());
            let (settled, not_open): (Vec<String>, Vec<String>) = keys.into_iter().partition(open);
            st.pending.retain(|k, _| !settled.contains(k));
            (settled, not_open)
        };
        for key in &settled {
            self.emit(run, Withdrawal::Replied.event(key));
        }
        let sep = lang.list_sep();
        let not_open = (!not_open.is_empty()).then(|| {
            let keys = not_open.join(sep);
            tr!(
                lang,
                "这些 key 不是你交给用户、还在等回答的问题，没有撤回：{keys}",
                "These keys are not questions you handed the user that still wait for an answer, so nothing was withdrawn for them: {keys}"
            )
        });
        match (settled.is_empty(), not_open) {
            (true, not_open) => Err(not_open.unwrap_or_default()),
            (false, None) => Ok(tr!(lang, "已撤回：{}。", "Withdrawn: {}.", settled.join(sep))),
            (false, Some(not_open)) => {
                Ok(tr!(lang, "已撤回：{}。{not_open}", "Withdrawn: {}. {not_open}", settled.join(sep)))
            }
        }
    }
}

/// The keys `settle_questions` names, trimmed, without the empty ones.
fn strings(v: &Value) -> Vec<String> {
    let keys = v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::trim));
    keys.filter(|s| !s.is_empty()).map(str::to_owned).collect()
}
