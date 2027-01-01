//! The plan mode an agent has of its own, in which it works out a plan before it changes anything: where its
//! sessions switch it, and what a chat keeps of it. Only a chat offers it (`offer_plan_mode`): what Janus
//! reads of a session keeps it apart (`session_options`), so a team, a Loop and a saved employee never have it.

use crate::Agent;
use crate::kinds::AgentKind;
use crate::session_options::{AT_OPENING, add_opening_mode, is_plan_value, member_session};
use janus_base::lang::Lang;
use janus_model::record::events::EventKind;
use serde_json::{Value, json};

/// The control that switches the plan mode alone, for a session whose permission mode is not one the plan
/// mode is among: an agent that lists none (`Profile::plan_unlisted`), or one kept as it opened (`AT_OPENING`).
pub const PLAN_SWITCH: &str = "plan-mode";

/// Takes the plan mode out of each select among `controls`: what was taken, as `session_options` keeps it.
pub(crate) fn taken_out(controls: &mut [Value]) -> Value {
    let mut taken = Value::Null;
    for c in controls {
        let id = c["id"].clone();
        let Some(options) = c["options"].as_array_mut() else { continue };
        if let Some(at) = options.iter().position(|o| is_plan_value(&o["value"]))
            && taken.is_null()
        {
            taken = json!({ "control": id, "at": at, "option": options[at] });
        }
        options.retain(|o| !is_plan_value(&o["value"]));
    }
    taken
}

/// A session of `kind` whose options are `options` is kept in the permission mode it opened in, the agent's own
/// being `listed`: its plan mode is a switch of its own.
pub(crate) fn beside_opening(options: &mut Value, kind: AgentKind, listed: &Value, chosen: &Value) {
    if !kind.profile().plan_unlisted && options["plan"]["control"] != "mode" {
        return;
    }
    let off = listed.as_str().filter(|v| !is_plan_value(&json!(v))).unwrap_or("default");
    let on = is_plan_value(&chosen[PLAN_SWITCH]);
    options["plan"] = json!({ "switch": {
        "id": PLAN_SWITCH, "name": "Plan mode", "desc": null, "category": "plan", "type": "select", "via": "mode",
        "current": if on { "plan" } else { off }, "permission": true,
        "options": [{ "value": off, "name": "Off", "desc": null }, { "value": "plan", "name": "On", "desc": null }],
    } });
}

/// Puts the plan mode back where the agent has it among a session's `options`, beside its other modes.
pub fn offer_plan_mode(options: &mut Value) {
    let plan = options["plan"].take();
    let Some(controls) = options["controls"].as_array_mut() else { return };
    if plan["switch"].is_object() {
        if !controls.iter().any(|c| c["id"] == PLAN_SWITCH) {
            controls.push(plan["switch"].clone());
        }
    } else if let Some(c) = controls.iter_mut().find(|c| c["id"] == plan["control"] && c["via"] != AT_OPENING)
        && let Some(listed) = c["options"].as_array_mut()
        && !listed.iter().any(|o| is_plan_value(&o["value"]))
    {
        let at = plan["at"].as_u64().unwrap_or(0) as usize;
        listed.insert(at.min(listed.len()), plan["option"].clone());
        // Codex has it in a control of its own, which is none of its permissions.
        c["permission"] = json!(true);
    }
}

/// The session options `agent` offers a chat about to start, its plan mode among them.
pub fn chat_options(agent: &Agent) -> Value {
    let mut options = agent.options.clone().unwrap_or_default();
    if options.is_object() && agent.kind.profile().plan_unlisted {
        beside_opening(&mut options, agent.kind, &Value::Null, &Value::Null);
    }
    offer_plan_mode(&mut options);
    options
}

/// Whether a session with the control values `session` is in its agent's plan mode.
pub fn plans(session: &Value) -> bool {
    session.as_object().is_some_and(|s| s.values().any(is_plan_value))
}

/// `session` of a chat on `agent`, in the agent's plan mode when `planning`, as far as it has one.
pub fn in_plan_mode(mut session: Value, agent: &Agent, planning: bool) -> Value {
    let options = chat_options(agent);
    let planner = options["controls"].as_array().into_iter().flatten().find_map(|c| {
        let plan = c["options"].as_array()?.iter().map(|o| &o["value"]).find(|v| is_plan_value(v))?;
        Some((c["id"].as_str()?, plan))
    });
    if planning && let Some((id, plan)) = planner {
        session[id] = plan.clone();
    }
    session
}

/// The control values a chat's session opens with: an employee's or the last chat's (`chosen`, where a plan mode
/// never counts), with the plan mode when that is what the person `picks` for this one.
pub fn chat_session(chosen: &Value, picks: &Value, agent: &Agent) -> Value {
    in_plan_mode(member_session(chosen, agent), agent, plans(picks))
}

/// Whether `agent` has a plan mode a chat can be in.
pub fn has_plan_mode(agent: &Agent) -> bool {
    plans(&in_plan_mode(json!({}), agent, true))
}

/// What the person should know of the plan mode of `kind` (`Profile::plan_note`) as a session goes into it: with
/// the control `value` it is switched to. None for any other value.
pub fn note(kind: AgentKind, value: &Value, l: Lang) -> Option<&'static str> {
    kind.profile().plan_note.filter(|_| is_plan_value(value)).map(|said| said(l))
}

/// What the control values `session` of a chat on an agent of `kind` become by `event` with `data`, a switch of
/// its session or its options anew; `mode` is the permission mode it ran in until then. None when they stay:
/// what the agent says of a mode it is already in switches nothing.
pub fn switched(session: &Value, kind: AgentKind, event: EventKind, data: &Value, mode: &str) -> Option<Value> {
    let id_of = |c: &Value| if c["via"] == "mode" && c["id"] != PLAN_SWITCH { json!("mode") } else { c["id"].clone() };
    let said: Vec<(Value, &Value)> = match event {
        EventKind::SessionControl if data["failed"] != true => vec![(id_of(data), &data["value"])],
        EventKind::SessionControls => {
            let controls = data["controls"].as_array().into_iter().flatten();
            controls.filter(|c| c["via"] != AT_OPENING).map(|c| (id_of(c), &c["current"])).collect()
        }
        _ => vec![],
    };
    // Kept in the permission mode it opened in, what the agent calls its mode says only whether it plans.
    let keeps = kind.profile().opening_mode(session).is_some();
    let mut now = session.as_object().cloned().unwrap_or_default();
    for (id, value) in said {
        let Some(id) = id.as_str().map(|id| if keeps && id == "mode" { PLAN_SWITCH } else { id }) else { continue };
        if id == "mode" {
            if value.as_str().is_some_and(|v| v != mode) {
                now.insert(id.into(), value.clone());
            }
        } else if is_plan_value(value) {
            now.insert(id.into(), value.clone());
        } else if is_plan_value(&session[id]) {
            now.remove(id);
        }
    }
    let now = Value::Object(now);
    (now != *session).then_some(now)
}

/// `options` of a session of `kind` as its agent just opened it, which the control values `chosen` are to be set on:
/// its plan mode is among them when it is to be in it, and is on only where the agent says so.
pub fn for_opening(options: &mut Value, kind: AgentKind, chosen: &Value) {
    let planning = is_plan_value(&options["mode"]["current"]);
    add_opening_mode(options, kind, chosen);
    if !plans(chosen) {
        return;
    }
    if !planning && options["plan"]["switch"].is_object() {
        options["plan"]["switch"]["current"] = options["plan"]["switch"]["options"][0]["value"].clone();
    }
    offer_plan_mode(options);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_options::{offer_opening_modes, session_options};

    fn agent(kind: &str, listed: Value) -> Agent {
        let mut options = session_options(&json!({ "configOptions": listed }));
        offer_opening_modes(&mut options, AgentKind::parse(kind).unwrap());
        let data = json!({ "options": options });
        serde_json::from_value(crate::testkit::test_agent(kind, kind, data)).unwrap()
    }

    fn select(id: &str, values: &[&str]) -> Value {
        let options: Vec<Value> = values.iter().map(|v| json!({ "value": v, "name": v })).collect();
        json!({ "id": id, "name": id, "category": id, "type": "select", "currentValue": values[0], "options": options })
    }

    /// The values of `agent`'s control `id` as a chat is offered it.
    fn offered(agent: &Agent, id: &str) -> Vec<String> {
        let options = chat_options(agent);
        let c = options["controls"].as_array().unwrap().iter().find(|c| c["id"] == id).cloned().unwrap_or_default();
        c["options"].as_array().into_iter().flatten().map(|o| o["value"].as_str().unwrap().to_string()).collect()
    }

    /// A chat is offered the plan mode where its agent has it, and nobody else is; an agent without one offers none.
    #[test]
    fn a_chat_is_offered_the_plan_mode_where_the_agent_has_it() {
        let claude = agent("claude", json!([select("mode", &["default", "acceptEdits", "plan", "auto"])]));
        assert_eq!(offered(&claude, "mode"), ["default", "acceptEdits", "plan", "auto"]);
        assert!(!claude.options.as_ref().unwrap()["controls"].to_string().contains("plan"), "not to an employee");
        assert_eq!(chat_session(&json!({ "mode": "plan" }), &json!({}), &claude), json!({}), "nor from one");
        assert_eq!(chat_session(&json!({}), &json!({ "mode": "plan" }), &claude), json!({ "mode": "plan" }));

        let codex = agent(
            "codex",
            json!([select("mode", &["read-only", "agent"]), select("collaboration_mode", &["default", "plan"])]),
        );
        assert_eq!(offered(&codex, "collaboration_mode"), ["default", "plan"]);
        // Beside the permissions, which stay as they are.
        let picks = json!({ "collaboration_mode": "plan" });
        let session = chat_session(&json!({ "mode": "agent" }), &picks, &codex);
        assert_eq!(session, json!({ "mode": "agent", "collaboration_mode": "plan" }));

        let grok = agent("grok", json!([]));
        assert_eq!(offered(&grok, PLAN_SWITCH), ["default", "plan"]);
        let pi = agent("pi", json!([select("model", &["a"])]));
        assert!(!has_plan_mode(&pi) && !chat_options(&pi).to_string().contains("\"plan\",\"name\""));
        assert_eq!(chat_session(&json!({}), &json!({ "mode": "plan" }), &pi), json!({}));
        assert!([claude, codex, grok].iter().all(has_plan_mode));
    }

    /// What the agent says of the mode it already is in is no switch; what it goes on in once a plan is approved is.
    #[test]
    fn a_chat_keeps_the_mode_it_was_switched_to() {
        let said = |session: Value, value: &str, mode: &str| {
            let data = json!({ "id": "mode", "value": value, "via": "mode" });
            switched(&session, AgentKind::Claude, EventKind::SessionControl, &data, mode)
        };
        assert_eq!(said(json!({ "mode": "plan" }), "auto", "plan"), Some(json!({ "mode": "auto" })));
        assert_eq!(said(json!({}), "default", "default"), None);
        let failed = json!({ "id": "mode", "value": "plan", "via": "config", "failed": true });
        assert_eq!(switched(&json!({}), AgentKind::Claude, EventKind::SessionControl, &failed, "default"), None);
        // Grok's permissions stay as it opened: its modes say only whether it plans.
        let grok = json!({ "mode": "ask", "plan-mode": "plan" });
        let left = json!({ "id": "mode", "value": "default", "via": "mode" });
        let now = switched(&grok, AgentKind::Grok, EventKind::SessionControl, &left, "plan");
        assert_eq!(now, Some(json!({ "mode": "ask" })));
    }
}
