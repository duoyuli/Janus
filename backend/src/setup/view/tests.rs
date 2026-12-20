use super::*;
use janus_agents::AgentPhase;
use janus_base::lang::Lang::{En, Zh};
use janus_base::testkit::laid_over;

/// An Agent that passed its check, with session `options`.
fn view(id: &str, kind: &str, options: Value) -> AgentView {
    janus_agents::testkit::test_view(id, kind, AgentPhase::Ok, json!({ "options": options }))
}

fn codex(options: Value) -> Value {
    json!({ "id": "cx", "kind": "codex", "auth": "chatgpt", "options": options })
}

#[test]
fn an_agents_line_says_how_it_signs_in_and_what_it_offers() {
    let kinds = janus_agents::catalog::kinds();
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
fn an_environment_reads_as_lines_and_a_template_only_adds() {
    let env = json!({ "B": "two words", "A": "x", "TOKEN": null, "Q": "'quoted'", "H": "a#b" });
    assert_eq!(env_text(&env), "A=x\nB=\"two words\"\nH=\"a#b\"\nQ=\"'quoted'\"\nTOKEN");
    assert_eq!(env_text(&Value::Null), "");
    let template = "export A=template\nexport C=new\n# a comment\n";
    assert_eq!(with_template("A=mine\n", template), "A=mine\nexport C=new");
    assert_eq!(with_template("", template), "export A=template\nexport C=new");
    assert_eq!(with_template("export C\n", template), "export C\nexport A=template", "a bare name counts as set");
    let template =
        "export ANTHROPIC_BASE_URL=https://xxx.xxx.com\nexport ANTHROPIC_AUTH_TOKEN=sk-xxx\nexport ANTHROPIC_MODEL=m";
    assert_eq!(with_template("  \n", template), template);
    let typed = "# my gateway\nANTHROPIC_AUTH_TOKEN\nexport ANTHROPIC_MODEL=mine\n";
    let once = with_template(typed, template);
    assert_eq!(
        once,
        "# my gateway\nANTHROPIC_AUTH_TOKEN\nexport ANTHROPIC_MODEL=mine\nexport ANTHROPIC_BASE_URL=https://xxx.xxx.com"
    );
    assert_eq!(with_template(&once, template), once, "twice adds nothing more");
    assert_eq!(env_name("KEY = value"), Some("KEY"));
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
fn a_sign_in_log_loses_its_colors_and_gives_its_links() {
    let (clean, urls) = login_log("\u{1b}[1;32mOpen\u{1b}[0m https://auth.example.com/x?a=1 then <https://b.example>");
    assert_eq!(clean, "Open https://auth.example.com/x?a=1 then <https://b.example>");
    assert_eq!(urls, ["https://auth.example.com/x?a=1", "https://b.example>"]);
}

#[test]
fn a_dressed_agent_carries_its_lines_and_permission_icons() {
    let mut c = json!({
        "id": "cx", "kind": "codex", "auth": "chatgpt", "phase": "logged_out", "env": { "K": "v" }, "loginLog": "\u{1b}[0mgo https://x.io",
        "options": { "controls": [{ "id": "mode", "permission": true, "name": "Mode", "options": [{ "value": "read-only", "name": "Read" }] }] },
    });
    dress_agent(&mut c, &janus_agents::catalog::kinds(), Zh);
    assert_eq!(c["envText"], "K=v");
    assert_eq!(c["loginLabel"], "ChatGPT");
    assert_eq!(c["loginLog"], "go https://x.io");
    assert_eq!(c["loginUrls"], json!(["https://x.io"]));
    assert_eq!(c["options"]["controls"][0]["options"][0]["icon"], "eye");
    let mut api = json!({ "id": "c2", "kind": "claude", "auth": "apikey", "phase": "unchecked" });
    dress_agent(&mut api, &janus_agents::catalog::kinds(), Zh);
    assert!(api["loginLabel"].is_null(), "no account sign-in");
    assert_eq!(c["pill"], json!({ "text": "未登录", "tone": "amber" }), "signing in comes before the check");
    assert_eq!(api["pill"], json!({ "text": "未检查", "tone": "gray" }));
    let mut ok = json!({ "id": "c3", "kind": "claude", "auth": "apikey", "status": "ok", "phase": "ok" });
    dress_agent(&mut ok, &janus_agents::catalog::kinds(), janus_base::lang::Lang::En);
    assert_eq!(ok["pill"], json!({ "text": "Ready", "tone": "green" }));
    assert!(c["checkNote"].as_str().unwrap().contains("检查没有完成"), "an agent never checked reads as not finished");
    let mut failed =
        json!({ "id": "c4", "name": "CX", "kind": "claude", "auth": "apikey", "status": "error", "error": "401" });
    dress_agent(&mut failed, &janus_agents::catalog::kinds(), Zh);
    assert_eq!(failed["checkNote"], "CX 检查未通过：401");
    assert_eq!(ok["checkNote"].as_str().map(|t| t.ends_with("passed the check")), Some(true));
    let mut testing = json!({ "id": "c5", "kind": "claude", "auth": "apikey", "status": "checking" });
    dress_agent(&mut testing, &janus_agents::catalog::kinds(), Zh);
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
        (l.display_initials, l.line, l.model_line)
    };
    assert_eq!(
        lines(
            json!({ "id": "dev", "name": "dev ops", "agent": "cx", "session": { "plan": true }, "prompt": "do" }),
            Zh
        ),
        ("DE".into(), "还没有填写职责 · Auto · Plan 开启 · 提示词".into(), Some("gpt-5".into()))
    );
    let reviewer = json!({ "id": "x", "name": "评审", "initials": "评", "duty": "看代码", "agent": "cx", "model": "o3", "effort": "high", "session": { "mode": "ro" } });
    assert_eq!(lines(reviewer, En), ("评".into(), "看代码 · Read · Plan Off".into(), Some("o3, high".into())));
    let (_, line, model) = lines(json!({ "id": "y", "name": "y", "agent": "" }), Zh);
    assert_eq!((line.as_str(), model), ("还没有填写职责", None));
}

#[test]
fn a_stat_line_counts_what_went_well_and_what_did_not() {
    assert_eq!(stat_line(&json!({ "subtasks": 0 }), 3, Zh), None);
    let x = json!({ "subtasks": 10, "firstPass": 7, "failed": 2, "verificationFailed": 0, "avgMinutes": 5.2 });
    assert_eq!(
        stat_line(&x, 27, Zh).unwrap(),
        "最近 27 个任务：10 个子任务 · 首次通过 70% · 失败 2 · 成功平均 5.2 分钟"
    );
    let y = json!({ "subtasks": 3, "firstPass": 1, "failed": 0, "verificationFailed": 1, "avgMinutes": 0.0 });
    assert_eq!(
        stat_line(&y, 5, En).unwrap(),
        "Last 5 runs: Subtasks: 3 · Passed first time: 33% · Verification failures: 1"
    );
}

/// The editor's draft: it may lead once bound to an Agent that runs /goal, and each control shows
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
    let open = employee_draft(&json!({ "agent": "cx", "session": {} }), &agents, Zh);
    assert_eq!(open["canLead"].as_bool(), Some(true));
    assert_eq!(open["permissions"][0]["value"], "agent-full-access");
    assert_eq!(open["others"][0]["id"], "verbose");
    assert_eq!(open["others"].as_array().map(Vec::len), Some(1), "a select with one option offers no choice");
    let chosen =
        employee_draft(&json!({ "agent": "cx", "session": { "mode": "agent", "verbose": true } }), &agents, En);
    assert_eq!(
        (chosen["permissions"][0]["value"].as_str(), chosen["others"][0]["value"].as_bool()),
        (Some("agent"), Some(true))
    );
    // Pi has no /goal: bound to it, the employee only collaborates and chats.
    let pi = [view("pi", "pi", json!({ "controls": [] }))];
    let on_pi = employee_draft(&json!({ "agent": "pi" }), &pi, Zh);
    assert_eq!(
        (on_pi["canLead"].as_bool(), on_pi["leadNote"].as_str()),
        (Some(false), Some("这个 Agent 不支持 /goal，不能担任负责人，只做协作者和对话"))
    );
    let unbound = employee_draft(&json!({ "agent": "" }), &agents, Zh);
    assert_eq!(
        (unbound["canLead"].as_bool(), unbound["leadNote"].as_str()),
        (Some(false), Some("绑定 Agent 后才能担任负责人"))
    );
    assert!(unbound["permissions"].as_array().unwrap().is_empty());
    // The tile of the draft being typed: its initials, or the first letters of its name.
    let named = employee_draft(&json!({ "agent": "", "name": "data eng", "initials": "" }), &agents, Zh);
    let given = employee_draft(&json!({ "agent": "", "name": "data eng", "initials": "数" }), &agents, Zh);
    assert_eq!((named["displayInitials"].as_str(), given["displayInitials"].as_str()), (Some("DA"), Some("数")));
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
    let out = setup(agents, vec![], vec![], Zh);
    let (cx, cc) = (&out["agents"][0], &out["agents"][1]);
    assert_eq!((cx["permLabel"].as_str(), &cx["unavailable"]), (Some("Full access"), &Value::Null));
    assert_eq!(cc["unavailable"], "Agent「Claude Code」还没通过检查");
}
