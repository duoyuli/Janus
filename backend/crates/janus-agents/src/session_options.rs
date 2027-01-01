//! The controls an agent's session offers (model, effort, modes, config options), the values an employee
//! keeps for them, and the rule that only a chat has a plan mode (`plan_mode`).

use crate::Agent;
use crate::kinds::AgentKind;
use janus_base::util::str_of;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde_json::Value;
use serde_json::json;

/// The ACP session config options Janus reads from an agent: model and reasoning effort, plus
/// `controls`, everything else the agent lets a session choose. Each agent declares its own:
/// Codex sandbox presets, Claude Code permission modes, any other mode or toggle an agent declares.
/// Employees pick values from `controls`; nothing about them is hard-coded per agent.
// @project-doc docs/domains/20261031-agents_and_employees.md#permission_modes
pub fn session_options(session: &Value) -> Value {
    let mut out = json!({ "controls": [] });
    let mut controls = vec![];
    for o in session["configOptions"].as_array().cloned().unwrap_or_default() {
        let cat = match o["category"].as_str() {
            Some("model") => "model",
            Some("thought_level") => "effort",
            _ => {
                if let Some(c) = session_control(&o, "config") {
                    controls.push(c);
                }
                continue;
            }
        };
        if !out[cat].is_null() {
            continue;
        }
        out[cat] = json!({
            "id": o["id"], "current": o["currentValue"],
            "options": select_choices(&o["options"])
        });
    }
    // Agents without config options report permission modes as ACP session modes. An agent that
    // offers the same choices as a config option already (pi-acp's thinking levels, both as
    // `thought_level` and as modes) has said it once.
    let modes = &session["modes"]["availableModes"];
    let mode_ids: Vec<&Value> = modes.as_array().into_iter().flatten().map(|m| &m["id"]).collect();
    let repeated = session["configOptions"].as_array().into_iter().flatten().any(|o| {
        let values: Vec<&Value> = o["options"].as_array().into_iter().flatten().map(|x| &x["value"]).collect();
        !values.is_empty() && values == mode_ids
    });
    if !repeated && !controls.iter().any(|c| c["category"] == "mode") && !mode_ids.is_empty() {
        controls.push(json!({
            "id": "mode", "name": "Mode", "desc": "", "category": "mode", "type": "select", "via": "mode",
            "current": session["modes"]["currentModeId"], "permission": true,
            "options": modes.as_array().unwrap().iter().map(|m| json!({ "value": m["id"], "name": m["name"], "desc": m["description"] })).collect::<Vec<_>>(),
        }));
    }
    // Only a chat offers a plan mode (`plan_mode::offer_plan_mode`): plan toggles leave the controls (kept
    // apart so a session can switch them off) and "plan" leaves every select's options.
    let (plans, mut controls): (Vec<Value>, Vec<Value>) = controls.into_iter().partition(is_plan_toggle);
    out["plan"] = crate::plan_mode::taken_out(&mut controls);
    if let Some(mode) = controls.iter().find(|c| c["category"] == "mode") {
        out["mode"] = json!({ "id": mode["id"], "current": mode["current"], "options": mode["options"] });
    }
    out["controls"] = json!(controls);
    out["planToggles"] = json!(plans);
    out
}

/// `via` of a control a session takes only as it opens (`Profile::opening_modes`): chosen for an employee
/// or before a chat starts, never switched in an open session.
pub const AT_OPENING: &str = "opening";

/// The control among a session's `options` that switches its permission mode (`options["mode"]`).
fn mode_control(options: &mut Value) -> Option<&mut Value> {
    options["controls"].as_array_mut()?.iter_mut().find(|c| c["category"] == "mode")
}

/// Offers the permission modes a kind takes as a session opens (`Profile::opening_modes`) among an agent's
/// `options`, for an employee or a chat about to start to choose from: as a control of their own, at the
/// default, or beside the modes the agent lists.
pub fn offer_opening_modes(options: &mut Value, kind: AgentKind) {
    let profile = kind.profile();
    // One that lists modes and has none now, or the other way round, is not the agent these are of.
    if profile.opening_modes.is_empty() || options["mode"].is_null() == profile.lists_modes {
        return;
    }
    let choices: Vec<Value> =
        profile.opening_modes.iter().map(|m| json!({ "value": m.value, "name": m.name, "desc": null })).collect();
    if profile.lists_modes {
        if let Some(listed) = mode_control(options).and_then(|c| c["options"].as_array_mut()) {
            listed.extend(choices.iter().cloned());
        }
        if let Some(listed) = options["mode"]["options"].as_array_mut() {
            listed.extend(choices);
        }
        return;
    }
    options["mode"] = json!({ "id": "mode", "current": profile.default_mode, "options": choices });
    if let Some(controls) = options["controls"].as_array_mut() {
        controls.push(json!({
            "id": "mode", "name": "Mode", "desc": null, "category": "mode", "type": "select", "via": AT_OPENING,
            "current": profile.default_mode, "permission": true, "options": choices,
        }));
    }
}

/// Puts the permission mode a session with the control values `chosen` opened in among the session's
/// `options`, when it is one it keeps (`AT_OPENING`). A session in one its agent lists has those alone: it
/// is switched among them, and not to one that takes another opening.
pub fn add_opening_mode(options: &mut Value, kind: AgentKind, chosen: &Value) {
    let Some(opened) = kind.profile().opening_mode(chosen) else { return };
    let listed = options["mode"]["current"].clone();
    offer_opening_modes(options, kind);
    let Some(control) = mode_control(options) else { return };
    if control["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == opened.value)) {
        control["current"] = json!(opened.value);
        control["via"] = json!(AT_OPENING);
        options["mode"]["current"] = json!(opened.value);
        crate::plan_mode::beside_opening(options, kind, &listed, chosen);
    }
}

/// The reasoning effort an agent's `options` offer on `model` (empty: the agent's default model).
/// Agents such as OpenCode offer other levels on each model, and none on some: the check reads them
/// model by model into `effortByModel`; a model it has not read takes the default model's.
pub fn effort_on(options: &Value, model: &str) -> Value {
    match options["effortByModel"].get(model) {
        Some(effort) if !model.is_empty() => effort.clone(),
        _ => options["effort"].clone(),
    }
}

/// The effort offered on each of the agent's models (`effort_on`), the default model's under "":
/// what an employee's editor offers once a model is picked.
pub fn efforts_for(options: &Value) -> Value {
    let mut out = serde_json::Map::new();
    out.insert(String::new(), options["effort"].clone());
    for model in options["model"]["options"].as_array().into_iter().flatten().filter_map(|m| m["value"].as_str()) {
        out.insert(model.into(), effort_on(options, model));
    }
    Value::Object(out)
}

/// A control that switches the agent into a plan mode: Codex's `plan-mode` (an on/off select), or
/// a boolean toggle such as `plan_mode`.
pub fn is_plan_toggle(c: &Value) -> bool {
    str_of(c, "id").to_ascii_lowercase().contains("plan")
}

/// The value that switches a plan toggle off, or None when it is already off or has no off value.
pub fn plan_off_value(c: &Value) -> Option<Value> {
    if c["type"] == "boolean" {
        return (c["current"] == true).then_some(json!(false));
    }
    let off = c["options"].as_array()?.iter().map(|o| &o["value"]).find(|v| {
        v.as_str().is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "off" | "false" | "disabled" | "no"))
    })?;
    (c["current"] != *off).then(|| off.clone())
}

/// A select value that is a plan mode (Claude Code's `plan`, or an ACP session mode `plan`).
pub fn is_plan_value(v: &Value) -> bool {
    v.as_str().is_some_and(|v| v.to_ascii_lowercase().replace(['-', '_', ' '], "") == "plan")
}

pub(crate) fn select_choices(options: &Value) -> Vec<Value> {
    // Options may also come grouped: [{ group, name, options: [...] }].
    let mut out = vec![];
    for x in options.as_array().cloned().unwrap_or_default() {
        if x["options"].is_array() {
            out.extend(select_choices(&x["options"]));
        } else {
            out.push(json!({ "value": x["value"], "name": x["name"], "desc": x["description"] }));
        }
    }
    out
}

/// One session control in the shape employees use. `permission` marks the ones that decide what the
/// agent may do without asking: they are what the employee editor shows under 权限.
pub(crate) fn session_control(o: &Value, via: &str) -> Option<Value> {
    let id = o["id"].as_str()?;
    let kind = o["type"].as_str().unwrap_or("select");
    if kind != "select" && kind != "boolean" {
        return None;
    }
    let category = o["category"].as_str().unwrap_or("");
    let permission = matches!(category, "mode" | "_permission")
        || matches!(
            id.replace('-', "_").as_str(),
            "mode" | "permission_mode" | "plan_mode" | "approval_policy" | "sandbox"
        );
    Some(json!({
        "id": id, "name": o["name"].as_str().unwrap_or(id), "desc": o["description"],
        "category": category, "type": kind, "via": via, "current": o["currentValue"], "permission": permission,
        "options": if kind == "select" { json!(select_choices(&o["options"])) } else { json!([]) },
    }))
}

/// What a session should be opened with for an employee: its chosen control values, keeping only the
/// ones that still match a control the agent declares.
pub fn employee_session(chosen: &Value, controls: &[Value]) -> Value {
    let mut out = serde_json::Map::new();
    for (k, v) in chosen.as_object().cloned().unwrap_or_default() {
        // Plan modes are never chosen, whatever an employee or a probe asks for.
        if k.to_ascii_lowercase().contains("plan") || is_plan_value(&v) {
            continue;
        }
        let fits = match controls.iter().find(|c| c["id"] == k.as_str()) {
            Some(c) if c["type"] == "boolean" => v.is_boolean(),
            Some(c) => c["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == v)),
            // Not probed yet: keep the choice, the session check decides.
            None => controls.is_empty() && (v.is_string() || v.is_boolean()),
        };
        if fits {
            out.insert(k, v);
        }
    }
    Value::Object(out)
}

/// What an employee on `agent` keeps of the control values `chosen` as it is saved (`employee_session`), given
/// the ones it had on that agent before (`had`). A permission mode it had that the agent does not offer now
/// (Antigravity's Auto, on an account without it) stays where one left open would ask for less
/// (`Profile::defaults_beside_listed`): saving something else is not choosing that.
pub fn saved_session(chosen: &Value, had: &Value, agent: &Agent) -> Value {
    let mut out = employee_session(chosen, agent.controls());
    let mode = &chosen["mode"];
    if agent.kind.profile().defaults_beside_listed()
        && out["mode"].is_null()
        && mode.is_string()
        && !is_plan_value(mode)
        && *mode == had["mode"]
    {
        out["mode"] = mode.clone();
    }
    out
}

/// The value a control takes when an employee leaves it open: the runtime's default mode for the agent's
/// mode control when the agent offers it, otherwise the agent's own current value.
pub fn control_default(c: &Value, kind: AgentKind) -> Value {
    let preferred = (c["category"] == "mode").then_some(kind.profile().default_mode);
    match preferred {
        Some(v) if c["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == v)) => json!(v),
        _ => c["current"].clone(),
    }
}

/// Marks each of an agent's controls (in its session `options`) with `default`, the value it
/// takes when an employee leaves it open.
pub fn mark_defaults(options: &mut Value, kind: AgentKind) {
    if let Some(controls) = options["controls"].as_array_mut() {
        for c in controls {
            c["default"] = control_default(c, kind);
        }
    }
}

/// The control values a member's sessions open with: the employee's choices, plus the default for any
/// control the employee left open whose default differs from the agent's current value. A permission mode
/// chosen that the agent does not offer now is not left open: where the default would ask for less
/// (`Profile::defaults_beside_listed`), it is the agent's current one, said so that it stays.
pub fn member_session(chosen: &Value, agent: &Agent) -> Value {
    let mut session = employee_session(chosen, agent.controls());
    let keeps_listed = agent.kind.profile().defaults_beside_listed();
    for c in agent.controls() {
        let id = str_of(c, "id");
        if session.get(id).is_some() {
            continue;
        }
        let default = control_default(c, agent.kind);
        if keeps_listed && c["category"] == "mode" && !chosen[id].is_null() {
            // Never the plan mode, as for a session that starts in one.
            let asks = if is_plan_value(&c["current"]) { &c["options"][0]["value"] } else { &c["current"] };
            session[id] = asks.clone();
        } else if default != c["current"] {
            session[id] = default;
        }
    }
    session
}

/// A human label for an employee's permission choices, e.g. "Agent · Plan 开启".
pub fn session_label(session: &Value, controls: &[Value]) -> String {
    let mut parts = vec![];
    for c in controls.iter().filter(|c| c["permission"] == true && !is_plan_toggle(c)) {
        let v = session.get(c["id"].as_str().unwrap_or_default()).unwrap_or(&c["current"]);
        let name = str_of(c, "name");
        parts.push(match v {
            Value::Bool(b) => format!("{name} {}", if *b { "开启" } else { "关闭" }),
            v => c["options"]
                .as_array()
                .and_then(|o| o.iter().find(|x| &x["value"] == v))
                .map(|x| str_of(x, "name").to_string())
                .unwrap_or_else(|| v.as_str().unwrap_or_default().to_string()),
        });
    }
    parts.retain(|p| !p.is_empty());
    parts.join(" · ")
}

/// The mode a session runs in, followed through what its record says: its options
/// (`session.controls`) name the mode control and its choice, each switch since (`session.control`)
/// moves it. Claude Code reports its mode at the start of every turn, the one Janus set at opening
/// included: such a report switched nothing. Recording a session follows its open session's
/// (`Sessions::show`), its conversation in the view follows the events on record (`turns::shown`).
#[derive(Clone, Debug, Default)]
pub struct ModeTrack {
    /// The mode control's id among the session's options (`mode` for Claude Code's).
    id: Option<String>,
    /// Its current choice, once something said it.
    value: Option<String>,
    /// Whether the conversation has said `value`: the session's first options and every switch
    /// recorded do; options that moved it later (the agent's own update, a model switch that
    /// changed the mode too) do not, so the agent's report of it is a switch the person sees.
    said: bool,
}

impl ModeTrack {
    /// The mode it runs in, once something said it.
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    /// The mode of the session of `actor` (and `subtask`) as `events` leave it.
    pub fn on_record(events: &[Event], actor: &str, subtask: Option<&str>) -> ModeTrack {
        let mut t = ModeTrack::default();
        for e in events.iter().filter(|e| e.actor == actor && e.subtask.as_deref() == subtask) {
            t.event(e);
        }
        t
    }

    /// Follow event `e` when it is the session's options or a switch: false when it is the agent
    /// reporting the mode the session already runs in.
    pub fn event(&mut self, e: &Event) -> bool {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        match e.kind() {
            EventKind::SessionControls => {
                self.options(d);
                true
            }
            EventKind::SessionControl => self.follow(d),
            _ => true,
        }
    }

    /// Session options `d` (`session.controls`): the mode is as they say. Options without a mode
    /// control leave it as it was.
    pub fn options(&mut self, d: &Value) {
        let Some(c) = d["controls"].as_array().and_then(|a| a.iter().find(|c| c["category"] == "mode")) else {
            return;
        };
        let value = c["current"].as_str().map(str::to_owned);
        self.said = self.value.is_none() || (self.said && self.value == value);
        self.id = c["id"].as_str().map(str::to_owned);
        self.value = value;
    }

    /// Switch `d` (`session.control`), followed: false when it is the agent reporting the mode the
    /// session already runs in. A switch the person made, one that failed and one of another
    /// control count as they are.
    pub fn follow(&mut self, d: &Value) -> bool {
        let of_mode = d["via"] == "mode" || (self.id.is_some() && d["id"].as_str() == self.id.as_deref());
        if d["failed"] == true || !of_mode {
            return true;
        }
        let value = d["value"].as_str().map(str::to_owned);
        let repeated = d["by"].is_null() && value.is_some() && value == self.value && self.said;
        self.value = value;
        self.said = true;
        !repeated
    }
}

#[cfg(test)]
mod session_option_tests {
    use super::*;
    use crate::catalog::*;

    #[test]
    fn the_agents_variables_replace_or_unset_earlier_ones() {
        let mut env: Vec<(String, String)> =
            vec![("ANTHROPIC_DEFAULT_OPUS_MODEL".into(), "glm-5".into()), ("API_TIMEOUT_MS".into(), "3000000".into())];
        let get = |env: &Vec<(String, String)>, k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        override_env(&mut env, "ANTHROPIC_DEFAULT_OPUS_MODEL", "glm-6");
        override_env(&mut env, "API_TIMEOUT_MS", "");
        assert_eq!(get(&env, "ANTHROPIC_DEFAULT_OPUS_MODEL").as_deref(), Some("glm-6"));
        assert_eq!(get(&env, "API_TIMEOUT_MS"), None, "an empty value unsets the default");
        assert_eq!(env.iter().filter(|(n, _)| n == "ANTHROPIC_DEFAULT_OPUS_MODEL").count(), 1);
    }

    #[test]
    fn controls_follow_what_each_agent_declares() {
        // An agent with its permission mode under its own category, Plan as a boolean, model apart.
        let toggles = session_options(&json!({ "configOptions": [
            { "id": "plan_mode", "name": "Plan", "type": "boolean", "currentValue": false },
            { "id": "permission_mode", "name": "Permission Mode", "category": "_permission", "type": "select", "currentValue": "ask",
              "options": [{ "value": "ask", "name": "Ask Every Time" }, { "value": "always-approve", "name": "Always Approve" }] },
            { "id": "model", "category": "model", "type": "select", "currentValue": "m-4", "options": [{ "value": "m-4", "name": "M 4" }] },
        ] }));
        let c = toggles["controls"].as_array().unwrap();
        assert_eq!(c.len(), 1, "Plan is never an employee choice");
        assert_eq!(toggles["planToggles"][0]["id"], "plan_mode", "kept apart so a session can switch it off");
        assert!(c.iter().all(|c| c["permission"] == true));
        assert_eq!(toggles["model"]["current"], "m-4");
        let employee = json!({ "session": { "permission_mode": "always-approve", "plan_mode": "yes", "gone": "x" } });
        let controls = toggles["controls"].as_array().unwrap();
        assert_eq!(employee_session(&employee["session"], controls), json!({ "permission_mode": "always-approve" }));
        assert_eq!(session_label(&employee_session(&employee["session"], controls), controls), "Always Approve");
        // Claude Code's Plan permission mode is not offered, and an employee that chose it loses it.
        let claude = session_options(
            &json!({ "configOptions": [{ "id": "mode", "category": "mode", "type": "select", "currentValue": "default",
            "options": [{ "value": "default" }, { "value": "acceptEdits" }, { "value": "plan" }] }] }),
        );
        assert_eq!(claude["controls"][0]["options"].as_array().unwrap().len(), 2);
        assert_eq!((&claude["plan"]["control"], &claude["plan"]["at"]), (&json!("mode"), &json!(2)), "kept for a chat");
        assert_eq!(employee_session(&json!({ "mode": "plan" }), claude["controls"].as_array().unwrap()), json!({}));
        // Codex: Plan mode is an on/off select; it is switched off, never offered.
        let codex_plan = session_options(
            &json!({ "configOptions": [{ "id": "plan-mode", "name": "Plan mode", "type": "select", "currentValue": "on",
            "options": [{ "value": "off" }, { "value": "on" }] }] }),
        );
        assert!(codex_plan["controls"].as_array().unwrap().is_empty());
        assert_eq!(plan_off_value(&codex_plan["planToggles"][0]), Some(json!("off")));
        let mut already_off = codex_plan["planToggles"][0].clone();
        already_off["current"] = json!("off");
        assert_eq!(plan_off_value(&already_off), None);

        // Codex: one mode select; a non-permission option stays a plain session option.
        let codex = session_options(&json!({ "configOptions": [
            { "id": "mode", "name": "Mode", "category": "mode", "type": "select", "currentValue": "agent",
              "options": [{ "value": "read-only", "name": "Read-only" }, { "value": "agent", "name": "Agent" }, { "value": "agent-full-access", "name": "Agent (full access)" }] },
            { "id": "fast", "name": "Fast", "type": "boolean", "currentValue": false },
        ] }));
        assert_eq!(codex["mode"]["current"], "agent");
        let fast = codex["controls"].as_array().unwrap().iter().find(|c| c["id"] == "fast").unwrap().clone();
        assert_eq!(fast["permission"], false);

        // Agents that report ACP session modes: they become a control set through session/set_mode.
        let modes = session_options(
            &json!({ "modes": { "currentModeId": "default", "availableModes": [{ "id": "default", "name": "Default" }, { "id": "plan", "name": "Plan" }] } }),
        );
        assert_eq!(modes["controls"][0]["via"], "mode");
        assert_eq!(
            modes["controls"][0]["options"].as_array().unwrap().len(),
            1,
            "the plan session mode is not offered"
        );

        // pi-acp offers its thinking levels twice, as `thought_level` and as modes: they are the
        // effort, not a permission mode.
        let levels =
            |key: &str| json!([{ key: "off", "name": "Thinking: off" }, { key: "high", "name": "Thinking: high" }]);
        let pi = session_options(&json!({
            "configOptions": [{ "type": "select", "id": "thought_level", "category": "thought_level", "name": "Thinking",
                "currentValue": "off", "options": levels("value") }],
            "modes": { "currentModeId": "off", "availableModes": levels("id") },
        }));
        assert_eq!(pi["effort"]["current"], "off");
        assert_eq!((pi["controls"].clone(), pi["mode"].clone()), (json!([]), Value::Null));

        // An agent that declares nothing.
        assert_eq!(session_options(&json!({ "configOptions": [] }))["controls"], json!([]));
    }

    /// An agent's report of the mode its session already runs in switched nothing; a report of
    /// another mode, a switch the person made and every other switch do.
    #[test]
    fn a_report_of_the_mode_a_session_runs_in_switches_nothing() {
        let reported = |v: &str| json!({ "id": "mode", "value": v, "via": "mode" });
        let mut unknown = ModeTrack::default();
        assert!(unknown.follow(&reported("auto")), "nothing said the mode yet: the first report is news");
        assert!(!unknown.follow(&reported("auto")), "the same report again");
        // Claude Code's mode is a config option named `mode`, its report a session mode.
        let mut t = ModeTrack::default();
        t.options(&json!({ "controls": [
            { "id": "fast", "category": "model_config", "current": "off" },
            { "id": "mode", "category": "mode", "via": "config", "current": "bypassPermissions" },
        ] }));
        assert!(!t.follow(&reported("bypassPermissions")), "the mode Janus set at opening");
        assert!(!t.follow(&reported("bypassPermissions")));
        assert!(t.follow(&reported("acceptEdits")), "the agent switched");
        assert!(t.follow(&reported("default")), "and switched again");
        assert!(!t.follow(&reported("default")));
        // The person's switch of the config option moves it; their switch to the same mode is still theirs.
        let by_user = |v: &str| json!({ "id": "mode", "value": v, "via": "config", "by": "user" });
        assert!(t.follow(&by_user("acceptEdits")));
        assert!(!t.follow(&reported("acceptEdits")), "the agent echoing the person's switch");
        assert!(t.follow(&by_user("acceptEdits")));
        // A failed switch and another control's leave the mode as it was.
        assert!(t.follow(&json!({ "id": "mode", "failed": true, "error": "busy" })));
        assert!(t.follow(&json!({ "id": "model", "value": "acceptEdits", "via": "config", "by": "user" })));
        assert!(!t.follow(&reported("acceptEdits")));
        // Options without a mode control (a loaded session that returned none) keep the mode known.
        t.options(&json!({ "controls": [] }));
        assert!(!t.follow(&reported("acceptEdits")));
        // Options that move the mode (the agent's own update before its report, a model switch
        // that changed the mode too) say nothing in the conversation: the report after them does.
        let options = |v: &str| json!({ "controls": [{ "id": "mode", "category": "mode", "current": v }] });
        t.options(&options("default"));
        t.options(&options("default"));
        assert!(t.follow(&reported("default")), "the agent switched, its options first");
        assert!(!t.follow(&reported("default")));
        t.options(&options("default"));
        assert!(!t.follow(&reported("default")), "options that only repeat it");
        // A new session's first options say its mode.
        let mut fresh = ModeTrack::default();
        fresh.options(&options("bypassPermissions"));
        assert!(!fresh.follow(&reported("bypassPermissions")));
    }

    /// Grok lists no permission mode: Janus offers the ones it opens a session in, at the one it opened in,
    /// and an employee's choice of one is kept like any other. No other kind gets one.
    #[test]
    fn a_kind_that_takes_its_mode_at_opening_offers_it() {
        let offered = |kind: AgentKind, chosen: Value| {
            let mut options = session_options(&json!({ "configOptions": [] }));
            add_opening_mode(&mut options, kind, &chosen);
            options
        };
        let grok = offered(AgentKind::Grok, Value::Null);
        assert_eq!(grok["controls"][0]["via"], AT_OPENING);
        assert_eq!(
            (&grok["controls"][0]["current"], &grok["mode"]["current"]),
            (&json!("always-approve"), &json!("always-approve"))
        );
        assert_eq!(offered(AgentKind::Grok, json!({ "mode": "ask" }))["mode"]["current"], "ask");
        assert_eq!(
            offered(AgentKind::Grok, json!({ "mode": "bypassPermissions" }))["mode"]["current"],
            "always-approve"
        );
        for kind in AgentKind::ALL.iter().filter(|k| **k != AgentKind::Grok) {
            assert_eq!(offered(*kind, Value::Null)["controls"], json!([]), "{kind:?}");
        }
        let agent: Agent =
            janus_base::testkit::input(crate::testkit::test_agent("grok", "grok", json!({ "options": grok })));
        assert_eq!(member_session(&json!({}), &agent), json!({}), "left open, a session opens in the default");
        assert_eq!(member_session(&json!({ "mode": "ask" }), &agent), json!({ "mode": "ask" }));
        assert_eq!(session_label(&json!({ "mode": "ask" }), agent.controls()), "Ask");
    }

    /// Antigravity's sessions as agy 1.6.3 lists them; its Auto is not offered to every account.
    fn antigravity(current: &str, modes: &[&str]) -> Value {
        session_options(
            &json!({ "configOptions": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select",
            "currentValue": current, "options": modes.iter().map(|v| json!({ "value": v, "name": v })).collect::<Vec<_>>() }] }),
        )
    }

    fn antigravity_agent(current: &str, modes: &[&str]) -> Agent {
        let mut options = antigravity(current, modes);
        offer_opening_modes(&mut options, AgentKind::Antigravity);
        let agent = crate::testkit::test_agent("ag", "antigravity", json!({ "options": options }));
        janus_base::testkit::input(agent)
    }

    const LISTED: &[&str] = &["default", "accept-edits", "auto", "plan"];

    fn values(control: &Value) -> Vec<&str> {
        control["options"].as_array().unwrap().iter().map(|o| o["value"].as_str().unwrap()).collect()
    }

    /// Antigravity offers the mode that does not ask beside the ones it lists, as the default. Only a session
    /// opened in it says so, and keeps it; one in another mode has the listed ones to switch among.
    #[test]
    fn a_mode_beside_the_listed_ones_is_of_the_sessions_opened_in_it() {
        let agent = antigravity_agent("default", LISTED);
        let control = &agent.controls()[0];
        assert_eq!(values(control), ["default", "accept-edits", "auto", "skip-permissions"]);
        assert_eq!((&control["current"], &control["via"]), (&json!("default"), &json!("config")));
        assert_eq!(control_default(control, agent.kind), "skip-permissions");
        assert_eq!(member_session(&json!({}), &agent), json!({ "mode": "skip-permissions" }));
        assert_eq!(session_label(&member_session(&json!({}), &agent), agent.controls()), "Skip permissions");

        let opened = |mode: Value| {
            let mut options = antigravity("default", LISTED);
            add_opening_mode(&mut options, AgentKind::Antigravity, &mode);
            options["controls"][0].clone()
        };
        let skips = opened(json!({ "mode": "skip-permissions" }));
        assert_eq!((&skips["current"], &skips["via"]), (&json!("skip-permissions"), &json!(AT_OPENING)));
        // One that says nothing, as a member from before did, is in the agent's own mode too.
        for mode in
            [json!({}), json!({ "mode": "default" }), json!({ "mode": "accept-edits" }), json!({ "mode": "auto" })]
        {
            let asks = opened(mode.clone());
            assert_eq!(asks, antigravity("default", LISTED)["controls"][0], "{mode}");
            assert_eq!(AgentKind::Antigravity.profile().opening_mode(&mode).map(|m| m.value), None, "{mode}");
        }
    }

    /// Each of Antigravity's listed modes, Auto among them, is a choice that is kept; one its account does not
    /// offer now becomes the mode it is in, which asks, and never the default, which does not.
    #[test]
    fn a_chosen_mode_never_turns_into_one_that_does_not_ask() {
        let agent = antigravity_agent("default", LISTED);
        for mode in ["default", "accept-edits", "auto"] {
            let chosen = json!({ "mode": mode });
            assert_eq!(saved_session(&chosen, &json!({}), &agent), chosen, "saved as chosen");
            assert_eq!(member_session(&chosen, &agent), chosen);
        }
        let without_auto = antigravity_agent("default", &["default", "accept-edits", "plan"]);
        let auto = json!({ "mode": "auto" });
        let member = member_session(&auto, &without_auto);
        assert_eq!(member, json!({ "mode": "default" }));
        assert_eq!(member_session(&member, &without_auto), member, "and stays, taken from one agent to another");
        assert_eq!(saved_session(&auto, &auto, &without_auto), auto, "saving something else keeps the choice");
        assert_eq!(saved_session(&auto, &json!({}), &without_auto), json!({}), "it cannot be chosen anew");
        let planning = antigravity_agent("plan", &["default", "plan"]);
        assert_eq!(member_session(&auto, &planning), json!({ "mode": "default" }), "never the plan mode");

        // Where every mode is a listed one, a choice that is gone leaves the default as before.
        let bypasses =
            session_options(&json!({ "configOptions": [{ "id": "mode", "category": "mode", "type": "select",
            "currentValue": "default", "options": [{ "value": "default" }, { "value": "bypassPermissions" }] }] }));
        let claude: Agent =
            janus_base::testkit::input(crate::testkit::test_agent("cc", "claude", json!({ "options": bypasses })));
        assert_eq!(member_session(&auto, &claude), json!({ "mode": "bypassPermissions" }));
        assert_eq!(saved_session(&auto, &auto, &claude), json!({}));
    }

    #[test]
    fn each_model_offers_its_own_effort() {
        let deep = json!({ "id": "effort", "current": "default", "options": [{ "value": "high" }] });
        let options = json!({ "effort": null, "effortByModel": { "plain": null, "deep": deep } });
        assert_eq!(effort_on(&options, "deep"), deep);
        assert_eq!(effort_on(&options, "plain"), Value::Null, "a model without levels offers none");
        assert_eq!(effort_on(&options, ""), Value::Null, "the default model's, as the check opened it");
        let before = json!({ "effort": deep });
        assert_eq!(effort_on(&before, "other"), deep, "a model not read yet takes the default model's");
        let models = json!([{ "value": "plain" }, { "value": "deep" }]);
        let editor = efforts_for(
            &json!({ "model": { "options": models }, "effort": null, "effortByModel": options["effortByModel"] }),
        );
        assert_eq!(editor, json!({ "": null, "plain": null, "deep": deep }), "the editor's choices, by model");
    }

    #[test]
    fn an_open_mode_starts_codex_in_full_access_and_claude_code_bypassing_permissions() {
        let mode = |current: &str, values: &[&str]| {
            session_options(
                &json!({ "configOptions": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select",
                "currentValue": current, "options": values.iter().map(|v| json!({ "value": v, "name": v })).collect::<Vec<_>>() }] }),
            )
        };
        let on = |base: &str, options: Value| -> Agent {
            janus_base::testkit::input(crate::testkit::test_agent(base, base, json!({ "options": options })))
        };
        let codex = on("codex", mode("agent", &["read-only", "agent", "agent-full-access"]));
        let claude = on("claude", mode("auto", &["default", "acceptEdits", "auto", "bypassPermissions"]));
        assert_eq!(member_session(&json!({}), &codex), json!({ "mode": "agent-full-access" }));
        assert_eq!(member_session(&json!({}), &claude), json!({ "mode": "bypassPermissions" }));
        assert_eq!(session_label(&member_session(&json!({}), &codex), codex.controls()), "agent-full-access");
        // An employee's own choice wins, and is what it keeps when saved.
        let manual = json!({ "session": { "mode": "default" } });
        assert_eq!(member_session(&manual["session"], &claude), json!({ "mode": "default" }));
        assert_eq!(
            employee_session(&json!({}), claude.controls()),
            json!({}),
            "an open mode stays open on the employee"
        );
        // An agent that does not offer the default keeps its own current value.
        let older = on("codex", mode("agent", &["read-only", "agent"]));
        assert_eq!(member_session(&json!({}), &older), json!({}));
        // The agents the app sees carry the same default, so the employee editor selects it.
        let mut shown = codex.options.clone().unwrap();
        mark_defaults(&mut shown, AgentKind::Codex);
        assert_eq!(shown["controls"][0]["default"], "agent-full-access");
        let mut shown = older.options.clone().unwrap();
        mark_defaults(&mut shown, AgentKind::Codex);
        assert_eq!(shown["controls"][0]["default"], "agent");
    }
}
