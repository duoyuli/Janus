//! Flow tests of chats with one digital employee (`Solos::create_chat`,
//! docs/domains/20261120-chats.md).

use super::*;
use janus_kernel::records::RecordsDb;
use janus_library::employee::history::Editor;
use janus_library::employee::history::store::EmployeeHistoryDb;
use janus_model::employee::file::EmployeeFile;
use janus_model::record::{RecordKind, SoloKind};
use janus_session::action::ActionReply;
use janus_solos::chat::NewChat;

pub(super) fn replied(evs: &[Event], text: &str) -> bool {
    evs.iter().any(|e| e.kind.as_str() == "member.message" && e.text.contains(&format!("回复：{text}")))
}

/// A command server in the library, so sessions get the library router (`janus-tools`).
pub(super) async fn with_library_server(h: &Harness) {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_mcp.py");
    let config = json!({ "mcpServers": { "probe": { "command": "python3", "args": [script] } } });
    h.app.library.import_mcp_config(&config.to_string()).await.unwrap();
}

/// Start a chat with `employee` and send it `text` once its session is open, as the app does.
pub(super) async fn chat(h: &Harness, employee: &str, text: &str) -> String {
    let id = h.app.solos.create_chat(NewChat { employee: employee.into(), ..NewChat::default() }).await.unwrap();
    act(h, &id, json!({ "type": "message", "member": "lead", "text": text }));
    id
}

/// A chat is a run of its own kind: its session opens right away with the system layer and waits
/// for the person; the chosen employee answers in it, works in a fresh directory under Janus home,
/// has no board (only the artifacts on `janus`), and takes the next message in the same session. The first message titles it.
/// Goals and chats are listed apart.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_talks_with_one_employee_in_its_own_directory() {
    let h = harness("chat", &[("lead", false), ("m1", true)], json!({}));
    with_library_server(&h).await;
    let id = h.app.solos.create_chat(NewChat { employee: "m1".into(), ..NewChat::default() }).await.unwrap();
    wait_until(&h.app, &id, "the session waiting for the person", |evs| {
        evs.iter().any(|e| {
            e.kind.as_str() == "member.status" && e.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input")
        })
    })
    .await;
    assert!(h.calls().contains("chat session"), "the session opens before anything is said");
    assert!(!has(&events(&h.app, &id), "member.message"), "the agent says nothing before the person writes");
    assert_eq!(
        serde_json::to_value(h.app.k.db.record(&id).unwrap().unwrap()).unwrap()["goal"],
        "",
        "untitled until the first message"
    );

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "你好\n第二行" }));
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    assert!(
        events(&h.app, &id)
            .iter()
            .any(|e| e.kind.as_str() == "message.routed" && e.data.as_ref().is_some_and(|d| d["delivery"] == "prompt")),
        "the first message is a turn of the open session"
    );
    let row = serde_json::to_value(h.app.k.db.record(&id).unwrap().unwrap()).unwrap();
    assert_eq!(row["goal"], "你好\n第二行", "the first message titles the chat");
    assert_eq!(row["kind"], "chat");
    assert_eq!(row["status"], "running", "the session is open");
    let dir = RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id).work.canonicalize().unwrap();
    assert_eq!(row["workdir"], json!(dir), "the chat works in its own directory under Janus home");
    assert!(
        dir.starts_with(h.app.k.cfg.layout.home().join("work/chats").canonicalize().unwrap()),
        "apart from the runs"
    );
    let members = row["snapshot"]["members"].as_array().unwrap();
    assert_eq!(members.len(), 1, "the employee is the only member");
    assert_eq!(members[0]["employee"], "m1");
    let log = h.calls();
    assert!(
        log.contains(&format!("chat session {}", dir.display())),
        "the session works in the chat's directory: {log}"
    );
    assert!(!log.contains("janus-collaboration"), "Janus adds no instructions of its own to a chat: {log}");
    assert!(
        !events(&h.app, &id)
            .iter()
            .any(|e| e.kind.as_str() == "session.prompt"
                && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration")),
        "only the employee's own instructions go into the system layer"
    );
    let mcp = log.lines().find(|l| l.starts_with("mcp ")).unwrap();
    assert!(mcp.contains("\"name\": \"janus\""), "a chat reaches janus for its artifacts: {mcp}");
    assert!(mcp.contains(janus_library::MCP_ROUTER), "the library still reaches it: {mcp}");

    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "第二条" }));
    wait_until(&h.app, &id, "the second reply", |e| replied(e, "第二条")).await;
    assert_eq!(log.matches("chat session").count(), h.calls().matches("chat session").count(), "the same session");
    assert_eq!(
        serde_json::to_value(h.app.k.db.record(&id).unwrap().unwrap()).unwrap()["goal"],
        "你好\n第二行",
        "later messages keep the title"
    );
    assert!(
        events(&h.app, &id).iter().any(|e| e.kind.as_str() == "member.status"
            && e.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input")),
        "after each turn the session waits for the person"
    );

    let goals = h.app.k.db.records(RecordKind::Goal).unwrap();
    let chats = h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap();
    assert!(!goals.iter().any(|r| r.id == id), "a chat is not on a team's list");
    assert!(chats.iter().any(|r| r.id == id));
    assert!(
        events(&h.app, &id).iter().all(|e| e.owner == janus_model::record::LogOwner::Solo),
        "a chat's events are in a Solo's log"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The token a chat's agent gets (read from the URL its session opened with, as the agent reads
/// it) is valid for its library router and for the artifacts on `janus`, and no more: a chat has no
/// board to orchestrate on, and no team memory.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_agent_cannot_reach_a_board() {
    let h = harness("chat-board", &[("lead", false), ("m1", true)], json!({}));
    with_library_server(&h).await;
    let c = tool_chat(&h, false).await;
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    assert!(
        h.app.mcp_tools(LogOwner::Solo, &c.id, &c.token, &c.seat, list.clone()).await.is_ok(),
        "the router takes its own token"
    );
    let tools = h.app.mcp(LogOwner::Solo, &c.id, &c.token, &c.seat, list).await.unwrap().unwrap();
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["publish_artifact", "edit_artifact", "list_artifacts", "read_artifact"]);
    for other in ["orchestrate", "board", "recall", "propose_employees"] {
        let (text, err) = c.call(other, json!({ "subtasks": [] })).await;
        assert!(err && text.contains("没有这个工具"), "{other}: {text}");
    }
    assert!(!has(&events(&h.app, &c.id), "orchestration.accepted"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat whose digital employee proposes digital employees reaches `janus` with that one tool,
/// through the URL its session opened with. What it proposes is checked and waits for the person:
/// they create the ones they pick on one agent, or none; each proposal is acted on once, and a
/// newer one replaces it. Nothing it proposes may itself propose.
#[tokio::test(flavor = "multi_thread")]
async fn a_hiring_chat_proposes_employees_the_person_creates() {
    let h = harness("chat-hire", &[("lead", false), ("m1", true)], json!({}));
    let hc = tool_chat(&h, true).await;
    let (id, token, seat) = (hc.id.clone(), hc.token.clone(), hc.seat.clone());
    let call = |name: &'static str, args: Value| hc.call(name, args);
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let tools = h.app.mcp(LogOwner::Solo, &id, &token, &seat, list).await.unwrap().unwrap();
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["list_employees", "propose_employees", "publish_artifact", "edit_artifact", "list_artifacts", "read_artifact"]
    );
    for other in ["orchestrate", "recall"] {
        let (text, err) = call(other, json!({})).await;
        assert!(err && text.contains("没有这个工具"), "{other}: {text}");
    }
    let (text, err) = call("propose_employees", json!({ "employees": [{ "name": "审核员", "duty": "审合同" }] })).await;
    assert!(err && text.contains("第 1 位：没有指令正文"), "{text}");
    assert!(h.app.solos.open_proposal(&id).unwrap().is_none(), "a refused proposal is not on record");

    let employee = |name: &str, lead: bool| json!({ "name": name, "duty": format!("{name}的活"), "group": "律所", "color": "#11845a", "initials": "审", "lead": lead, "instructions": format!("你是{name}。") });
    let (text, err) =
        call("propose_employees", json!({ "employees": [employee("合伙人", true), employee("m1", false)] })).await;
    assert!(!err && text.contains("已交给用户：新建 2 位"), "{text}");
    let open = h.app.solos.open_proposal(&id).unwrap().unwrap();
    let numbers: Vec<&str> = open.employees.iter().map(|r| r.n.as_str()).collect();
    assert_eq!(numbers, ["1", "2"]);
    assert_eq!(open.employees[1].existing.as_deref(), Some("m1"), "a taken name is marked");

    // Replaced before the person acts: the earlier one can no longer be acted on. This time the
    // partner comes with a reason.
    let mut partner = employee("合伙人", true);
    partner["reason"] = json!("律所要有人牵头");
    let (_, err) = call("propose_employees", json!({ "employees": [partner, employee("律师", false)] })).await;
    assert!(!err);
    let newer = h.app.solos.open_proposal(&id).unwrap().unwrap();
    assert!(newer.proposal > open.proposal);
    // Listed in groups as the settings list digital employees, by number.
    let groups: Vec<(String, String, Vec<String>)> =
        newer.groups(janus_base::lang::Lang::Zh).into_iter().map(|g| (g.group, g.title, g.employees)).collect();
    assert_eq!(groups, [("律所".to_string(), "律所".to_string(), vec!["1".to_string(), "2".to_string()])]);
    let none = HashMap::new();
    assert!(
        h.app.solos.create_proposed(&id, open.proposal, &["1".into()], &none, "fake").is_err(),
        "a replaced proposal"
    );
    assert!(
        h.app.solos.create_proposed(&id, newer.proposal, &["3".into()], &none, "fake").is_err(),
        "no third employee"
    );

    // The person's changes are checked as the proposal was: one that does not pass, or one to an
    // employee not in it, creates nobody.
    let proposed = |n: usize| newer.employees[n].employee.clone();
    let blank = HashMap::from([("1".to_string(), EmployeeFile { prompt: " ".into(), ..proposed(0) })]);
    let err = h.app.solos.create_proposed(&id, newer.proposal, &["1".into()], &blank, "fake").unwrap_err().to_string();
    assert!(err.contains("第 1 位：没有指令正文"), "{err}");
    let stray = HashMap::from([("7".to_string(), proposed(0))]);
    assert!(
        h.app.solos.create_proposed(&id, newer.proposal, &["1".into()], &stray, "fake").is_err(),
        "no seventh employee"
    );
    let unticked = HashMap::from([("2".to_string(), EmployeeFile { prompt: String::new(), ..proposed(1) })]);
    let err =
        h.app.solos.create_proposed(&id, newer.proposal, &["1".into()], &unticked, "fake").unwrap_err().to_string();
    assert!(err.contains("第 2 位：没有指令正文"), "a change to someone left unticked is checked too: {err}");
    let err = h.app.solos.create_proposed(&id, newer.proposal, &[], &none, "fake").unwrap_err().to_string();
    assert!(err.contains("没有勾选"), "creating nobody is declining: {err}");
    assert!(
        h.app.solos.open_proposal(&id).unwrap().is_some()
            && !h.app.library.employees().unwrap().iter().any(|r| r.employee.group == "律所")
    );

    // The partner renamed and told otherwise; the lawyer's form sent back as it was.
    let edits = HashMap::from([
        ("1".to_string(), EmployeeFile { name: "主办合伙人".into(), prompt: "你是主办合伙人。".into(), ..proposed(0) }),
        ("2".to_string(), proposed(1)),
    ]);
    let made = h.app.solos.create_proposed(&id, newer.proposal, &["2".into(), "1".into()], &edits, "fake").unwrap();
    let names: Vec<&str> = made.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["律师", "主办合伙人"]);
    let partner = h.app.library.employee(&made[1].id).unwrap();
    assert!(partner.lead && !partner.propose_employees && partner.group == "律所" && partner.agent == "fake");
    assert_eq!(partner.prompt, "你是主办合伙人。");
    assert!(h.app.solos.open_proposal(&id).unwrap().is_none(), "acted on");
    assert!(h.app.solos.create_proposed(&id, newer.proposal, &["1".into()], &none, "fake").is_err(), "created once");
    let created = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "employees.created").unwrap();
    let data = created.data.unwrap();
    assert_eq!(data["proposal"], newer.proposal);
    assert_eq!(data["edited"], json!(["1"]), "only what the person changed");
    // Each begins its history as the person's saving of this chat's proposal, with its reason.
    for (made, reason) in [(&made[0], ""), (&made[1], "律所要有人牵头")] {
        let kept = h.app.k.db.employee_revisions(&made.id).unwrap();
        let kept: Vec<(i64, Editor, &str)> =
            kept.iter().map(|r| (r.version, r.by.clone(), r.reason.as_str())).collect();
        assert_eq!(kept, [(1, Editor::Proposal { chat: id.clone() }, reason)], "{}", made.name);
    }

    let (_, err) = call("propose_employees", json!({ "employees": [employee("管家", false)] })).await;
    assert!(!err);
    let third = h.app.solos.open_proposal(&id).unwrap().unwrap();
    h.app.solos.decline_proposed(&id, third.proposal).unwrap();
    assert!(h.app.solos.open_proposal(&id).unwrap().is_none());
    assert!(h.app.solos.decline_proposed(&id, third.proposal).is_err(), "declined once");
    assert!(!h.app.library.employees().unwrap().iter().any(|r| r.employee.name == "管家"));

    // Each proposal is a card in the conversation where it was made, saying what became of it.
    let layout = janus_view::Layout { session: Some("member:lead".into()), ..Default::default() };
    let view = json!(h.app.record_view(&id, None, janus_base::lang::Lang::Zh, layout).unwrap().unwrap());
    let cards: Vec<&Value> = view["sessions"]["member:lead"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "item")
        .map(|r| &view["lines"][r["seq"].to_string()])
        .filter(|l| l["kind"] == "proposal")
        .collect();
    let states: Vec<(&str, &str)> =
        cards.iter().map(|c| (c["state"].as_str().unwrap(), c["status"].as_str().unwrap_or(""))).collect();
    assert_eq!(
        states,
        [
            ("replaced", "已被新的一批替换"),
            ("created", "已创建 2 位：律师、主办合伙人"),
            ("declined", "没有创建这一批")
        ]
    );
    assert_eq!(cards[0]["title"], "提议了 2 位数字员工");
    assert_eq!(cards[1]["employees"][0]["name"], "合伙人", "the card shows what was proposed");
    assert_eq!(cards[1]["created"][1], json!({ "id": made[1].id, "name": "主办合伙人" }));

    // Saving fails halfway (the chat's record takes no event): nobody stays saved and the proposal
    // stays open, so saving it again makes each one once, with the id from its name.
    let (_, err) =
        call("propose_employees", json!({ "employees": [employee("Counsel", false), employee("Clerk", false)] })).await;
    assert!(!err);
    let fifth = h.app.solos.open_proposal(&id).unwrap().unwrap().proposal;
    h.app
        .k
        .db
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_created BEFORE INSERT ON events WHEN NEW.type = 'employees.created'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    let picks = ["1".to_string(), "2".to_string()];
    assert!(h.app.solos.create_proposed(&id, fifth, &picks, &none, "fake").is_err());
    assert!(
        !h.app.library.employees().unwrap().iter().any(|r| r.employee.name == "Counsel" || r.employee.name == "Clerk"),
        "taken back"
    );
    assert!(h.app.k.db.employee_revisions("counsel").unwrap().is_empty(), "with the history it began");
    assert_eq!(h.app.solos.open_proposal(&id).unwrap().map(|p| p.proposal), Some(fifth), "still open");
    h.app.k.db.conn().execute_batch("DROP TRIGGER no_created;").unwrap();
    let made = h.app.solos.create_proposed(&id, fifth, &picks, &none, "fake").unwrap();
    let ids: Vec<&str> = made.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["counsel", "clerk"], "made once");
    assert_eq!(h.app.k.db.employee_revisions("counsel").unwrap().len(), 1);

    // Created and declined at the same moment (two devices): it is settled once.
    let (_, err) = call("propose_employees", json!({ "employees": [employee("顾问", false)] })).await;
    assert!(!err);
    let fourth = h.app.solos.open_proposal(&id).unwrap().unwrap().proposal;
    let (made, declined) = std::thread::scope(|s| {
        let a = s.spawn(|| h.app.solos.create_proposed(&id, fourth, &["1".into()], &none, "fake").is_ok());
        let b = s.spawn(|| h.app.solos.decline_proposed(&id, fourth).is_ok());
        (a.join().unwrap(), b.join().unwrap())
    });
    assert!(made != declined, "one of them settles it");
    let settled = events(&h.app, &id)
        .into_iter()
        .filter(|e| {
            matches!(e.kind.as_str(), "employees.created" | "employees.declined")
                && e.data.as_ref().unwrap()["proposal"] == fourth
        })
        .count();
    assert_eq!(settled, 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat with `m1`, who may propose digital employees, once it has replied: its id, and the token
/// and seat its session reaches the `janus` MCP server with.
/// A chat with `m1`, which proposes digital employees when `proposes`, after its first reply, with
/// the token its session opened with for the `janus` server.
pub(super) struct ToolChat<'a> {
    h: &'a Harness,
    pub(super) id: String,
    pub(super) token: String,
    pub(super) seat: SessionKey,
}

pub(super) async fn tool_chat(h: &Harness, proposes: bool) -> ToolChat<'_> {
    let r = janus_library::testkit::test_employee("m1", json!({ "agent": "fake", "proposeEmployees": proposes }));
    h.app.k.db.put_config(ConfigKind::Employee, "m1", &r, now_ms()).unwrap();
    let id = chat(h, "m1", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    let log = h.calls();
    let mcp: Value = serde_json::from_str(log.lines().find(|l| l.starts_with("mcp ")).unwrap()[4..].trim()).unwrap();
    let url = mcp.as_array().unwrap().iter().find_map(|s| s["url"].as_str().filter(|u| u.ends_with("/lead"))).unwrap();
    let (owner, _, token, seat) = mcp_credential(url).unwrap();
    assert_eq!(owner, LogOwner::Solo, "a chat's servers are a Solo's");
    ToolChat { h, id, token, seat }
}

impl ToolChat<'_> {
    /// Call the chat's tool `name` as its session does: what it answered, and whether as an error.
    pub(super) async fn call(&self, name: &str, args: Value) -> (String, bool) {
        let req =
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
        let res = self.h.app.mcp(LogOwner::Solo, &self.id, &self.token, &self.seat, req).await.unwrap().unwrap();
        (res["result"]["content"][0]["text"].as_str().unwrap_or("").to_string(), res["result"]["isError"] == true)
    }
}

/// A hiring chat also changes saved digital employees: it reads who there is, proposes a change
/// by id with only what changes, and the person saves it over the employee, which keeps its agent
/// and model. A change to no one, to the same one twice or to nothing is refused; one to an
/// employee deleted since saves nobody.
#[tokio::test(flavor = "multi_thread")]
async fn a_hiring_chat_proposes_changes_to_saved_employees() {
    let h = harness("chat-hire-change", &[("lead", false), ("m1", true)], json!({}));
    let hc = tool_chat(&h, true).await;
    let id = hc.id.clone();
    let call = |name: &'static str, args: Value| hc.call(name, args);
    for (rid, name) in [("counsel", "法务"), ("clerk", "书记员")] {
        let r = json!({ "agent": "fake", "name": name, "duty": format!("{name}的活"), "group": "律所", "prompt": format!("你是{name}。"), "model": "m-x" });
        h.app
            .library
            .save_employee(&janus_base::testkit::input(janus_library::testkit::test_employee(rid, r)))
            .unwrap();
    }

    let (text, err) = call("list_employees", json!({})).await;
    let listed: Vec<Value> = serde_json::from_str(&text).unwrap();
    let counsel = listed.iter().find(|r| r["id"] == "counsel").unwrap();
    assert!(
        !err && counsel["name"] == "法务" && counsel["duty"] == "法务的活" && counsel.get("instructions").is_none(),
        "{text}"
    );
    let (text, _) = call("list_employees", json!({ "ids": ["counsel"] })).await;
    let full: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(full.len(), 1);
    assert_eq!(full[0]["instructions"], "你是法务。");
    let (text, err) = call("list_employees", json!({ "ids": ["nobody"] })).await;
    assert!(err && text.contains("nobody"), "{text}");

    let refused = [
        (json!([{ "id": "nobody", "duty": "x" }]), "没有 id 为 nobody"),
        (json!([{ "id": "counsel", "duty": "法务的活" }]), "没有要改的"),
        (
            json!([{ "id": "counsel", "duty": "a" }, { "id": "counsel", "duty": "b" }]),
            "第 2 位：counsel 在这一批里出现了两次",
        ),
        (json!([{ "name": "新人", "instructions": "你是新人。" }]), "第 1 位：没有职责"),
    ];
    for (employees, why) in refused {
        let (text, err) = call("propose_employees", json!({ "employees": employees })).await;
        assert!(err && text.contains(why), "{why}: {text}");
    }
    assert!(h.app.solos.open_proposal(&id).unwrap().is_none());

    // Counsel's duty and instructions change, the rest stays; a new paralegal comes along.
    let change = json!({ "id": "counsel", "duty": "审合同，标出风险", "instructions": "你是法务，逐条审合同。", "reason": "要逐条审" });
    let new = json!({ "name": "助理", "duty": "整理案卷", "group": "律所", "instructions": "你整理案卷。" });
    let (text, err) = call("propose_employees", json!({ "employees": [new, change] })).await;
    assert!(!err && text.contains("新建 1 位（助理）") && text.contains("修改 1 位（法务）"), "{text}");
    let open = h.app.solos.open_proposal(&id).unwrap().unwrap();
    let changed = &open.employees[1];
    assert!(open.employees[0].change.is_none());
    let c = changed.change.as_ref().unwrap();
    assert_eq!(c.id, "counsel");
    assert_eq!(c.fields, [janus_solos::chat::EmployeeField::Duty, janus_solos::chat::EmployeeField::Instructions]);
    assert_eq!(changed.employee.name, "法务", "what it does not give stays");
    assert_eq!(c.summary(janus_base::lang::Lang::Zh), "改动：职责、指令");
    assert!(changed.existing.is_none(), "a change is not a taken name");

    // The person renames counsel too; it is saved over counsel, which keeps its agent and model.
    let none = HashMap::new();
    let edits =
        HashMap::from([("2".to_string(), EmployeeFile { name: "首席法务".into(), ..changed.employee.clone() })]);
    let saved = h.app.solos.create_proposed(&id, open.proposal, &["1".into(), "2".into()], &edits, "fake").unwrap();
    assert_eq!(saved.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["助理", "首席法务"]);
    assert_eq!(saved[1].id, "counsel");
    let counsel = h.app.library.employee("counsel").unwrap();
    assert_eq!((counsel.name.as_str(), counsel.duty.as_str()), ("首席法务", "审合同，标出风险"));
    assert_eq!(counsel.prompt, "你是法务，逐条审合同。");
    assert!(counsel.agent == "fake" && counsel.model == "m-x" && counsel.group == "律所");
    let data = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "employees.created").unwrap().data.unwrap();
    assert_eq!(data["updated"], json!([{ "id": "counsel", "name": "首席法务" }]));
    assert_eq!(data["edited"], json!(["2"]));
    // The change is counsel's next version: the person saved this chat's proposal, for its reason.
    let kept = h.app.k.db.employee_revisions("counsel").unwrap();
    let kept: Vec<(i64, Editor, &str)> = kept.iter().map(|r| (r.version, r.by.clone(), r.reason.as_str())).collect();
    assert_eq!(kept, [(1, Editor::User, ""), (2, Editor::Proposal { chat: id.clone() }, "要逐条审")]);

    // A change only: once its employee is deleted it saves nobody, and says so.
    let (_, err) = call("propose_employees", json!({ "employees": [{ "id": "clerk", "lead": true }] })).await;
    assert!(!err);
    let only = h.app.solos.open_proposal(&id).unwrap().unwrap();
    h.app.k.db.delete_config(ConfigKind::Employee, "clerk").unwrap();
    let gone = h.app.solos.open_proposal(&id).unwrap().unwrap();
    let c = gone.employees[0].change.as_ref().unwrap();
    assert!(c.was.is_none() && c.summary(janus_base::lang::Lang::Zh).contains("已经删除"));
    let err = h.app.solos.create_proposed(&id, only.proposal, &["1".into()], &none, "").unwrap_err().to_string();
    assert!(err.contains("第 1 位要修改的数字员工已经删除了"), "{err}");
    h.app.solos.decline_proposed(&id, only.proposal).unwrap();

    // The cards say what was proposed and what became of it.
    let layout = janus_view::Layout { session: Some("member:lead".into()), ..Default::default() };
    let view = json!(h.app.record_view(&id, None, janus_base::lang::Lang::Zh, layout).unwrap().unwrap());
    let cards: Vec<&Value> = view["lines"].as_object().unwrap().values().filter(|l| l["kind"] == "proposal").collect();
    let said: Vec<(&str, &str)> =
        cards.iter().map(|c| (c["title"].as_str().unwrap(), c["status"].as_str().unwrap_or(""))).collect();
    assert_eq!(
        said,
        [
            ("提议了 1 位新的数字员工，修改 1 位", "已创建 1 位：助理；已修改 1 位：首席法务"),
            ("提议修改 1 位数字员工", "没有保存这一批")
        ]
    );
    assert_eq!(cards[0]["employees"][1]["change"], true);
    assert_eq!(cards[0]["updated"], json!([{ "id": "counsel", "name": "首席法务" }]));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Give `employee` standing instructions, so its sessions have a system layer of the person's own.
fn with_instructions(h: &Harness, employee: &str) {
    let r = janus_library::testkit::test_employee(employee, json!({ "agent": "fake", "prompt": "像朋友一样聊" }));
    h.app.k.db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
}

/// Lose the chat's live session the way a restart does: only the event log survives.
pub(super) async fn restart(h: &Harness, id: &str) {
    let old = h.app.solos.registry.remove(id).unwrap();
    let conns: Vec<_> = old.hub.st.lock().unwrap().sessions.values().map(|s| s.conn.clone()).collect();
    for c in conns {
        c.kill().await;
    }
    h.app.k.db.set_run_status(id, RecordStatus::Interrupted).unwrap();
}

/// The system layers the stand-in agent saw, in order: (`new` or `load`, session, layer).
fn layers(h: &Harness) -> Vec<(String, String, String)> {
    h.calls()
        .lines()
        .filter_map(|l| l.strip_prefix("layer "))
        .map(|l| {
            let mut p = l.splitn(3, ' ');
            let (m, s, t) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
            (m.to_string(), s.to_string(), serde_json::from_str::<String>(t).unwrap())
        })
        .collect()
}

/// What Janus recorded as going into the system layer (`session.prompt` with a `via`), by channel.
fn recorded_layer(evs: &[Event]) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "session.prompt")
        .filter_map(|e| e.data.as_ref().filter(|d| d["via"].is_string()))
        .map(|d| d["channel"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// After a restart the chat is not live; the next message reopens it, back in the session it had.
/// The session is loaded with exactly the system layer it opened with, so the agent is told
/// nothing again: no history, no second copy of the instructions, and nothing new recorded.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_reopens_with_the_next_message() {
    let h = harness("chat-reopen", &[("lead", false), ("m1", true)], json!({}));
    with_instructions(&h, "m1");
    let id = chat(&h, "m1", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    let sid = events(&h.app, &id)
        .iter()
        .find_map(|e| {
            e.data.as_ref()?["session"].as_str().filter(|_| e.kind.as_str() == "member.status").map(str::to_owned)
        })
        .unwrap();
    let before = recorded_layer(&events(&h.app, &id));
    assert_eq!(before, vec!["instructions".to_string()], "a new chat records only the employee's instructions");

    restart(&h, &id).await;
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    assert!(matches!(h.app.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the reply after reopening", |e| replied(e, "还在吗")).await;
    assert!(h.calls().contains(&format!("load {sid}")), "the old session is loaded");
    assert_eq!(status(&h.app, &id), "running");
    let seen = layers(&h);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!((seen[1].0.as_str(), seen[1].1.as_str()), ("load", sid.as_str()));
    assert_eq!(seen[1].2, seen[0].2, "the loaded session gets the system layer it opened with");
    assert!(seen[1].2.contains("像朋友一样聊") && !seen[1].2.contains("最近的对话"), "{}", seen[1].2);
    assert_eq!(recorded_layer(&events(&h.app, &id)), before, "nothing new went into the loaded session");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat whose old session cannot be loaded goes on in a new one that gets the conversation so
/// far, recorded as history and never as Janus's collaboration instructions. Codex reads its
/// system layer from its environment, so it gets a new runtime started with the history in it.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_cannot_load_its_session_starts_one_with_its_history() {
    for kind in ["claude", "codex"] {
        let h = harness(&format!("chat-fresh-{kind}"), &[("lead", false), ("m1", true)], json!({}));
        let mut c = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
        c["kind"] = json!(kind);
        h.app.k.db.put_config(ConfigKind::Agent, "fake", &c, now_ms()).unwrap();
        with_instructions(&h, "m1");
        let id = chat(&h, "m1", "你好").await;
        wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;

        restart(&h, &id).await;
        std::fs::write(h.dir.join("fake").join("fail-load"), "").unwrap();
        let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
        assert!(matches!(h.app.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
        wait_until(&h.app, &id, "the reply in a new session", |e| replied(e, "还在吗")).await;
        let seen = layers(&h);
        let (method, _, layer) = seen.last().unwrap();
        assert_eq!(method, "new", "{kind}: {seen:?}");
        assert!(layer.contains("最近的对话") && layer.contains("你好"), "{kind}: {layer}");
        assert!(layer.contains("像朋友一样聊") && !layer.contains("还在吗"), "{kind}: {layer}");
        let channels = recorded_layer(&events(&h.app, &id));
        assert_eq!(channels, vec!["instructions", "history", "instructions"], "{kind}");
        // A chat in English gets its history in English.
        let english = janus_solos::solo::conversation::said_so_far(&events(&h.app, &id), janus_base::lang::Lang::En);
        assert!(
            english.starts_with("This conversation with the user continues")
                && english.contains("Recent conversation:\n"),
            "{english}"
        );
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Deleting a chat stops its session and removes its directory with everything Janus kept; a
/// employee without an agent cannot be chatted with.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_is_deleted_with_its_directory() {
    let h = harness("chat-delete", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "写个文件").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "写个文件")).await;
    let dirs = RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id);
    std::fs::write(dirs.work.join("notes.md"), "scratch").unwrap();
    // What the agent itself kept of the chat's session, beside another session's.
    let sid = events(&h.app, &id)
        .into_iter()
        .find_map(|e| {
            (e.kind.as_str() == "member.status").then(|| e.data?["session"].as_str().map(str::to_owned)).flatten()
        })
        .unwrap();
    let agent = h.app.solos.solo(&id).unwrap().hub.members[0].agent.clone();
    let config = h.app.k.cfg.layout.agent_config(&agent);
    let transcript = config.join("projects/-chat").join(format!("{sid}.jsonl"));
    let other = config.join("projects/-chat/00000000-0000-4000-8000-000000000000.jsonl");
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::create_dir_all(config.join("session-env").join(&sid)).unwrap();
    std::fs::write(&transcript, "{}").unwrap();
    std::fs::write(&other, "{}").unwrap();

    assert!(h.app.delete_record(&id).await.is_ok(), "an open chat can be deleted");
    for (path, what) in [(&dirs.work, "its directory"), (&dirs.data, "its bundle"), (&dirs.logs, "its logs")] {
        assert!(!path.exists(), "{what} goes with it");
    }
    assert!(
        !transcript.exists() && !config.join("session-env").join(&sid).exists(),
        "the agent's record of it goes too"
    );
    assert!(other.exists(), "another session's record stays");
    assert!(h.app.k.db.record(&id).unwrap().is_none());
    assert!(h.app.solos.solo(&id).is_none());

    let mut unbound = janus_library::testkit::test_employee("m2", json!({ "agent": "" }));
    unbound["agent"] = json!("");
    h.app.k.db.put_config(ConfigKind::Employee, "m2", &unbound, now_ms()).unwrap();
    let refused = h.app.solos.create_chat(NewChat { employee: "m2".into(), ..NewChat::default() }).await;
    assert!(format!("{:#}", refused.unwrap_err()).contains("还没有绑定 Agent"));
    let missing = h.app.solos.create_chat(NewChat { employee: "nobody".into(), ..NewChat::default() }).await;
    assert!(missing.is_err());
    assert_eq!(
        h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().len(),
        0,
        "nothing was created for a refused chat"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat deleted while something of it is still making its log (a session opening right after
/// the chat was created, a library server starting) is removed whole: deleting waits for that log,
/// then takes the folders with it, and nothing of the run writes there again.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_chat_waits_for_a_log_being_made() {
    let h = harness("chat-delete-opening", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    let run = h.app.solos.solo(&id).unwrap();
    let dirs = RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id);

    // Something of the run making its log, on a thread of its own as the real ones are brief and
    // never wait on the runtime while they hold the lock.
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let making = {
        let (run, logs) = (run.clone(), dirs.logs.clone());
        std::thread::spawn(move || {
            let _files = run.hub.files.read().unwrap();
            held_tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            let waited = logs.exists();
            std::fs::write(logs.join("mcp-probe.log"), "started").unwrap();
            waited
        })
    };
    held_rx.recv().unwrap();
    assert!(h.app.delete_record(&id).await.is_ok(), "the chat is deleted once the log is made");
    assert!(making.join().unwrap(), "the folders waited for the log being made");
    assert!(!dirs.logs.exists() && !dirs.work.exists(), "with the log made meanwhile");
    assert!(run.hub.log.closed(), "what still opens for it sees the mark and makes no log");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!dirs.logs.exists(), "nothing writes there again");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A first message the service refuses (an image that is not one) does not title the chat; the
/// first one it takes does (FL-15).
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_message_does_not_title_a_chat() {
    let h = harness("chat-title", &[("lead", false), ("m1", true)], json!({}));
    let id = h.app.solos.create_chat(NewChat { employee: "m1".into(), ..NewChat::default() }).await.unwrap();
    let r = h.app.solos.solo(&id).unwrap();
    let bad = json!({ "type": "message", "member": "lead", "text": "草稿", "images": [{ "data": "not base64!", "name": "x.png" }] });
    assert!(h.app.solos.solo_action(&r, &action_of(bad)).is_err());
    assert_eq!(serde_json::to_value(h.app.k.db.record(&id).unwrap().unwrap()).unwrap()["goal"], "");
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "正式的问题" }));
    assert_eq!(serde_json::to_value(h.app.k.db.record(&id).unwrap().unwrap()).unwrap()["goal"], "正式的问题");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Switching the model (or any control) of an open chat keeps the chat working: the next message
/// is answered in the same session.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_takes_messages_after_a_control_switch() {
    let h = harness("chat-control", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    act(&h, &id, json!({ "type": "control", "member": "lead", "id": "mode", "value": "full", "via": "config" }));
    wait_until(&h.app, &id, "the switch", |e| has(e, "session.control")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "换了之后" }));
    wait_until(&h.app, &id, "the reply after the switch", |e| replied(e, "换了之后")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Stopping a chat's turn leaves the chat waiting for the next message: no takeover, and the next
/// message is answered in the same session.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_chat_turn_waits_for_the_next_message() {
    let h = harness("chat-stop", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "[slow] 想一想").await;
    wait_until(&h.app, &id, "the turn at work", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.app, &id, "the stop", |e| has(e, "session.interrupted")).await;
    let stop = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "session.interrupted").unwrap();
    assert!(stop.text.contains("停止") && !stop.text.contains("接管"), "{}", stop.text);
    assert!(!has(&events(&h.app, &id), "session.taken_over"));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "下一条" }));
    wait_until(&h.app, &id, "the next reply", |e| replied(e, "下一条")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Messages queued behind a running turn go in as the person sent them: a slash command as a turn
/// of its own (joined to other words, the agent reads it as words), the plain messages before it
/// together. A sentence and `/compact` queued together make two turns, the second `/compact` alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_slash_command_goes_in_as_a_turn_of_its_own() {
    let h = harness("chat-queued-command", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "[hold] 先等等").await;
    wait_until(&h.app, &id, "the turn at work", |e| {
        e.iter()
            .any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup"))
    })
    .await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "先看 README" }));
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "/compact" }));
    wait_until(&h.app, &id, "both queued", |e| {
        e.iter()
            .filter(|x| x.kind.as_str() == "message.routed" && x.data.as_ref().unwrap()["delivery"] == "queued")
            .count()
            == 2
    })
    .await;
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.app, &id, "the command's own turn", |e| replied(e, "/compact")).await;
    let evs = events(&h.app, &id);
    let replies: Vec<&str> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "member.message")
        .map(|e| e.data.as_ref().unwrap()["text"].as_str().unwrap())
        .collect();
    assert_eq!(replies, ["回复：[hold] 先等等", "回复：先看 README", "回复：/compact"], "two turns, the command alone");
    let delivered: Vec<usize> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "message.delivered")
        .map(|e| e.data.as_ref().unwrap()["ids"].as_array().unwrap().len())
        .collect();
    assert_eq!(delivered, [1, 1], "each turn delivers its own");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A steered message the agent never confirms may still have reached it: it is on record as cut
/// into the turn, unconfirmed, and not sent again when the turn ends. One the agent turns down
/// with an error waits for the turn to end and goes in then.
#[tokio::test(flavor = "multi_thread")]
async fn a_steer_without_an_answer_is_not_sent_again() {
    let h = harness_with("chat-steer-unsure", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.steer_timeout = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    std::fs::write(h.dir.join("fake/steer-mute"), "").unwrap();
    let at_work = |e: &[Event]| {
        e.iter()
            .filter(|x| {
                x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["channel"] == "followup")
            })
            .count()
    };
    let id = chat(&h, "m1", "[hold] 先等等").await;
    wait_until(&h.app, &id, "the turn at work", |e| at_work(e) == 1).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "补一句" }));
    let routed = |e: &[Event], how: &str| {
        e.iter().any(|x| x.kind.as_str() == "message.routed" && x.data.as_ref().is_some_and(|d| d["delivery"] == how))
    };
    wait_until(&h.app, &id, "routed", |e| routed(e, "steer")).await;
    let evs = events(&h.app, &id);
    let steer = evs
        .iter()
        .find(|e| e.kind.as_str() == "message.routed" && e.data.as_ref().unwrap()["delivery"] == "steer")
        .unwrap();
    assert_eq!(steer.data.as_ref().unwrap()["unconfirmed"], true, "no answer: it may have gone in");
    assert!(!has(&evs, "message.delivered"), "not on record as read");
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.app, &id, "the turn's reply", |e| replied(e, "[hold] 先等等")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "下一条" }));
    wait_until(&h.app, &id, "the next turn", |e| replied(e, "下一条")).await;
    let evs = events(&h.app, &id);
    assert!(!replied(&evs, "补一句"), "the steered message did not go in again as a turn");
    assert_eq!(h.calls().matches("steer 补一句").count(), 1, "steered once");

    // Turned down: it waits for the turn and goes in then.
    std::fs::remove_file(h.dir.join("fake/steer-mute")).unwrap();
    std::fs::write(h.dir.join("fake/steer-refuse"), "").unwrap();
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "[hold] 再等等" }));
    wait_until(&h.app, &id, "the third turn at work", |e| at_work(e) == 3).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "再补一句" }));
    wait_until(&h.app, &id, "queued", |e| routed(e, "queued")).await;
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.app, &id, "the refused message as a turn", |e| replied(e, "再补一句")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A long reply is recorded whole, its end included: only the event's one-line text is cut.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_reply_is_kept_whole() {
    let h = harness("chat-long-reply", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "[long] 写长一点").await;
    wait_until(&h.app, &id, "the reply", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "member.message" && x.data.as_ref().unwrap()["text"].as_str().unwrap().contains("回复：")
        })
    })
    .await;
    let said: String = events(&h.app, &id)
        .iter()
        .filter(|e| e.kind.as_str() == "member.message")
        .map(|e| e.data.as_ref().unwrap()["text"].as_str().unwrap().to_string())
        .collect();
    assert!(said.chars().count() > 12_000, "{}", said.chars().count());
    assert!(said.contains("第 500 行：") && said.ends_with("回复：[long] 写长一点"), "the end is kept");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn the agent ends short of done (its reply at the length limit, its steps at their limit,
/// a refusal) is on record with the reason, for the conversation to say what happened; the chat
/// goes on as usual.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_stopped_short_is_on_record_with_its_reason() {
    let h = harness("chat-stopped", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "[stop:max_tokens] 写长一点").await;
    wait_until(&h.app, &id, "the stop", |e| has(e, "turn.stopped")).await;
    let evs = events(&h.app, &id);
    let stop = evs.iter().find(|e| e.kind.as_str() == "turn.stopped").unwrap();
    assert_eq!(stop.data.as_ref().unwrap()["reason"], "max_tokens");
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "接着写" }));
    wait_until(&h.app, &id, "the next turn", |e| replied(e, "接着写")).await;
    assert_eq!(
        events(&h.app, &id).iter().filter(|e| e.kind.as_str() == "turn.stopped").count(),
        1,
        "end_turn says nothing"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A notice the agent sends (Janus offers `session.notices`) is on record for the session to
/// show; it does not go back to the agent.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_notice_is_on_record() {
    let h = harness("chat-notice", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h, "m1", "[notice] 你好").await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[notice] 你好")).await;
    let evs = events(&h.app, &id);
    let notice = evs.iter().find(|e| e.kind.as_str() == "session.notice").expect("the notice");
    let d = notice.data.as_ref().unwrap();
    assert_eq!((d["severity"].as_str(), d["title"].as_str()), (Some("warning"), Some("MCP server unavailable")));
    assert_eq!(d["description"], "Continuing without it.");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The names in each command list a run recorded (`session.commands`), oldest first.
fn command_lists(h: &Harness, run: &str) -> Vec<Vec<String>> {
    events(&h.app, run)
        .iter()
        .filter(|e| e.kind.as_str() == "session.commands")
        .map(|e| {
            let d = e.data.as_ref().unwrap();
            d["commands"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect()
        })
        .collect()
}

/// The commands a chat's session offers are kept whenever they come, as Claude Code's runtime
/// sends them: right after the session opens (the chat still waits for the person), between
/// turns, and after a load, whose replayed history is still swallowed. The composer marks a closed
/// session's list as the last one, and a conversation whose session has offered none borrows the
/// newest list its Agent offered.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_keeps_the_commands_its_session_offers() {
    let h = harness("chat-commands", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/commands"), "").unwrap();
    let id = h.app.solos.create_chat(NewChat { employee: "m1".into(), ..NewChat::default() }).await.unwrap();
    wait_until(&h.app, &id, "the commands of the session just opened", |e| has(e, "session.commands")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "你好" }));
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    let found = |h: &Harness, name: &str| command_lists(h, &id).iter().any(|l| l.iter().any(|n| n == name));
    assert!(settle(&h.app, Duration::from_secs(10), || found(&h, "found-skill")).await, "{:?}", command_lists(&h, &id));
    assert_eq!(command_lists(&h, &id)[0], ["compact", "mcp"], "the list the session opened with");
    let menu = |run: &str| h.app.suggest(run, "member:lead", "/", janus_base::lang::Lang::Zh).unwrap().unwrap();
    let open = menu(&id);
    assert!(open.rows.iter().any(|r| r.label == "/found-skill") && open.note.is_none(), "{open:?}");

    restart(&h, &id).await;
    assert_eq!(menu(&id).note.as_deref(), Some("上次会话的命令，接上后可能有变"), "a closed session's list");
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    assert!(matches!(h.app.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the reply after reopening", |e| replied(e, "还在吗")).await;
    assert!(settle(&h.app, Duration::from_secs(10), || found(&h, "after-load")).await, "{:?}", command_lists(&h, &id));
    assert!(!found(&h, "before-load"), "the replayed list is history");
    assert!(!events(&h.app, &id).iter().any(|e| e.text.contains("回放的旧回复")), "so is the replayed reply");

    // A second chat whose session offers nothing: its composer borrows the Agent's newest list.
    std::fs::remove_file(h.dir.join("fake/commands")).unwrap();
    let other = h.app.solos.create_chat(NewChat { employee: "m1".into(), ..NewChat::default() }).await.unwrap();
    let borrowed = menu(&other);
    let newest = command_lists(&h, &id).pop().unwrap();
    let agents = borrowed.rows.iter().filter(|r| r.source != Some(janus_view::suggest::Source::Janus));
    let labels: Vec<String> = agents.map(|r| r.label.trim_start_matches('/').to_string()).collect();
    assert_eq!(labels, newest);
    assert_eq!(borrowed.note.as_deref(), Some("这个 Agent 上次会话的命令，会话打开后可能有变"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A first message that cannot be sent (a picture that is not one) leaves the chat started: its
/// id comes back, so the page opens on it, and the chat says why the message did not go and what
/// it said, so the person can send it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_message_that_cannot_go_leaves_the_chat_and_says_so() {
    let h = harness("chat-unsent", &[("lead", false), ("m1", true)], json!({}));
    let req = NewChat {
        employee: "m1".into(),
        text: "看看这张图".into(),
        images: vec![json!({ "data": "not base64!", "name": "a.png" })],
        ..NewChat::default()
    };
    let id = h.app.solos.create_chat(req).await.expect("the chat is there all the same");
    assert!(h.app.k.db.record(&id).unwrap().is_some());
    let evs = events(&h.app, &id);
    let notice = evs.iter().find(|e| e.kind.as_str() == "session.notice").expect("the chat says it");
    let d = notice.data.as_ref().unwrap();
    assert_eq!((d["severity"].as_str(), notice.actor.as_str()), (Some("warning"), "janus"));
    let said = d["description"].as_str().unwrap();
    assert!(said.contains("base64") && said.contains("看看这张图"), "{said}");
    assert!(!has(&evs, "user.message"), "nothing was sent");
}
