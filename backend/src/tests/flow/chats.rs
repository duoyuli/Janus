//! Flow tests of chats with one digital employee.

use super::*;
use janus_base::lang::Lang;
use janus_base::sys::RealPath;
use janus_kernel::records::RecordsDb;
use janus_library::employee::history::Editor;
use janus_library::employee::history::store::EmployeeHistoryDb;
use janus_model::chat::NewChat;
use janus_model::employee::file::EmployeeFile;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::One;
use janus_session::action::ActionReply;
use janus_solos::testkit::{chat, restart, with_library_server};

/// A chat is a run of its own kind: its session opens right away with the system layer and waits
/// for the person; the chosen employee answers in it, works in a fresh directory under Janus home,
/// has no board (only the artifacts on `janus`), and takes the next message in the same session. The first message titles it.
/// Goals and chats are listed apart.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_talks_with_one_employee_in_its_own_directory() {
    let h = harness("chat", &[("lead", false), ("m1", true)], json!({}));
    with_library_server(&h.app.library).await;
    let id = h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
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
    let dir = RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id).work.real_path().unwrap();
    assert_eq!(row["workdir"], json!(dir), "the chat works in its own directory under Janus home");
    assert!(dir.starts_with(h.app.k.cfg.layout.home().join("work/chats").real_path().unwrap()), "apart from the runs");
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
    assert!(!goals.iter().any(|r| r.id == id), "a chat is not on a project's list");
    assert!(chats.iter().any(|r| r.id == id));
    assert!(
        events(&h.app, &id).iter().all(|e| e.owner == janus_model::record::LogOwner::Solo),
        "a chat's events are in a Solo's log"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The token a chat's agent gets (read from the URL its session opened with, as the agent reads
/// it) is valid for its library router and for the artifacts on `janus`, and no more: a chat has no
/// board to orchestrate on, and no project memory.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_agent_cannot_reach_a_board() {
    let h = harness("chat-board", &[("lead", false), ("m1", true)], json!({}));
    with_library_server(&h.app.library).await;
    let c = tool_chat(&h, false).await;
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    assert!(h.app.solos.routed(&c.id, &c.token, &c.seat, list.clone()).await.is_ok(), "the router takes its own token");
    let tools = h.app.solos.janus(&c.id, &c.token, &c.seat, list).await.unwrap().unwrap();
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["publish_artifact", "read_artifact"]);
    for other in ["orchestrate", "status", "recall", "propose_employees"] {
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
    let tools = h.app.solos.janus(&id, &token, &seat, list).await.unwrap().unwrap();
    let names: Vec<&str> =
        tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["list_employees", "propose_employees", "propose_tidy", "publish_artifact", "read_artifact"]);
    for other in ["orchestrate", "recall"] {
        let (text, err) = call(other, json!({})).await;
        assert!(err && text.contains("没有这个工具"), "{other}: {text}");
    }
    let (text, err) = call("propose_employees", json!({ "employees": [{ "name": "审核员", "duty": "审合同" }] })).await;
    assert!(err && text.contains("第 1 位：没有指令正文"), "{text}");
    assert!(h.app.solos.open_proposal(&id).unwrap().is_none(), "a refused proposal is not on record");

    let employee = |name: &str, lead: bool| json!({ "name": name, "duty": format!("{name}的活"), "group": "律所", "lead": lead, "instructions": format!("你是{name}。") });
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
    // Who it is is not its to say.
    partner["seed"] = janus_library::testkit::seed("project-hub");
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
            && !h.app.library.everyone(Lang::Zh).unwrap().iter().any(|r| r.group == "律所")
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
    assert!(partner.lead && partner.fixed().is_none() && partner.group == "律所" && partner.agent == "fake");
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
    assert!(!h.app.library.everyone(Lang::Zh).unwrap().iter().any(|r| r.name == "管家"));

    // Each proposal is a card in the conversation where it was made, saying what became of it.
    let layout = janus_view::Layout { session: Some("member:lead".into()), ..Default::default() };
    let view = json!(h.app.pages.record_view(&id, None, janus_base::lang::Lang::Zh, layout).unwrap().unwrap());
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
        !h.app.library.everyone(Lang::Zh).unwrap().iter().any(|r| r.name == "Counsel" || r.name == "Clerk"),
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
/// A chat with `m1`, who is the recruiter when `proposes`, after its first reply, with
/// the token its session opened with for the `janus` server.
pub(super) struct ToolChat<'a> {
    h: &'a Harness,
    pub(super) id: String,
    pub(super) token: String,
    pub(super) seat: SessionKey,
}

pub(super) async fn tool_chat(h: &Harness, proposes: bool) -> ToolChat<'_> {
    let mut r = janus_library::testkit::test_employee("m1", json!({ "agent": "fake" }));
    if proposes {
        r["seed"] = janus_library::testkit::seed("recruiter");
    }
    h.app.k.db.put_config(ConfigKind::Employee, "m1", &r, now_ms()).unwrap();
    let id = chat(&h.app.solos, "m1", "你好").await;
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
        let res = self.h.app.solos.janus(&self.id, &self.token, &self.seat, req).await.unwrap().unwrap();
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
    let view = json!(h.app.pages.record_view(&id, None, janus_base::lang::Lang::Zh, layout).unwrap().unwrap());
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

/// A hiring chat in English changes a default digital employee it reads by its English name:
/// saved, it is still called by its own name in each language.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_proposed_in_english_does_not_name_a_default() {
    let h = harness("chat-hire-names", &[("lead", false), ("m1", true)], json!({}));
    h.app.library.sync_seeds().unwrap();
    h.app.k.save_language(&json!({ "language": "en" })).unwrap();
    let hc = tool_chat(&h, true).await;
    let (text, _) = hc.call("list_employees", json!({ "ids": ["lei-jun"] })).await;
    let listed: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert_eq!((&listed[0]["name"], &listed[0]["otherName"]), (&json!("Junzi"), &json!("雷军")));

    let change = json!([{ "id": "lei-jun", "duty": "Looks for what is wrong" }]);
    let (text, err) = hc.call("propose_employees", json!({ "employees": change })).await;
    assert!(!err && text.contains("Junzi"), "{text}");
    let open = h.app.solos.open_proposal(&hc.id).unwrap().unwrap();
    let fields = &open.employees[0].change.as_ref().unwrap().fields;
    assert_eq!(fields, &[janus_solos::chat::EmployeeField::Duty], "its name is no change");
    h.app.solos.create_proposed(&hc.id, open.proposal, &["1".into()], &HashMap::new(), "").unwrap();
    let named = [Lang::Zh, Lang::En].map(|l| h.app.library.employee_in("lei-jun", l).unwrap());
    assert_eq!(named.each_ref().map(|e| e.name.as_str()), ["雷军", "Junzi"]);
    assert_eq!(named[0].duty, "Looks for what is wrong");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleting a chat stops its session and removes its directory with everything Janus kept; a
/// employee without an agent cannot be chatted with.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_is_deleted_with_its_directory() {
    let h = harness("chat-delete", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "写个文件").await;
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
    let agent = h.app.solos.solo(&id).unwrap().hub.members()[0].agent.clone();
    let config = h.app.k.cfg.layout.agent_config(&agent);
    let transcript = config.join("projects/-chat").join(format!("{sid}.jsonl"));
    let other = config.join("projects/-chat/00000000-0000-4000-8000-000000000000.jsonl");
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::create_dir_all(config.join("session-env").join(&sid)).unwrap();
    std::fs::write(&transcript, "{}").unwrap();
    std::fs::write(&other, "{}").unwrap();
    // The session moved here from another account, which kept its copy.
    let before = janus_agents::testkit::test_agent("before", "claude", json!({}));
    h.app.k.db.put_config(ConfigKind::Agent, "before", &before, now_ms()).unwrap();
    let left_behind = h.app.k.cfg.layout.agent_config("before");
    let left_behind = left_behind.join("projects/-chat").join(format!("{sid}.jsonl"));
    std::fs::create_dir_all(left_behind.parent().unwrap()).unwrap();
    std::fs::write(&left_behind, "{}").unwrap();

    assert!(h.app.holding.delete_record(&id).await.is_ok(), "an open chat can be deleted");
    for (path, what) in [(&dirs.work, "its directory"), (&dirs.data, "its bundle"), (&dirs.logs, "its logs")] {
        assert!(!path.exists(), "{what} goes with it");
    }
    assert!(
        !transcript.exists() && !config.join("session-env").join(&sid).exists(),
        "the agent's record of it goes too"
    );
    assert!(!left_behind.exists(), "and what the account before kept");
    assert!(other.exists(), "another session's record stays");
    assert!(h.app.k.db.record(&id).unwrap().is_none());
    assert!(h.app.solos.solo(&id).is_none());

    let mut unbound = janus_library::testkit::test_employee("m2", json!({ "agent": "" }));
    unbound["agent"] = json!("");
    h.app.k.db.put_config(ConfigKind::Employee, "m2", &unbound, now_ms()).unwrap();
    let refused = h.app.solos.create_chat(NewChat { who: One::Employee("m2".into()), ..NewChat::default() }).await;
    assert!(format!("{:#}", refused.unwrap_err()).contains("还没有绑定 Agent"));
    let missing = h.app.solos.create_chat(NewChat { who: One::Employee("nobody".into()), ..NewChat::default() }).await;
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
    let id = chat(&h.app.solos, "m1", "你好").await;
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
    assert!(h.app.holding.delete_record(&id).await.is_ok(), "the chat is deleted once the log is made");
    assert!(making.join().unwrap(), "the folders waited for the log being made");
    assert!(!dirs.logs.exists() && !dirs.work.exists(), "with the log made meanwhile");
    assert!(run.hub.log.closed(), "what still opens for it sees the mark and makes no log");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!dirs.logs.exists(), "nothing writes there again");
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
/// turns, and around going back into it, whose replayed history is still swallowed. The composer marks a closed
/// session's list as the last one, and a conversation whose session has offered none borrows the
/// newest list its Agent offered.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_keeps_the_commands_its_session_offers() {
    let h = harness("chat-commands", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/commands"), "").unwrap();
    let id = h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    wait_until(&h.app, &id, "the commands of the session just opened", |e| has(e, "session.commands")).await;
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "你好" }));
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    let found = |h: &Harness, name: &str| command_lists(h, &id).iter().any(|l| l.iter().any(|n| n == name));
    assert!(settle(&h.app, Duration::from_secs(10), || found(&h, "found-skill")).await, "{:?}", command_lists(&h, &id));
    assert_eq!(command_lists(&h, &id)[0], ["compact", "mcp"], "the list the session opened with");
    let slash = janus_view::suggest::Draft { before: "/", after: "" };
    let menu =
        |run: &str| h.app.pages.suggest(run, "member:lead", &slash, janus_base::lang::Lang::Zh).unwrap().unwrap();
    let open = menu(&id);
    assert!(open.rows.iter().any(|r| r.label == "/found-skill") && open.note.is_none(), "{open:?}");

    restart(&h.app.solos, &id).await;
    assert_eq!(menu(&id).note.as_deref(), Some("上次会话的命令，接上后可能有变"), "a closed session's list");
    let body = json!({ "type": "message", "member": "lead", "text": "还在吗" });
    assert!(matches!(h.app.holding.request_action(&id, &req(body)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "the reply after reopening", |e| replied(e, "还在吗")).await;
    assert!(settle(&h.app, Duration::from_secs(10), || found(&h, "after-load")).await, "{:?}", command_lists(&h, &id));
    // Codex and OpenCode send theirs only before they answer: that one holds until another comes.
    let newest = command_lists(&h, &id).pop().unwrap();
    assert!(!newest.contains(&"before-load".into()), "the last one that came holds: {newest:?}");
    assert!(!events(&h.app, &id).iter().any(|e| e.text.contains("回放的旧回复")), "the replayed reply is history");

    // A second chat whose session offers nothing: its composer borrows the Agent's newest list.
    std::fs::remove_file(h.dir.join("fake/commands")).unwrap();
    let other =
        h.app.solos.create_chat(NewChat { who: One::Employee("m1".into()), ..NewChat::default() }).await.unwrap();
    let borrowed = menu(&other);
    let newest = command_lists(&h, &id).pop().unwrap();
    let agents = borrowed.rows.iter().filter(|r| r.source != Some(janus_view::suggest::Source::Janus));
    let labels: Vec<String> = agents.map(|r| r.label.trim_start_matches('/').to_string()).collect();
    assert_eq!(labels, newest);
    assert_eq!(borrowed.note.as_deref(), Some("这个 Agent 上次会话的命令，会话打开后可能有变"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Why a turn failed stays in the chat, whatever the Agent: opened again by looking at it, and after a restart,
/// the notice still says it; once a turn gets through, only the line at that turn does.
#[tokio::test(flavor = "multi_thread")]
async fn why_a_turn_failed_is_still_there_when_the_chat_is_opened_again() {
    let agents = [
        ("claude", "[fail]", "Model is unavailable"),
        ("codex", "[fail]", "Model is unavailable"),
        ("opencode", "[fail]", "Model is unavailable"),
        ("pi", "[pi-fail:badkey]", "凭据失效"),
    ];
    let crew: Vec<_> = [("lead", false)].into_iter().chain(agents.map(|(kind, ..)| (kind, true))).collect();
    let h = harness("chat-failed-reopened", &crew, json!({}));
    let mut chats = vec![];
    for (kind, message, why) in agents {
        match kind {
            "pi" => on_pi(&h, kind),
            _ => {
                account(&h, &format!("on-{kind}"), kind);
                on_agent(&h, kind, &format!("on-{kind}"));
            }
        }
        let id = chat(&h.app.solos, kind, message).await;
        wait_until(&h.app, &id, "the turn fails", |e| has(e, "run.failed")).await;
        chats.push((kind, id, why));
    }
    let act = |app: &Arc<App>, id: &str, a: Value| {
        let (app, id) = (app.clone(), id.to_owned());
        async move {
            let row = app.k.db.record(&id).unwrap().unwrap();
            app.solos.act_on_solo(&row, &action_of(a)).await.unwrap();
        }
    };
    // The notice over the composer, and the lines in the conversation that say why.
    let told = |app: &Arc<App>, id: &str| {
        let (app, path) = (app.clone(), format!("/api/solos/{id}/view?session=member:lead&events=1&lang=zh"));
        async move {
            let (status, body) = get(&app, &path).await;
            assert_eq!(status, 200, "{body}");
            let page: Value = serde_json::from_str(&body).unwrap();
            let lines = page["lines"].as_object().unwrap().values().filter_map(|l| l["text"].as_str());
            let lines: Vec<String> = lines.filter(|t| t.starts_with('✕')).map(str::to_owned).collect();
            (page["run"]["problem"].clone(), lines)
        }
    };
    let opened = |app: &Arc<App>, id: &str, n: usize| {
        let (app, id) = (app.clone(), id.to_owned());
        async move {
            wait_until(&app, &id, "the session opened again", |e| {
                data_of(e, "member.status").iter().filter(|d| d["note"] == "session_open").count() >= n
            })
            .await;
        }
    };
    let mut app = h.app.clone();
    for time in 1..=2 {
        for (kind, id, why) in &chats {
            let before =
                data_of(&events(&app, id), "member.status").iter().filter(|d| d["note"] == "session_open").count();
            act(&app, id, json!({ "type": "open" })).await;
            opened(&app, id, before + 1).await;
            let (problem, lines) = told(&app, id).await;
            assert!(problem["title"].as_str().is_some_and(|t| t.contains(why)), "{kind} {time}: {problem}");
            assert_eq!(problem["context"], "上一轮没有成功", "{kind} {time}");
            assert!(lines.len() == 1 && lines[0].contains(why), "{kind} {time}: {lines:?}");
        }
        if time == 1 {
            stop(&app).await;
            app = served_app(&h.dir, |_| {});
            app.recover().unwrap();
        }
    }
    for (kind, id, why) in &chats {
        act(&app, id, json!({ "type": "message", "member": "lead", "text": "好了吗" })).await;
        wait_until(&app, id, "a turn got through", |e| {
            data_of(e, "member.status").iter().any(|d| d["note"] == "turn_over")
        })
        .await;
        let (problem, lines) = told(&app, id).await;
        assert!(problem.is_null(), "{kind}: {problem}");
        assert!(lines.len() == 1 && lines[0].contains(why), "{kind}: {lines:?}");
    }
    stop(&app).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
