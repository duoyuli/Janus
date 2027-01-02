use super::*;
use janus_agents::AgentPhase;
use janus_base::lang::Lang::{En, Zh};
use janus_base::testkit::laid_over;

const NOBODY: &[Employee] = &[];

/// An Agent that passed its check, with session `options`.
fn view(id: &str, kind: &str, options: Value) -> AgentView {
    janus_agents::testkit::test_view(id, kind, AgentPhase::Ok, json!({ "options": options }))
}

fn codex(options: Value) -> Value {
    json!({ "id": "cx", "kind": "codex", "auth": "chatgpt", "options": options })
}

#[test]
fn an_agents_line_says_how_it_signs_in_and_what_it_offers() {
    let kinds = janus_agents::catalog::kinds(Zh);
    let kind = kinds.as_array().unwrap().iter().find(|k| k["id"] == "codex");
    assert_eq!(agent_summary(&codex(Value::Null), kind, Zh), "Codex，ChatGPT");
    let read = json!({ "model": { "options": [{}, {}], "current": "gpt" } });
    assert_eq!(agent_summary(&codex(read), kind, Zh), "Codex，ChatGPT，2 个模型，未读取权限模式");
    let none = json!({ "controls": [{ "id": "x", "permission": false }] });
    assert_eq!(agent_summary(&codex(none), kind, En), "Codex, ChatGPT, No permission modes");
    let modes = json!({ "controls": [
        { "id": "mode", "permission": true, "name": "Mode", "options": [{ "name": "Ask" }, { "name": "Full" }] },
        { "id": "plan", "permission": true, "type": "boolean", "name": "Plan" },
    ] });
    assert_eq!(agent_summary(&codex(modes), kind, Zh), "Codex，ChatGPT，Ask / Full；Plan");
    let mut api = codex(Value::Null);
    api["auth"] = json!("apikey");
    assert_eq!(agent_summary(&api, kind, En), "Codex, Custom API");
}

#[test]
fn a_check_lists_its_steps_and_while_it_runs_the_ones_to_come() {
    assert!(check_steps(&json!({ "check": [] }), Zh).is_empty(), "nothing before a check");
    let c = json!({ "status": "checking", "check": [
        { "step": "运行组件", "ok": true, "detail": "已安装 1.0" },
        { "step": "凭据", "ok": null, "detail": "…" },
    ] });
    let steps = check_steps(&c, En);
    let states: Vec<_> = steps.iter().map(|s| (s["step"].as_str().unwrap(), s["state"].as_str().unwrap())).collect();
    assert_eq!(
        states,
        [
            ("Runtime", "ok"),
            ("Launch Command", "pending"),
            ("Credentials", "running"),
            ("Start Agent", "pending"),
            ("Open Session", "pending"),
            ("Trial Run", "pending")
        ]
    );
    assert_eq!(steps[0]["detail"], "已安装 1.0");
    let done = json!({ "status": "error", "check": [{ "step": "启动命令", "ok": false, "detail": "没找到" }] });
    let steps = check_steps(&done, Zh);
    assert_eq!(steps.len(), 1, "a finished check lists only what it recorded");
    assert_eq!((steps[0]["step"].as_str(), steps[0]["state"].as_str()), (Some("启动命令"), Some("failed")));
}

#[test]
fn a_permission_choice_gets_an_icon_by_what_it_says() {
    let icon = |v: &str, n: &str| permission_icon(&json!({ "value": v, "name": n }));
    assert_eq!(icon("read-only", "Read Only"), ("eye", false));
    assert_eq!(icon("danger-full-access", "Full access"), ("exclamationmark.shield", true));
    assert_eq!(icon("bypassPermissions", "Bypass"), ("exclamationmark.shield", true));
    assert_eq!(icon("acceptEdits", "Accept edits"), ("pencil", false));
    assert_eq!(icon("default", "Ask"), ("checkmark.shield", false));
}

#[test]
fn a_dressed_agent_carries_its_lines_and_permission_icons() {
    let mut c = json!({
        "id": "cx", "kind": "codex", "auth": "chatgpt", "phase": "logged_out", "env": { "K": "v" },
        "options": { "controls": [{ "id": "mode", "permission": true, "name": "Mode", "options": [{ "value": "read-only", "name": "Read" }] }] },
    });
    dress_agent(&mut c, &janus_agents::catalog::kinds(Zh), Zh);
    assert_eq!(c["envText"], "K=v");
    assert_eq!(c["loginLabel"], "ChatGPT");
    assert_eq!(c["options"]["controls"][0]["options"][0]["icon"], "eye");
    let mut api = json!({ "id": "c2", "kind": "claude", "auth": "apikey", "phase": "unchecked" });
    dress_agent(&mut api, &janus_agents::catalog::kinds(Zh), Zh);
    assert!(api["loginLabel"].is_null(), "no account sign-in");
    assert_eq!(c["pill"], json!({ "text": "未登录", "tone": "amber" }), "signing in comes before the check");
    assert_eq!(api["pill"], json!({ "text": "未检查", "tone": "gray" }));
    let mut ok = json!({ "id": "c3", "kind": "claude", "auth": "apikey", "status": "ok", "phase": "ok" });
    dress_agent(&mut ok, &janus_agents::catalog::kinds(janus_base::lang::Lang::En), janus_base::lang::Lang::En);
    assert_eq!(ok["pill"], json!({ "text": "Ready", "tone": "green" }));
    assert!(c["checkNote"].as_str().unwrap().contains("检查没有完成"), "an agent never checked reads as not finished");
    let mut failed =
        json!({ "id": "c4", "name": "CX", "kind": "claude", "auth": "apikey", "status": "error", "error": "401" });
    dress_agent(&mut failed, &janus_agents::catalog::kinds(Zh), Zh);
    assert_eq!(failed["checkNote"], "CX 检查未通过：401");
    assert_eq!(ok["checkNote"].as_str().map(|t| t.ends_with("passed the check")), Some(true));
    // Its sign-in refused since the check passed: the card says so, and what to do.
    let mut expired = json!({ "id": "c6", "name": "CX", "kind": "codex", "auth": "chatgpt", "status": "ok", "phase": "ok",
        "signedOutAt": 5, "outOfQuotaAt": 4 });
    dress_agent(&mut expired, &janus_agents::catalog::kinds(Zh), Zh);
    assert_eq!(expired["pill"], json!({ "text": "登录失效", "tone": "amber" }));
    assert!(expired["problem"]["fix"].as_str().unwrap().contains("重新登录"));
    assert!(ok["problem"].is_null());
    let mut testing = json!({ "id": "c5", "kind": "claude", "auth": "apikey", "status": "checking" });
    dress_agent(&mut testing, &janus_agents::catalog::kinds(Zh), Zh);
    assert!(testing["checkNote"].is_null(), "nothing to say while it runs");
}

#[test]
fn a_digital_employees_lines_say_what_it_does_and_runs_on() {
    let agents = vec![view(
        "cx",
        "codex",
        json!({
            "model": { "current": "gpt-5" },
            "controls": [
                { "id": "mode", "permission": true, "default": "auto", "options": [{ "value": "auto", "name": "Auto" }, { "value": "ro", "name": "Read" }] },
                { "id": "plan", "permission": true, "type": "boolean", "default": false, "name": "Plan" },
            ],
        }),
    )];
    let lines = |employee: Value, lang| {
        let l = employee_lines(&laid_over(employee), &agents, lang);
        (l.line, l.model_line)
    };
    assert_eq!(
        lines(
            json!({ "id": "dev", "name": "dev ops", "agent": "cx", "session": { "plan": true }, "prompt": "do" }),
            Zh
        ),
        ("还没有填写职责 · Auto · Plan 开启 · 提示词".into(), Some("gpt-5".into()))
    );
    let reviewer = json!({ "id": "x", "name": "评审", "duty": "看代码", "agent": "cx", "model": "o3", "effort": "high", "session": { "mode": "ro" } });
    assert_eq!(lines(reviewer, En), ("看代码 · Read · Plan Off".into(), Some("o3, high".into())));
    let (line, model) = lines(json!({ "id": "y", "name": "y", "agent": "" }), Zh);
    assert_eq!((line.as_str(), model), ("还没有填写职责", None));
}

/// The editor's draft: it may lead once bound to an Agent of a kind that can, and each control shows
/// the draft's value or, left open, the default the server marks (Codex: Full access), not the
/// agent's current mode.
#[test]
fn a_draft_shows_its_controls_and_whether_it_may_lead() {
    let agents = vec![view(
        "cx",
        "codex",
        json!({ "controls": [
        { "id": "mode", "type": "select", "permission": true, "current": "agent", "default": "agent-full-access",
          "options": [{ "value": "agent" }, { "value": "agent-full-access" }] },
        { "id": "verbose", "type": "boolean", "permission": false, "default": false },
        // Codex's Collaboration mode, Plan taken out: nothing left to choose.
        { "id": "collaboration_mode", "type": "select", "permission": false, "current": "default",
          "options": [{ "value": "default" }] },
    ] }),
    )];
    let open = employee_draft(&json!({ "agent": "cx", "session": {} }), &agents, NOBODY, Zh);
    assert_eq!(open["canLead"].as_bool(), Some(true));
    assert_eq!(open["permissions"][0]["value"], "agent-full-access");
    assert_eq!(open["others"][0]["id"], "verbose");
    assert_eq!(open["others"].as_array().map(Vec::len), Some(1), "a select with one option offers no choice");
    let chosen =
        employee_draft(&json!({ "agent": "cx", "session": { "mode": "agent", "verbose": true } }), &agents, NOBODY, En);
    assert_eq!(
        (chosen["permissions"][0]["value"].as_str(), chosen["others"][0]["value"].as_bool()),
        (Some("agent"), Some(true))
    );
    // Bound to an Agent that cannot lead, the employee collaborates, chats and watches.
    for (kind, name) in [("pi", "Pi"), ("opencode", "OpenCode")] {
        let agent = [view("a", kind, json!({ "controls": [] }))];
        let draft = employee_draft(&json!({ "agent": "a" }), &agent, NOBODY, Zh);
        let note = format!("{name} 不能担任负责人，可以做协作者、对话和值班");
        assert_eq!((draft["canLead"].as_bool(), draft["leadNote"].as_str()), (Some(false), Some(note.as_str())));
    }
    let unbound = employee_draft(&json!({ "agent": "" }), &agents, NOBODY, Zh);
    assert_eq!(
        (unbound["canLead"].as_bool(), unbound["leadNote"].as_str()),
        (Some(false), Some("绑定 Agent 后才能担任负责人"))
    );
    assert!(unbound["permissions"].as_array().unwrap().is_empty());
}

/// Each Agent says what a chat with it itself runs on (its default permissions) and, when it
/// cannot run, why.
#[test]
fn an_agent_says_how_a_chat_with_it_runs() {
    let mode = json!({ "id": "mode", "name": "Mode", "permission": true, "default": "full",
                       "options": [{ "value": "full", "name": "Full access" }, { "value": "ro", "name": "Read" }] });
    let agents = vec![
        janus_agents::testkit::test_view(
            "cx",
            "codex",
            AgentPhase::Ok,
            json!({ "name": "Codex", "options": { "controls": [mode] } }),
        ),
        janus_agents::testkit::test_view("cc", "claude", AgentPhase::Unchecked, json!({ "name": "Claude Code" })),
    ];
    let out = setup(agents, vec![], |_| (Usage::default(), None), vec![], vec![], Zh);
    let (cx, cc) = (&out["agents"][0], &out["agents"][1]);
    assert_eq!((cx["permLabel"].as_str(), &cx["unavailable"]), (Some("Full access"), &Value::Null));
    assert_eq!(cc["unavailable"], "Agent「Claude Code」还没检查过");
}

/// Who can lead is said once, in the order they take over a team with no lead: a digital employee
/// marked for it before the Agents themselves, and no one archived.
#[test]
fn a_digital_employee_leads_before_an_agent_itself() {
    let view = |id: &str, kind: &str| janus_agents::testkit::test_view(id, kind, AgentPhase::Ok, json!({}));
    let agents = vec![view("cx", "codex"), view("pi", "pi")];
    let employees: Vec<EmployeeView> = [
        json!({ "id": "dev", "agent": "cx" }),
        json!({ "id": "pm", "agent": "cx", "lead": true }),
        json!({ "id": "was", "agent": "cx", "lead": true, "archivedAt": 1 }),
    ]
    .into_iter()
    .map(|e| EmployeeView {
        employee: laid_over(e),
        seed_updates: Default::default(),
        other_name: None,
        hue: Default::default(),
        fixed: false,
    })
    .collect();
    let out = setup(agents, employees, |_| (Usage::default(), None), vec![], vec![], Zh);
    assert_eq!(out["leads"], json!([{ "employee": "pm" }, { "agent": "cx" }]));
    // Whoever cannot says why.
    let note = |list: &str, i: usize| out[list][i]["leadNote"].as_str().unwrap_or_default().to_string();
    assert!(note("employees", 0).contains("没有开启「可以担任负责人」"), "{}", out["employees"]);
    assert_eq!((note("employees", 1), note("agents", 0)), (String::new(), String::new()));
    assert!(note("agents", 1).contains("不能担任负责人，可以换成"), "{}", out["agents"]);
    assert_eq!(
        (&out["agents"][0]["duty"], &out["agents"][1]["duty"]),
        (&json!("Agent 本身，不带额外指令"), &json!("Agent 本身，不能当负责人"))
    );
}

/// Those most at work lately come first, in the list and in each group, whoever is in no preset
/// says so, and who leads by default stays in the order they were made.
#[test]
fn those_most_at_work_come_first() {
    let agents = vec![janus_agents::testkit::test_view("cx", "codex", AgentPhase::Ok, json!({}))];
    let employees: Vec<EmployeeView> = [
        json!({ "id": "new", "agent": "cx", "lead": true }),
        json!({ "id": "some", "agent": "cx", "group": "做事" }),
        json!({ "id": "was", "agent": "cx", "archivedAt": 1 }),
        json!({ "id": "most", "agent": "cx", "group": "做事", "lead": true }),
        json!({ "id": "newer", "agent": "cx" }),
    ]
    .into_iter()
    .map(|e| EmployeeView {
        employee: laid_over(e),
        seed_updates: Default::default(),
        other_name: None,
        hue: Default::default(),
        fixed: false,
    })
    .collect();
    let use_of = |e: &Employee| {
        let runs30 = match e.id.as_str() {
            "most" => 9,
            "some" => 2,
            _ => 0,
        };
        (Usage { runs30, ..Usage::default() }, None)
    };
    let preset: Preset = serde_json::from_value(json!({
        "id": "p", "name": "两个人", "seats": [{ "employee": "most" }, { "employee": "new" }], "lead": { "employee": "most" },
    }))
    .unwrap();
    let out = setup(agents, employees, use_of, vec![], vec![preset], Zh);
    let of =
        |key: &str| -> Vec<Value> { out["employees"].as_array().unwrap().iter().map(|e| e[key].clone()).collect() };
    assert_eq!(json!(of("id")), json!(["most", "some", "new", "was", "newer"]));
    assert_eq!(json!(of("spare")), json!([false, true, false, false, true]), "an archived one is not to be put in one");
    assert_eq!(out["employeeGroups"][0]["employees"], json!(["most", "some"]));
    assert_eq!(out["employeeGroups"][1]["employees"], json!(["new", "newer"]));
    assert_eq!(out["leads"], json!([{ "employee": "new" }, { "employee": "most" }, { "agent": "cx" }]));
}

/// The card's note follows the phase: a sign-in under way, signed out, never checked; the check's
/// own steps and failure say the rest.
#[test]
fn an_agents_card_says_what_its_phase_needs() {
    let kinds = janus_agents::catalog::kinds(Zh);
    let note = |phase: &str, lang| {
        let mut c =
            json!({ "id": "cx", "kind": "codex", "auth": "chatgpt", "phase": phase, "login": { "state": "done" } });
        dress_agent(&mut c, &kinds, lang);
        c["phaseNote"].as_str().map(str::to_string)
    };
    assert_eq!(note("logging_in", Zh).as_deref(), Some("在浏览器里登录 ChatGPT，完成后自动检查。最多等 10 分钟。"));
    assert_eq!(note("logged_out", En).as_deref(), Some("Not signed in to ChatGPT."));
    assert_eq!(note("unchecked", Zh).as_deref(), Some("还没有检查配置，读到模型后才能给数字员工使用。"));
    for quiet in ["checking", "ok", "error"] {
        assert_eq!(note(quiet, Zh), None, "{quiet}: the steps or the failure say it");
    }
}

/// A sign-in that came to nothing says how: in place of "not signed in" when there is no account yet,
/// beside the agent's own state when an earlier sign-in still stands. While one is under way there is
/// nothing to start.
#[test]
fn an_agents_card_says_how_its_sign_in_ended() {
    let kinds = janus_agents::catalog::kinds(Zh);
    let dressed = |phase: &str, login: Value, lang| {
        let mut c = json!({ "id": "cx", "kind": "codex", "auth": "chatgpt", "phase": phase, "login": login, "loggedIn": phase == "ok" });
        dress_agent(&mut c, &kinds, lang);
        c
    };
    let failed = json!({ "state": "failed", "at": 1, "error": "登录程序以退出码 1 结束" });
    let said = [
        (json!({ "state": "cancelled", "at": 1 }), "已取消登录 ChatGPT，需要时再登录。"),
        (failed, "没能登录 ChatGPT：登录程序以退出码 1 结束。可以再试一次。"),
        (json!({ "state": "timeout", "at": 1 }), "10 分钟内没有在浏览器里登录 ChatGPT，已经停下。可以再试一次。"),
    ];
    for (login, says) in said {
        let out = dressed("logged_out", login.clone(), Zh);
        assert_eq!((&out["phaseNote"], &out["loginNote"]), (&json!(says), &Value::Null));
        let still = dressed("ok", login, Zh);
        assert_eq!((&still["phaseNote"], &still["loginNote"]), (&Value::Null, &json!(says)));
        assert_eq!(still["loginLine"]["menu"], "重新登录 ChatGPT");
    }
    let running = dressed("logging_in", json!({ "state": "running", "at": 1 }), En);
    assert_eq!(running["loginLine"], json!({ "text": "Signing in in the browser.", "button": null, "menu": null }));
}

/// Deleting an Agent names the digital employees it leaves without one; none, nothing to say.
#[test]
fn deleting_an_agent_names_the_employees_on_it() {
    let employees: Vec<Employee> = [("a", "前端", "cx"), ("b", "评审", "cc"), ("c", "后端", "cx")]
        .iter()
        .map(|(id, name, agent)| laid_over(json!({ "id": id, "name": name, "agent": agent })))
        .collect();
    assert_eq!(
        delete_note("cx", &employees, Zh).as_deref(),
        Some("这些数字员工正在使用它，删除后会变成未绑定，需要重新选择 Agent：前端、后端")
    );
    assert_eq!(
        delete_note("cc", &employees, En).as_deref(),
        Some("Deleting this Agent removes it from these digital employees. Assign them another Agent: 评审")
    );
    assert_eq!(delete_note("pi", &employees, Zh), None);
}

/// The editors' lines about a check follow it: reading, failed, never run; gone once the check
/// read what they stand in for. The sign-in line follows whether the account is signed in.
#[test]
fn the_editors_lines_follow_the_check_and_the_sign_in() {
    let kinds = janus_agents::catalog::kinds(Zh);
    let dressed = |extra: Value, lang| {
        let mut c = json!({ "id": "cx", "name": "CX", "kind": "codex", "auth": "chatgpt", "phase": "ok" });
        for (k, v) in extra.as_object().unwrap() {
            c[k] = v.clone();
        }
        dress_agent(&mut c, &kinds, lang);
        c
    };
    let hint = |c: &Value, key: &str| (c[key]["text"].as_str().map(str::to_string), c[key]["check"].as_bool());
    let checking = dressed(json!({ "status": "checking" }), Zh);
    assert_eq!(hint(&checking, "modelsHint"), (Some("读取模型中…".into()), Some(false)));
    assert_eq!(hint(&checking, "permissionsHint"), (Some("正在检查 CX，读取它的权限模式…".into()), Some(false)));
    assert_eq!(hint(&checking, "checkHint"), (Some("检查中…".into()), Some(false)));
    let failed = dressed(json!({ "status": "error" }), En);
    assert_eq!(hint(&failed, "modelsHint"), (Some("Check failed · Check again".into()), Some(true)));
    assert_eq!(failed["permissionsHint"]["tone"], "amber", "not read yet: a check reads them");
    assert_eq!(hint(&failed, "checkHint"), (Some("Check Again".into()), Some(true)));
    let never = dressed(json!({ "status": "unchecked" }), Zh);
    assert_eq!(hint(&never, "modelsHint"), (Some("检查 Agent 以读取模型".into()), Some(true)));
    let read = dressed(
        json!({ "status": "ok", "options": { "model": { "options": [{ "value": "gpt" }] }, "controls": [] } }),
        Zh,
    );
    assert!(read["modelsHint"].is_null() && read["permissionsHint"].is_null(), "the check read them");
    // Grok takes its permission mode as a session opens: each says what it does, and since when one counts.
    let mut options = json!({ "controls": [] });
    janus_agents::session_options::add_opening_mode(&mut options, janus_agents::kinds::AgentKind::Grok, &Value::Null);
    let grok = dressed(json!({ "kind": "grok", "status": "ok", "options": options }), En);
    assert_eq!(hint(&grok, "permissionsHint").1, Some(false));
    assert!(grok["permissionsHint"]["text"].as_str().unwrap().contains("in new sessions"));
    let modes = grok["options"]["controls"][0]["options"].as_array().unwrap();
    assert_eq!(modes[0]["desc"], "Asks for approval before it runs a tool, except for commands it considers safe.");
    assert_eq!(modes.iter().map(|m| m["widens"].as_bool().unwrap()).collect::<Vec<_>>(), [false, false, true]);
    // Antigravity's own modes keep what it says of them; the one beside them is marked as what it is, the default.
    let modes = json!([{ "value": "default", "name": "Default", "desc": "Ask before edits." }, { "value": "auto", "name": "Auto", "desc": "" }]);
    let mut options = json!({ "mode": { "id": "mode", "current": "default", "options": modes }, "controls": [{ "id": "mode",
        "name": "Mode", "category": "mode", "type": "select", "via": "config", "current": "default", "permission": true, "options": modes }] });
    janus_agents::session_options::offer_opening_modes(&mut options, janus_agents::kinds::AgentKind::Antigravity);
    janus_agents::session_options::mark_defaults(&mut options, janus_agents::kinds::AgentKind::Antigravity);
    let antigravity = dressed(json!({ "kind": "antigravity", "status": "ok", "options": options }), Zh);
    let control = &antigravity["options"]["controls"][0];
    let modes = control["options"].as_array().unwrap();
    assert_eq!(control["default"], "skip-permissions");
    assert_eq!(
        (&modes[0]["desc"], &modes[2]["desc"]),
        (&json!("Ask before edits."), &json!("工具直接执行，不请求批准。"))
    );
    assert_eq!(modes.iter().map(|m| m["widens"].as_bool().unwrap()).collect::<Vec<_>>(), [false, false, true]);
    assert!(antigravity["permissionsHint"]["text"].as_str().unwrap().contains("新开的会话"));
    assert_eq!(never["loginLine"]["text"], "还没有登录。");
    assert_eq!(
        (never["loginLine"]["button"].as_str(), never["loginLine"]["menu"].as_str()),
        (Some("现在登录"), Some("登录 ChatGPT"))
    );
    let signed = dressed(json!({ "loggedIn": true }), Zh);
    assert_eq!(
        (signed["loginLine"]["text"].as_str(), signed["loginLine"]["menu"].as_str()),
        (Some("已登录 ChatGPT。"), Some("重新登录 ChatGPT"))
    );
    let mut api = json!({ "id": "c2", "kind": "claude", "auth": "apikey", "phase": "ok" });
    dress_agent(&mut api, &kinds, Zh);
    assert!(api["loginLine"].is_null(), "no account sign-in");
}

/// The draft is told of someone who already does much the same; with a duty of its own, of no one.
#[test]
fn a_draft_is_told_of_someone_like_it() {
    let dev = Employee {
        id: "dev".into(),
        name: "顾远".into(),
        duty: "写方案、写代码、补测试".into(),
        ..Employee::default()
    };
    let draft = |duty: &str| employee_draft(&json!({ "agent": "", "duty": duty }), &[], std::slice::from_ref(&dev), Zh);
    assert_eq!(
        draft("写前端代码、补测试")["similar"],
        json!({ "id": "dev", "name": "顾远", "duty": "写方案、写代码、补测试", "line": "和「顾远」很像：写方案、写代码、补测试" })
    );
    assert!(draft("中英互译").as_object().unwrap()["similar"].is_null());
}

/// Signing in to an account the whole Mac shares says what it changes before it starts, and gives
/// the app what to ask; an account of the agent's own asks nothing.
#[test]
fn a_shared_account_says_what_signing_in_changes() {
    let kinds = janus_agents::catalog::kinds(Zh);
    let dressed = |kind: &str, phase: &str, lang: Lang| {
        let mut c = json!({ "id": "x", "kind": kind, "auth": "account", "phase": phase, "loggedIn": phase == "ok" });
        dress_agent(&mut c, &kinds, lang);
        c
    };
    let out = dressed("antigravity", "logged_out", Lang::Zh);
    let changes = janus_base::here!(
        "登录会改变这台 Mac 上 Antigravity 当前的账号，所有 Antigravity Agent 一起变（用 API Key 的除外）。"
    );
    assert_eq!(out["phaseNote"], format!("还没有登录 Google 账号。{changes}"));
    assert_eq!(out["loginLine"]["confirm"], json!({ "title": "登录 Google 账号？", "text": changes, "ok": "登录" }));
    let again = dressed("antigravity", "ok", Lang::En);
    assert_eq!(again["loginLine"]["menu"], "Sign In Again to Google Account");
    assert_eq!(again["loginLine"]["confirm"]["title"], "Sign in to Google Account?");
    assert!(again["phaseNote"].is_null());
    for kind in ["claude", "grok"] {
        let own = dressed(kind, "logged_out", Lang::Zh);
        assert!(own["loginLine"]["menu"].is_string() && own["loginLine"].get("confirm").is_none(), "{own}");
    }
}
