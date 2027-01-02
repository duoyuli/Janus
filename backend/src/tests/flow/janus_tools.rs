//! The `janus` server's tools as each session gets them: a goal's board (`janus_runs::board`)
//! with the memory tools and the artifacts, a Solo's own (`janus_solos::tools`); what
//! `initialize` says of them; and the languages they are described in. Goal runs serve their
//! sessions' tools and the Solos theirs; a goal's list has the project memory's, which only the
//! service puts beside it, so these are the service's tests.

use crate::app::{App, test_app};
use janus_agents::kinds::{AgentKind, BoardWait};
use janus_base::lang::Lang;
use janus_model::record::events::EventKind;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::subtasks::SubtaskDef;
use janus_model::session::SessionKey;
use janus_model::tools::{ChatMay, Tools, Toolset};
use janus_runs::board::entries::board_entry;
use janus_runs::board::tools::LeadTool;
use janus_runs::orchestrator::Subtask;
use janus_runs::orchestrator::prompts::*;
use janus_runs::testkit::{member_with, test_run};
use janus_session::converse::{member_spec, standing_instructions, system_layer};
use janus_solos::Solos;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

/// The tools a run or a Solo of `kind` gives `seat` (`janus_runs::tools`, `SoloKind::tools`), a
/// Solo's one member proposing digital employees and dispatching work, or neither.
fn tools_of(kind: RecordKind, seat: &SessionKey, proposes: bool) -> Tools {
    match kind.solo() {
        Some(solo) => solo.tools(ChatMay { propose: proposes, dispatch: proposes }),
        None => janus_runs::tools(&test_run(2), seat),
    }
}

/// An app to list the tools of: a goal's come with the project memory's, which it asks for.
fn app(name: &str) -> Arc<App> {
    test_app(&janus_base::testkit::scratch::dir(&format!("janus-tools-{name}")))
}

/// Every tool a session of a record of `kind` with `tools` has, described in `lang`, as its server
/// lists them.
fn tool_list(app: &App, kind: RecordKind, tools: Tools, lang: Lang) -> Vec<Value> {
    match kind {
        RecordKind::Goal => app.runs.tool_list(tools, lang, &BoardWait::SHORT),
        RecordKind::Solo(_) => Solos::tool_list(tools, lang),
    }
}

/// What `initialize` says to a session of a record of `kind` with `tools`.
fn tool_instructions(kind: RecordKind, tools: Tools, lang: Lang) -> String {
    match kind {
        RecordKind::Goal => janus_runs::Runs::tool_instructions(tools, lang),
        RecordKind::Solo(_) => Solos::tool_instructions(tools, lang),
    }
}
/// Janus's rules for a collaborator lead its system layer, the person's standing rules follow,
/// and Codex gets both as developer instructions. The subtask prompt carries only the subtask.
#[test]
fn the_system_layer_holds_janus_rules_then_the_persons() {
    // The board names its tools itself (its instructions): the rules hold no tool list and no
    // skills sentence.
    let rules = collaborator_rules(Lang::En);
    assert!(
        !rules.contains("```json")
            && !rules.contains("Collaboration tools")
            && !rules.contains("janus.board_post")
            && !rules.contains("janus-skill-router"),
        "{rules}"
    );
    let say = tool_instructions(
        RecordKind::Goal,
        tools_of(RecordKind::Goal, &SessionKey::Subtask("T1".into()), false),
        Lang::En,
    );
    assert!(say.contains("- submit: ") && say.contains("- board_post: ") && say.is_ascii(), "{say}");
    assert!(rules.is_ascii(), "{rules}");
    let zh = collaborator_rules(Lang::Zh);
    assert!(zh.starts_with("你是 Janus 团队的协作者，") && !zh.contains("协作工具") && !zh.contains("```json"), "{zh}");
    // Committing, pushing and deploying follow the subtask's description, not a ban of Janus's own.
    assert!(rules.contains("Commit, push, or deploy only when your subtask's description asks for it"), "{rules}");
    assert!(!rules.contains("Do not commit"), "{rules}");
    let standing = standing_instructions(&member_with(AgentKind::Codex, "", "先运行现有测试"), Lang::En);
    let text = system_layer(&[&rules, "", &standing]);
    assert!(text.starts_with("You are a collaborator on the Janus team:"));
    assert!(text.ends_with("Employee instructions (Reviewer):\n先运行现有测试"));
    assert_eq!(system_layer(&[" ", ""]), "");
    let spec = || janus_session::acp::client::AgentSpec {
        id: "c".into(),
        kind: AgentKind::Codex,
        name: "Codex".into(),
        program: "node".into(),
        args: vec![],
        env: vec![],
        pins: vec![],
        quota: None,
        background: false,
    };
    let codex = member_spec(spec(), &member_with(AgentKind::Codex, "", ""), &text, false);
    let cfg: Value = serde_json::from_str(&codex.env[0].1).unwrap();
    assert_eq!(cfg["developer_instructions"], text);
    assert!(
        member_spec(spec(), &member_with(AgentKind::Claude, "", ""), &text, false).env.is_empty(),
        "Claude Code takes it in session/new"
    );

    let run = test_run(2);
    let def = SubtaskDef {
        id: "T1".into(),
        title: "t".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: run.hub.members()[1].id.clone(),
        max_attempts: 2,
        owns: vec![],
        critiqued: false,
        critique: None,
        continues: None,
    };
    let subtask = subtask_prompt(&run, &def, "", &[], &[], None);
    assert!(
        subtask.contains("你的子任务 T1") && !subtask.contains("```json") && !subtask.contains("janus.board_post"),
        "{subtask}"
    );
}

/// What `initialize` tells a session names every tool it lists, in both languages: the list and
/// the instructions come from the same `Tools`, so a session learns of each tool it has.
#[test]
fn the_instructions_name_every_listed_tool() {
    let app = app("instructions");
    let seats = [
        (RecordKind::Goal, SessionKey::Lead, false),
        (RecordKind::Goal, SessionKey::Subtask("T1".into()), false),
        (RecordKind::Solo(SoloKind::Loop), SessionKey::Lead, false),
        (RecordKind::Solo(SoloKind::Consolidation), SessionKey::Lead, false),
        (RecordKind::Solo(SoloKind::Chat), SessionKey::Lead, false),
        (RecordKind::Solo(SoloKind::Chat), SessionKey::Lead, true),
    ];
    for (kind, seat, proposes) in seats {
        let tools = tools_of(kind, &seat, proposes);
        for lang in [Lang::Zh, Lang::En] {
            let say = tool_instructions(kind, tools, lang);
            for tool in tool_list(&app, kind, tools, lang) {
                let name = tool["name"].as_str().unwrap();
                assert!(say.contains(name), "{kind:?} {seat:?} {lang:?}: {name} is not in\n{say}");
            }
        }
    }
    // Whoever critiques the work hands in issues, and has nothing else.
    let critic = Tools { own: Some(Toolset::Critic), memory: None, artifacts: false };
    for lang in [Lang::Zh, Lang::En] {
        let listed = tool_list(&app, RecordKind::Goal, critic, lang);
        let names: Vec<&str> = listed.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["report_issues"]);
        assert!(tool_instructions(RecordKind::Goal, critic, lang).contains("report_issues"));
    }
}

/// Each caller of the `janus` server lists its own tools, the memory tools it may use and the
/// artifacts, every name once; a chat has only the artifacts, and a collaborator and a
/// consolidation have none.
#[test]
fn each_caller_lists_its_own_tools_once() {
    let app = app("each");
    let names = |kind: RecordKind, c: Tools| -> Vec<String> {
        tool_list(&app, kind, c, Lang::Zh).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    let (lead, t1) = (SessionKey::Lead, SessionKey::Subtask("T1".into()));
    for (kind, seat) in [
        (RecordKind::Goal, &lead),
        (RecordKind::Goal, &t1),
        (RecordKind::Solo(SoloKind::Loop), &lead),
        (RecordKind::Solo(SoloKind::Consolidation), &lead),
    ] {
        let c = tools_of(kind, seat, false);
        let listed = names(kind, c);
        let unique: HashSet<&String> = listed.iter().collect();
        assert_eq!(unique.len(), listed.len(), "{c:?} lists a tool twice: {listed:?}");
        assert!(listed.iter().all(|n| !n.is_empty()), "{c:?}");
        let consolidation = kind == RecordKind::Solo(SoloKind::Consolidation);
        assert_eq!(listed.contains(&"forget".to_string()), consolidation, "{c:?}");
        assert!(listed.contains(&"recall".to_string()), "{c:?}");
        for tool in ["publish_artifact", "read_artifact"] {
            assert_eq!(listed.contains(&tool.to_string()), !consolidation && seat == &lead, "{tool}: {c:?}");
        }
    }
    assert_eq!(
        names(
            RecordKind::Solo(SoloKind::Consolidation),
            tools_of(RecordKind::Solo(SoloKind::Consolidation), &lead, false)
        ),
        ["recall", "remember", "forget"]
    );
    assert!(names(RecordKind::Goal, tools_of(RecordKind::Goal, &lead, false)).contains(&"orchestrate".to_string()));
    let member = names(RecordKind::Goal, tools_of(RecordKind::Goal, &t1, false));
    assert!(["board_post", "submit", "ask"].iter().all(|t| member.contains(&t.to_string())), "{member:?}");
    // A subtask whose id is `lead` is still a subtask: its seat says so, not its id.
    let named_lead = names(RecordKind::Goal, tools_of(RecordKind::Goal, &SessionKey::Subtask("lead".into()), false));
    assert!(named_lead.contains(&"submit".to_string()) && !named_lead.contains(&"orchestrate".to_string()));
    assert!(
        names(RecordKind::Solo(SoloKind::Loop), tools_of(RecordKind::Solo(SoloKind::Loop), &lead, false))
            .contains(&"dispatch".to_string())
    );
    let artifacts = ["publish_artifact", "read_artifact"];
    assert_eq!(
        names(RecordKind::Solo(SoloKind::Chat), tools_of(RecordKind::Solo(SoloKind::Chat), &lead, false)),
        artifacts,
        "a chat has no tools of its own"
    );
    assert_eq!(
        names(RecordKind::Solo(SoloKind::Chat), tools_of(RecordKind::Solo(SoloKind::Chat), &lead, true)),
        [
            &["list_employees", "propose_employees", "propose_tidy", "dispatch", "send", "status", "stop"][..],
            &artifacts
        ]
        .concat(),
        "nor project memory"
    );
}

/// The board speaks the run's language: every tool description and parameter description, and
/// the board entries the lead reads, come in Chinese or English.
#[test]
fn the_board_speaks_the_runs_language() {
    let app = app("languages");
    fn texts(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    match x {
                        Value::String(s) if k == "description" => out.push(s.clone()),
                        _ => texts(x, out),
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
            _ => {}
        }
    }
    let cjk = |s: &str| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    let seats = [
        (RecordKind::Goal, SessionKey::Lead, false),
        (RecordKind::Goal, SessionKey::Subtask("T1".into()), false),
        (RecordKind::Solo(SoloKind::Chat), SessionKey::Lead, true),
    ];
    for (kind, seat, proposes) in seats {
        let caller = tools_of(kind, &seat, proposes);
        for (lang, chinese) in [(Lang::Zh, true), (Lang::En, false)] {
            let mut all = vec![];
            texts(&json!(tool_list(&app, kind, caller, lang)), &mut all);
            assert!(!all.is_empty());
            for d in all.iter().filter(|d| !d.is_empty()) {
                assert_eq!(cjk(d), chinese, "{caller:?} {lang:?}: {d}");
            }
        }
    }
    let wait =
        LeadTool::Wait.definition(Lang::En, janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS, &BoardWait::SHORT);
    let about = wait["description"].as_str().unwrap();
    assert!(about.contains("which is also the most") && about.contains("pushed into your session"), "{about}");
    let amend =
        LeadTool::Amend.definition(Lang::Zh, janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS, &BoardWait::SHORT);
    assert!(amend["description"].as_str().unwrap().contains("挑错的结论不能用它改"), "{amend}");

    let mut run = test_run(2);
    run.hub.lang = Lang::En;
    let def = SubtaskDef {
        id: "T1".into(),
        title: "Parser".into(),
        description: "d".into(),
        deps: vec![],
        accept: vec!["a".into()],
        member: "m1".into(),
        max_attempts: 2,
        owns: vec![],
        critiqued: false,
        critique: None,
        continues: None,
    };
    run.hub.st.lock().unwrap().subtasks.push(Subtask::new(def, "m1".into()));
    let asked = janus_model::record::log::Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: run.hub.id.clone(),
        seq: 5,
        ts: 0,
        kind: EventKind::QuestionAsked.as_str().into(),
        actor: "m1".into(),
        to: Some("lead".into()),
        subtask: Some("T1".into()),
        attempt: Some(1),
        text: String::new(),
        data: Some(json!({ "question": "Which name?", "options": ["a", "b"] })),
    };
    let entry = board_entry(&run, &asked).unwrap();
    assert_eq!(entry, "- [Question] T1 \"Parser\" · 成员1 waits for your answer:\n  > Which name?\n  > Options: a / b");
    run.hub.lang = Lang::Zh;
    assert!(
        board_entry(&run, &asked)
            .unwrap()
            .starts_with("- [提问] T1「Parser」· 成员1 等你回答：\n  > Which name?\n  > 选项：a / b")
    );
    // The person's answer on the card reaches the lead with the note they added to the option.
    let answered = janus_model::record::log::Event {
        seq: 6,
        kind: EventKind::QuestionAnswered.as_str().into(),
        actor: "user".into(),
        to: Some("m1".into()),
        data: Some(json!({ "answer": "a", "note": "keep it short", "via": "app" })),
        ..asked
    };
    assert_eq!(
        board_entry(&run, &answered).unwrap(),
        "- [用户已回答] T1「Parser」· 成员1 的提问由用户直接回答了：a（补充：keep it short）。你不用再回答。"
    );
}
