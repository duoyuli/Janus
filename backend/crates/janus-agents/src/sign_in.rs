//! An Agent whose sign-in was refused while it worked: its credentials are still where they were,
//! so nothing else would say so. Janus remembers it on the Agent until it answers again, passes a
//! check or is signed in anew, as it does an account out of quota (`quota`).

use crate::{Agent, AgentCheck, AgentPhase, AgentView, Agents, quota};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::problem::agent::{Who, failed, sign_in_refused, signed_out};
use janus_base::problem::{Logs, Problem};
use janus_base::util::now_ms;

impl Agents {
    /// A session on Agent `id` broke off with `error`: when that is its sign-in refused, the Agent
    /// is known to be signed out from now on.
    pub fn broke_off(&self, id: &str, error: &str) {
        if id.is_empty() || !signed_out(error) {
            return;
        }
        let kept = self.change(id, |a| {
            let first = a.signed_out_at.is_none();
            a.signed_out_at.get_or_insert_with(now_ms);
            first
        });
        janus_base::config::logged(kept, "keeping that an Agent's sign-in was refused");
    }
}

/// The card's pill of an Agent that passed its check, whose sign-in was refused since.
pub fn pill(l: Lang) -> Pill {
    Pill { text: l.pick("登录失效", "Sign-in expired").into(), tone: Tone::Amber }
}

impl Agent {
    /// The card's pill in `phase`: a sign-in refused or a quota used up since its check passed, else
    /// the phase's.
    pub fn pill(&self, phase: AgentPhase, l: Lang) -> Pill {
        match phase {
            AgentPhase::Ok if self.signed_out_at.is_some() => pill(l),
            AgentPhase::Ok if self.out_of_quota_at.is_some() => quota::pill(l),
            _ => phase.pill(l),
        }
    }

    /// What keeps it from working and what to do, as its card says it in `phase`: its check failed,
    /// or its sign-in was refused since. None while neither is so.
    pub fn problem(&self, phase: AgentPhase, l: Lang) -> Option<Problem> {
        let who = Who { name: &self.name, agent: Some(&self.id) };
        match (phase, self.check_state()) {
            (AgentPhase::Ok, _) if self.signed_out_at.is_some() => Some(refused(who, l)),
            (_, AgentCheck::Error { error, log }) => Some(check_failed(&error, &log, who, l)),
            _ => None,
        }
    }
}

/// The logs that go with a problem of `who`.
fn logs(who: Who) -> Logs {
    Logs::Agent { id: who.agent.unwrap_or_default().to_string() }
}

/// The sign-in of `who` was refused while it worked.
pub fn refused(who: Who, l: Lang) -> Problem {
    sign_in_refused(who, l).logs(logs(who))
}

/// What a check of `who` that failed on `error`, its log ending in `log`, means and what to do.
pub fn check_failed(error: &str, log: &str, who: Who, l: Lang) -> Problem {
    // The step that failed comes first (`凭据：401`), and a status is read where the error starts.
    let said = error.split_once('：').map_or(error, |(_, said)| said);
    let known = failed(said, who, l).or_else(|| failed(error, who, l));
    let p = known.unwrap_or_else(|| Problem::failure(error, l)).detail(error).logs(logs(who));
    if log.is_empty() {
        return p;
    }
    let detail = format!("{}\n\n{log}", p.detail);
    p.detail(&detail)
}

impl AgentView {
    pub fn pill(&self, l: Lang) -> Pill {
        self.agent.pill(self.phase, l)
    }

    pub fn problem(&self, l: Lang) -> Option<Problem> {
        self.agent.problem(self.phase, l)
    }

    /// Whether work can be given to it: its check passed and its sign-in was not refused since.
    pub fn ready(&self) -> bool {
        self.phase == AgentPhase::Ok && self.agent.signed_out_at.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{agents, test_agent};
    use janus_base::testkit::scratch;
    use janus_store::ConfigKind;
    use serde_json::json;

    /// Only a refused sign-in is kept, once, until the Agent answers a turn begun after it.
    #[test]
    fn a_refused_sign_in_is_known_until_it_answers() {
        let app = agents(&scratch::dir("signed-out"));
        app.k.db.put_config(ConfigKind::Agent, "x", &test_agent("x", "codex", json!({})), 1).unwrap();
        let at = || app.agent("x").unwrap().signed_out_at;
        app.broke_off("x", "connection reset by peer");
        app.broke_off("x", "You've hit your weekly limit");
        assert_eq!(at(), None);
        app.broke_off("x", "API Error: 401 authentication_error");
        let first = at().expect("kept");
        app.broke_off("x", "401 unauthorized");
        assert_eq!(at(), Some(first), "since when it was first refused");
        let a = app.agent("x").unwrap();
        assert_eq!(a.pill(AgentPhase::Ok, Lang::Zh).text, "登录失效");
        let p = a.problem(AgentPhase::Ok, Lang::Zh).unwrap();
        assert!(p.title.contains("没有登录") && p.fix.contains("设置 › Agent"), "{p:?}");
        app.answered("x", first - 1).unwrap();
        assert!(at().is_some(), "a turn begun before says nothing of now");
        app.answered("x", first + 1).unwrap();
        assert_eq!(at(), None);
        assert!(app.agent("x").unwrap().problem(AgentPhase::Ok, Lang::Zh).is_none());
    }

    /// Signing in anew settles it; a sign-in cancelled does not.
    #[test]
    fn signing_in_settles_it() {
        let mut a: Agent = serde_json::from_value(test_agent("x", "codex", json!({ "signedOutAt": 5 }))).unwrap();
        a.login_over(crate::LoginState::Cancelled, None);
        assert_eq!(a.signed_out_at, Some(5));
        a.login_over(crate::LoginState::Done, None);
        assert_eq!(a.signed_out_at, None);
    }
}
