//! An Agent whose account ran out of quota: Janus remembers it on the Agent until it answers again
//! or the person says it is back, and says which Agents its members can run on meanwhile. Who
//! stops and who goes on is each record's (`janus_session::quota`).

pub mod account;
pub mod view;

use crate::{Agent, AgentPhase, Agents, logged_in};
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::Kernel;
use janus_model::pending::QuotaChoice;
use serde_json::Value;

/// What the members moving off an Agent ask of the one they move to.
#[derive(Clone, Debug, Default)]
pub struct Needs {
    /// One of them leads: only an Agent that can lead a goal will do.
    pub lead: bool,
    /// One of them is in a chat in its plan mode: another Agent without one would start changing things.
    pub plan: bool,
    /// The models they picked, for saying which of them the other Agent does not offer.
    pub models: Vec<String>,
}

/// The Agents that can take the members of `out` over, another account of its kind first: checked
/// and signed in, not out of quota themselves, able to lead when one of the members does.
pub fn choices(k: &Kernel, out: &str, needs: &Needs, l: Lang) -> Result<Vec<QuotaChoice>> {
    let agents = k.db.list::<Agent>()?;
    let kind = agents.iter().find(|a| a.id == out).map(|a| a.kind);
    let fits = |a: &&Agent| {
        a.id != out
            && a.out_of_quota_at.is_none()
            && a.phase(logged_in(k, a) == Some(true)) == AgentPhase::Ok
            && (!needs.lead || a.kind.profile().can_lead())
            && (!needs.plan || crate::plan_mode::has_plan_mode(a))
    };
    let mut found: Vec<QuotaChoice> = agents
        .iter()
        .filter(fits)
        .map(|a| {
            let same_kind = kind == Some(a.kind);
            QuotaChoice {
                agent: a.id.clone(),
                name: a.name.clone(),
                same_kind,
                line: if same_kind { same_kind_line(a, needs, l) } else { other_kind_line(l) },
                go_on: tr!(l, "换成 {} 接着做", "Switch to {} and Go On", a.name),
            }
        })
        .collect();
    found.sort_by_key(|c| !c.same_kind);
    Ok(found)
}

/// Which of `choices` to suggest for `out`: its stand-in, else the first; empty when there is none.
pub fn suggested(k: &Kernel, out: &str, choices: &[QuotaChoice]) -> Result<String> {
    let set = k.db.get::<Agent>(out)?.map(|a| a.stand_in).unwrap_or_default();
    let of = choices.iter().find(|c| c.agent == set).or(choices.first());
    Ok(of.map(|c| c.agent.clone()).unwrap_or_default())
}

fn same_kind_line(a: &Agent, needs: &Needs, l: Lang) -> String {
    let kind = a.kind.profile().catalog.name;
    let missing: Vec<&str> = needs.models.iter().map(String::as_str).filter(|m| !a.offers_model(m)).collect();
    if missing.is_empty() {
        return tr!(
            l,
            "同样是 {kind}，只是换个账号，模型和设置都不变。尽量接着原来的会话；接不上就新开一个，带上任务和已有改动。",
            "Also {kind}, just another account; the model and settings stay. It picks up the same session if it can, or opens a new one with the task and the changes so far."
        );
    }
    let models = missing.join(l.pick("、", ", "));
    tr!(
        l,
        "同样是 {kind}，只是换个账号；它没有 {models}，改用它的默认模型。尽量接着原来的会话；接不上就新开一个，带上任务和已有改动。",
        "Also {kind}, just another account; it has no {models}, so its default model is used. It picks up the same session if it can, or opens a new one with the task and the changes so far."
    )
}

fn other_kind_line(l: Lang) -> String {
    l.pick(
        "人和指令不变，只换背后的模型；模型、强度和权限用它的默认值。新会话会带上任务和已有改动。",
        "The people and their instructions stay, only the model behind them changes; model, effort and permissions are its defaults. A new session gets the task and the changes so far.",
    )
    .into()
}

/// The card's pill of an Agent that passed its check but is out of quota.
pub fn pill(l: Lang) -> Pill {
    Pill { text: l.pick("额度用完了", "Out of quota").into(), tone: Tone::Amber }
}

impl Agent {
    /// Whether it offers `model`: an empty one is its default, and before its first passing check
    /// what it offers is not known, so the session's opening decides.
    pub fn offers_model(&self, model: &str) -> bool {
        let options = self.options.as_ref().map_or(&Value::Null, |o| &o["model"]["options"]);
        model.is_empty() || options.as_array().is_none_or(|o| o.iter().any(|x| x["value"] == model))
    }
}

impl Agents {
    /// Agent `id` was found out of quota now, unless it already was.
    pub fn ran_out(&self, id: &str) -> Result<()> {
        self.change(id, |a| {
            let first = a.out_of_quota_at.is_none();
            a.out_of_quota_at.get_or_insert_with(now_ms);
            first
        })
    }

    /// Agent `id` has quota again: the person said so.
    pub fn quota_back(&self, id: &str) -> Result<()> {
        self.drop_refusal(id, i64::MAX)?;
        self.change(id, |a| a.out_of_quota_at.take().is_some())
    }

    /// A turn of Agent `id` that began at `started` came to its end with a reply: it has quota
    /// again, and its sign-in is good. One that began before it was found out says nothing of now.
    pub fn answered(&self, id: &str, started: i64) -> Result<()> {
        // Read first: every turn of every session ends here, and nearly none has anything to say.
        self.drop_refusal(id, started)?;
        let Some(a) = self.k.db.get::<Agent>(id)? else { return Ok(()) };
        let before = |at: Option<i64>| at.is_some_and(|at| at < started);
        if before(a.signed_out_at) {
            self.change(id, |a| before(a.signed_out_at) && a.signed_out_at.take().is_some())?;
        }
        if before(a.out_of_quota_at) { self.quota_back(id) } else { Ok(()) }
    }

    /// From now on `to` stands in for Agent `id` once its quota is out, without asking.
    pub fn stand_in(&self, id: &str, to: &str) -> Result<()> {
        let to = self.checked_stand_in(id, to)?;
        self.change(id, |a| std::mem::replace(&mut a.stand_in, to.clone()) != to)
    }

    /// The Agent `id`'s members go to by themselves: its stand-in, while that one can take them.
    pub fn stand_in_for(&self, id: &str, needs: &Needs) -> Result<Option<String>> {
        let Some(a) = self.k.db.get::<Agent>(id)?.filter(|a| !a.stand_in.is_empty()) else { return Ok(None) };
        let able = choices(&self.k, id, needs, Lang::default())?;
        Ok(able.into_iter().map(|c| c.agent).find(|c| *c == a.stand_in))
    }

    /// `to` as the stand-in of Agent `id`: empty, or another Agent there is.
    pub(crate) fn checked_stand_in(&self, id: &str, to: &str) -> Result<String> {
        let to = to.trim();
        if to == id {
            bail!("备用不能是这个 Agent 自己");
        }
        if !to.is_empty() {
            self.agent(to)?;
        }
        Ok(to.to_string())
    }

    /// Agent `gone` was deleted: those it stood in for ask again.
    pub(crate) fn no_longer_stands_in(&self, gone: &str) -> Result<()> {
        for a in self.k.db.list::<Agent>()?.into_iter().filter(|a| a.stand_in == gone) {
            self.change(&a.id, |a| !std::mem::take(&mut a.stand_in).is_empty())?;
        }
        Ok(())
    }

    /// Change Agent `id`'s record as it is stored now; `f` says whether it did. One deleted since
    /// has nothing to change.
    pub(crate) fn change(&self, id: &str, f: impl FnOnce(&mut Agent) -> bool) -> Result<()> {
        let _one_at_a_time = self.one_at_a_time();
        let Some(mut a) = self.k.db.get::<Agent>(id)? else { return Ok(()) };
        if f(&mut a) { self.put_agent(&a) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{agents, test_agent};
    use janus_base::testkit::{input, scratch};
    use janus_store::ConfigKind;
    use serde_json::json;
    use std::sync::Arc;

    fn over(name: &str, stored: &[(&str, &str, Value)]) -> Arc<Agents> {
        let app = agents(&scratch::dir(name));
        for (id, kind, extra) in stored {
            app.k.db.put_config(ConfigKind::Agent, id, &test_agent(id, kind, extra.clone()), 1).unwrap();
        }
        app
    }

    fn ids(app: &Agents, out: &str, needs: &Needs) -> Vec<String> {
        choices(&app.k, out, needs, Lang::Zh).unwrap().into_iter().map(|c| c.agent).collect()
    }

    /// Another account of the kind comes first; what cannot take the members over is left out.
    #[test]
    fn only_agents_that_can_take_over_are_offered() {
        let app = over(
            "quota-choices",
            &[
                ("a-claude", "claude", json!({})),
                ("b-pi", "pi", json!({})),
                ("c-out", "codex", json!({ "outOfQuotaAt": 5 })),
                ("d-failed", "codex", json!({ "status": "error", "error": "x", "errorLog": "" })),
                ("e-unchecked", "codex", json!({ "status": "unchecked" })),
                ("f-signed-out", "codex", json!({ "auth": "chatgpt" })),
                ("x", "codex", json!({ "outOfQuotaAt": 9 })),
                ("z-codex", "codex", json!({})),
            ],
        );
        assert_eq!(ids(&app, "x", &Needs::default()), ["z-codex", "a-claude", "b-pi"]);
        let leads = Needs { lead: true, ..Default::default() };
        assert_eq!(ids(&app, "x", &leads), ["z-codex", "a-claude"], "Pi has no goal to lead with");
        assert_eq!(suggested(&app.k, "x", &choices(&app.k, "x", &leads, Lang::Zh).unwrap()).unwrap(), "z-codex");
        app.stand_in("x", "a-claude").unwrap();
        assert_eq!(suggested(&app.k, "x", &choices(&app.k, "x", &leads, Lang::Zh).unwrap()).unwrap(), "a-claude");
        assert_eq!(suggested(&app.k, "x", &[]).unwrap(), "");
        // Once deleted, its members still have somewhere to go; none counts as its kind.
        app.remove_agent("x").unwrap();
        assert!(choices(&app.k, "x", &leads, Lang::Zh).unwrap().iter().all(|c| !c.same_kind));
    }

    /// The words of a choice say so when the model the members picked is not there.
    #[test]
    fn another_account_without_the_model_says_so() {
        let models = json!({ "options": { "controls": [], "model": { "options": [{ "value": "gpt-5" }] } } });
        let app = over("quota-lines", &[("x", "codex", json!({})), ("y", "codex", models)]);
        let line = |m: &str| {
            let needs = Needs { models: vec![m.into()], ..Default::default() };
            choices(&app.k, "x", &needs, Lang::Zh).unwrap()[0].line.clone()
        };
        assert!(line("gpt-5").contains("模型和设置都不变") && line("").contains("模型和设置都不变"));
        assert!(line("gpt-6").contains("它没有 gpt-6"));
    }

    /// It stays out until it answers a turn begun after that, or the person says it is back.
    #[test]
    fn an_agent_is_out_until_it_answers_again() {
        let app = over("quota-mark", &[("x", "codex", json!({}))]);
        let at = |app: &Agents| app.agent("x").unwrap().out_of_quota_at;
        app.ran_out("x").unwrap();
        let first = at(&app).unwrap();
        app.ran_out("x").unwrap();
        assert_eq!(at(&app), Some(first), "found out once");
        app.answered("x", first - 1).unwrap();
        assert_eq!(at(&app), Some(first), "a turn from before says nothing");
        app.answered("x", first + 1).unwrap();
        assert_eq!(at(&app), None);
        app.ran_out("x").unwrap();
        app.quota_back("x").unwrap();
        assert_eq!(at(&app), None);
        // One deleted meanwhile is nobody's error.
        app.ran_out("gone").unwrap();
    }

    /// The stand-in is another Agent there is; saving the editor keeps both fields, and an Agent
    /// that goes takes itself off the others.
    #[test]
    fn a_stand_in_is_another_agent() {
        let app = over("quota-stand-in", &[("x", "claude", json!({})), ("y", "claude", json!({}))]);
        assert!(app.stand_in("x", "x").unwrap_err().to_string().contains("自己"));
        assert!(app.stand_in("x", "nobody").unwrap_err().to_string().contains("不存在"));
        app.stand_in("x", "y").unwrap();
        app.ran_out("x").unwrap();
        assert_eq!(app.stand_in_for("x", &Needs::default()).unwrap().as_deref(), Some("y"));

        let save = |extra: Value| {
            let mut body = json!({ "id": "x", "kind": "claude", "auth": "apikey", "apiKey": "k" });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            app.save_agent(&input(body))
        };
        let kept = save(json!({})).unwrap();
        assert!(kept.stand_in == "y" && kept.out_of_quota_at.is_some(), "an editor that does not name them keeps them");
        assert!(save(json!({ "standIn": "x" })).is_err());
        assert_eq!(save(json!({ "standIn": "" })).unwrap().stand_in, "");
        assert_eq!(save(json!({ "standIn": "y" })).unwrap().stand_in, "y");

        app.ran_out("y").unwrap();
        assert_eq!(app.stand_in_for("x", &Needs::default()).unwrap(), None, "the stand-in is out too");
        app.remove_agent("y").unwrap();
        assert_eq!(app.agent("x").unwrap().stand_in, "");
    }

    /// A passing check is an answer.
    #[test]
    fn a_passing_check_clears_it() {
        let mut a: Agent = input(test_agent("x", "codex", json!({ "outOfQuotaAt": 5 })));
        a.set_check(crate::AgentCheck::Checking { started: 9 });
        a.set_check(crate::AgentCheck::Error { error: "usage limit".into(), log: String::new() });
        assert_eq!(a.out_of_quota_at, Some(5));
        a.set_check(crate::AgentCheck::Ok);
        assert_eq!(a.out_of_quota_at, None);
    }
}
