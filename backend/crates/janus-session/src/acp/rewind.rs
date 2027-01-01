//! Where an agent can take its session back to, and asking it to (`kinds::Rewind`): what it said of
//! its prompts as they went by (`Prompts`), and the requests each way of doing it takes.

use crate::acp::client::{AcpConn, Exchange};
use anyhow::{Context, Result, anyhow, bail};
use janus_agents::kinds::Rewind;
use janus_base::config::utc;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::{Instant, sleep};

/// How long an agent is asked again: right after a stopped turn it may still be putting that turn away
/// (Claude Code knows nothing of it for about a third of a second).
const SETTLES_WITHIN: Duration = Duration::from_secs(3);
const ASKED_EVERY: Duration = Duration::from_millis(150);
/// How long it may take to answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(20);

/// The prompts of a connection's session, as they go out and as the agent repeats them when it loads
/// the session: where each can be taken back to is said only then.
#[derive(Default)]
pub(crate) struct Prompts(Mutex<Heard>);

#[derive(Default)]
struct Heard {
    /// The agent gives a cursor for each prompt (`sessionRewind`).
    cursors: bool,
    /// The session the prompts are of.
    session: String,
    newest: Option<Prompt>,
    /// The agent's last message since the newest prompt.
    said: Option<String>,
    /// The session is being loaded: what it repeats is not sent now.
    loading: bool,
    /// The update before was a piece of the newest prompt, repeated.
    repeating: bool,
}

/// The newest prompt of a session.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Prompt {
    pub text: String,
    /// The agent repeated it; otherwise Janus sent it on this connection.
    pub repeated: bool,
    /// The cursor the agent gave for before it.
    cursor: Option<String>,
    /// The agent's last message of the turn before it.
    after: Option<String>,
}

impl Prompts {
    /// What the agent answered `initialize` with.
    pub(crate) fn declared(&self, init: &Value) {
        let air = &init["_meta"]["jetbrains"]["air"]["capabilities"];
        self.0.lock().unwrap().cursors = air.as_array().is_some_and(|c| c.iter().any(|c| c == "sessionRewind"));
    }

    /// A request that goes out to the agent now.
    pub(crate) fn sent(&self, method: &str, params: &Value) {
        let mut h = self.0.lock().unwrap();
        match method {
            "session/new" | "session/load" => {
                let session = params["sessionId"].as_str().unwrap_or_default().to_string();
                *h = Heard { cursors: h.cursors, loading: method == "session/load", session, ..Heard::default() };
            }
            "session/prompt" => {
                h.session = params["sessionId"].as_str().unwrap_or_default().to_string();
                h.loading = false;
                h.begin(words(params["prompt"].as_array().into_iter().flatten().next()), false);
            }
            _ => {}
        }
    }

    /// An update (`session/update`) the agent sent.
    pub(crate) fn heard(&self, params: &Value) {
        let u = &params["update"];
        let mut h = self.0.lock().unwrap();
        if params["sessionId"] != h.session.as_str() {
            return;
        }
        let repeating = std::mem::take(&mut h.repeating);
        match u["sessionUpdate"].as_str() {
            Some("user_message_chunk") if h.loading => {
                match h.newest.as_mut().filter(|_| repeating) {
                    Some(prompt) => prompt.text.push_str(&words(Some(&u["content"]))),
                    None => h.begin(words(Some(&u["content"])), true),
                }
                h.repeating = true;
            }
            Some("agent_message_chunk") => {
                if let Some(id) = u["messageId"].as_str() {
                    h.said = Some(id.to_string());
                }
            }
            Some("cursor_update") if u["capabilities"]["rewind"].is_object() => {
                if let (Some(prompt), Some(id)) = (&mut h.newest, u["cursorId"].as_str()) {
                    prompt.cursor.get_or_insert_with(|| id.to_string());
                }
            }
            _ => {}
        }
    }

    /// The newest prompt, where the agent said enough of it to be taken back `way`.
    pub(crate) fn newest(&self, way: Rewind) -> Option<Prompt> {
        self.0.lock().unwrap().newest.clone().filter(|p| match way {
            Rewind::Cursor => p.cursor.is_some(),
            Rewind::Fork => p.after.is_some(),
            Rewind::Points => true,
        })
    }

    /// The session is back to before its newest prompt.
    fn taken_back(&self) {
        let mut h = self.0.lock().unwrap();
        h.said = h.newest.take().and_then(|p| p.after);
    }
}

impl Heard {
    fn begin(&mut self, text: String, repeated: bool) {
        self.newest = Some(Prompt { text, repeated, cursor: None, after: self.said.take() });
    }
}

fn words(block: Option<&Value>) -> String {
    block.and_then(|b| b["text"].as_str()).unwrap_or_default().to_string()
}

/// What an answer says of the request.
enum Said {
    Done,
    /// Not as things are; asked again, it may.
    NotYet(String),
    Refused(String),
}

impl AcpConn {
    /// How its session is taken back to before a prompt, when the agent it is can.
    pub(crate) fn rewinds(&self) -> Option<Rewind> {
        self.kind.profile().rewind.filter(|way| match way {
            Rewind::Cursor => self.prompts.0.lock().unwrap().cursors,
            Rewind::Points => true,
            Rewind::Fork => self.capabilities["sessionCapabilities"]["fork"].is_object(),
        })
    }

    /// Ask until the agent did it, or said that it will not.
    async fn insist(&self, method: &str, params: Value, said: impl Fn(&Value) -> Said) -> Result<Value> {
        let give_up = Instant::now() + SETTLES_WITHIN;
        loop {
            let why = match self.exchange(method, params.clone(), Some(ANSWER_WITHIN)).await {
                Exchange::Answered(r) => match said(&r) {
                    Said::Done => return Ok(r),
                    Said::NotYet(why) => anyhow!("{method}: {why}"),
                    Said::Refused(why) => bail!("{method}: {why}"),
                },
                Exchange::Failed(err) => err,
                Exchange::Unknown(err) => return Err(err),
            };
            if Instant::now() >= give_up {
                return Err(why);
            }
            sleep(ASKED_EVERY).await;
        }
    }

    /// Take session `sid` back to before `prompt`, by the cursor the agent gave for it.
    pub(crate) async fn rewind_to_cursor(&self, sid: &str, prompt: &Prompt) -> Result<()> {
        let params = json!({ "sessionId": sid, "cursorId": prompt.cursor });
        self.insist("_session/rewind", params, |r| match (r["rewound"] == true, r["reason"].as_str()) {
            (true, _) => Said::Done,
            (false, Some(why)) if why != "busy" => Said::Refused(why.into()),
            (false, why) => Said::NotYet(why.unwrap_or("no reason given").into()),
        })
        .await?;
        self.prompts.taken_back();
        Ok(())
    }

    /// Take session `sid` back to before its newest prompt, which says `text` and went out at `at` (ms): the
    /// last of the points the agent lists, when it is that prompt's. A prompt stopped at once may have none,
    /// and the last one is then of a turn that stays.
    pub(crate) async fn rewind_to_point(&self, sid: &str, text: &str, at: i64) -> Result<()> {
        let listed = self.exchange("_x.ai/rewind/points", json!({ "sessionId": sid }), Some(ANSWER_WITHIN)).await;
        let listed = match listed {
            Exchange::Answered(r) => r,
            Exchange::Failed(err) | Exchange::Unknown(err) => return Err(err),
        };
        let point = listed["rewind_points"].as_array().and_then(|p| p.last()).context("no rewind point")?;
        if !is_of(point, text, at) {
            bail!("the last rewind point is of another prompt");
        }
        // Without `force` it only says what it would do. Either way it leaves the files as they are (Grok 1.0.122).
        let params = json!({ "sessionId": sid, "targetPromptIndex": point["prompt_index"], "force": true });
        self.insist("_x.ai/rewind/execute", params, |r| match r["success"] == true {
            true => Said::Done,
            false => Said::NotYet(r["error"].as_str().unwrap_or("no reason given").into()),
        })
        .await?;
        self.prompts.taken_back();
        Ok(())
    }

    /// Fork the session `params` names, as it opens it, after the turn before `prompt`: the new session.
    pub(crate) async fn fork_before(&self, mut params: Value, prompt: &Prompt) -> Result<Value> {
        params["_meta"]["jetbrains"]["air"]["fork"] = json!({ "messageId": prompt.after });
        let new = self
            .insist("session/fork", params, |r| match r["sessionId"].as_str() {
                Some(id) if !id.is_empty() => Said::Done,
                _ => Said::Refused("no sessionId".into()),
            })
            .await?;
        self.prompts.taken_back();
        Ok(new)
    }

    /// Let go of session `sid`, which nothing goes into any more.
    pub(crate) async fn close_old(&self, sid: &str) {
        if self.capabilities["sessionCapabilities"]["close"].is_object() {
            let _ = self.exchange("session/close", json!({ "sessionId": sid }), Some(ANSWER_WITHIN)).await;
        }
    }
}

/// Whether rewind point `point` is of the prompt that says `text` and went out at `at` (ms).
fn is_of(point: &Value, text: &str, at: i64) -> bool {
    let squeezed = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let preview = squeezed(point["prompt_preview"].as_str().unwrap_or_default());
    let preview = preview.trim_end_matches(['.', '…', ' ']);
    // To the second, both in UTC.
    let since = utc(at);
    let made = point["created_at"].as_str().unwrap_or_default();
    squeezed(text).starts_with(preview) && made.get(..19).is_some_and(|made| made >= &since[..19])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(session: &str, update: Value) -> Value {
        json!({ "sessionId": session, "update": update })
    }

    fn sent(p: &Prompts, text: &str) {
        p.sent("session/prompt", &json!({ "sessionId": "s", "prompt": [{ "type": "text", "text": text }] }));
    }

    fn said(p: &Prompts, id: &str) {
        p.heard(&update("s", json!({ "sessionUpdate": "agent_message_chunk", "messageId": id })));
    }

    fn cursor(p: &Prompts, id: &str, rewind: bool) {
        let can = if rewind { json!({ "fork": {}, "rewind": {} }) } else { json!({ "fork": {} }) };
        p.heard(&update("s", json!({ "sessionUpdate": "cursor_update", "cursorId": id, "capabilities": can })));
    }

    /// The cursor of a prompt is the first one since it that takes the session back; the one after its
    /// turn only forks, and a message put into the turn has one of its own.
    #[test]
    fn a_prompt_goes_back_to_its_own_cursor() {
        let p = Prompts::default();
        p.sent("session/new", &json!({}));
        sent(&p, "one");
        cursor(&p, "after:1", false);
        assert_eq!(p.newest(Rewind::Cursor), None, "the first prompt has none");
        sent(&p, "two");
        cursor(&p, "before:2", true);
        cursor(&p, "before:steered", true);
        cursor(&p, "after:2", false);
        assert_eq!(p.newest(Rewind::Cursor).unwrap().cursor.as_deref(), Some("before:2"));
        p.taken_back();
        assert_eq!(p.newest(Rewind::Cursor), None, "used once");
        sent(&p, "three");
        assert_eq!(p.newest(Rewind::Cursor), None, "not the one of a prompt before it");
    }

    /// A fork goes on after the turn right before the prompt: with no message of that turn, going back
    /// further would take more out than the person took back.
    #[test]
    fn a_fork_never_reaches_past_the_turn_before() {
        let p = Prompts::default();
        sent(&p, "one");
        said(&p, "step-1");
        said(&p, "step-2");
        sent(&p, "stopped before it said anything");
        sent(&p, "three");
        assert_eq!(p.newest(Rewind::Fork), None);
        said(&p, "step-5");
        sent(&p, "four");
        assert_eq!(p.newest(Rewind::Fork).unwrap().after.as_deref(), Some("step-5"));
        p.taken_back();
        sent(&p, "four again");
        assert_eq!(p.newest(Rewind::Fork).unwrap().after.as_deref(), Some("step-5"), "the fork ends with that turn");
    }

    /// A loaded session repeats its prompts, in pieces, each before its cursor. What another session says
    /// is not of this one.
    #[test]
    fn a_loaded_session_says_where_its_last_prompt_goes_back_to() {
        let p = Prompts::default();
        sent(&p, "of before");
        p.sent("session/load", &json!({ "sessionId": "s" }));
        let piece = |t: &str| update("s", json!({ "sessionUpdate": "user_message_chunk", "content": { "text": t } }));
        p.heard(&piece("one"));
        said(&p, "step-1");
        p.heard(&piece("two, "));
        p.heard(&piece("in pieces"));
        cursor(&p, "before:2", true);
        p.heard(&update("other", json!({ "sessionUpdate": "agent_message_chunk", "messageId": "step-9" })));
        let newest = p.newest(Rewind::Cursor).unwrap();
        assert_eq!((newest.text.as_str(), newest.repeated), ("two, in pieces", true));
        assert_eq!(newest.after.as_deref(), Some("step-1"));
        sent(&p, "three");
        p.heard(&piece("an echo of what was sent"));
        assert!(!p.newest(Rewind::Points).unwrap().repeated);
    }

    #[test]
    fn a_point_is_of_the_prompt_it_shows() {
        let at = 1_798_761_600_500; // 2027-01-01T00:00:00.5Z
        let point = |made: &str, preview: &str| json!({ "created_at": made, "prompt_preview": preview });
        assert!(is_of(&point("2027-01-01T00:00:00.512Z", "改成 B"), "改成  B\n再跑一遍", at));
        assert!(is_of(&point("2027-01-01T00:00:03.1+00:00", "改成 B 再..."), "改成 B\n再跑一遍", at));
        assert!(!is_of(&point("2026-12-31T23:59:59.9Z", "改成 B"), "改成 B", at), "the same words, said before");
        assert!(!is_of(&point("2027-01-01T00:00:01Z", "改成 C"), "改成 B", at));
        assert!(!is_of(&json!({}), "改成 B", at));
    }
}
