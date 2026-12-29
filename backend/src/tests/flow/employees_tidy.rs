//! Tidying the digital employees up: the chat that looks them over, what it suggests
//! and what the person's decision does to work after it.

use super::chats::tool_chat;
use super::*;
use janus_base::lang::Lang;
use janus_base::testkit::input;
use janus_kernel::records::RecordsDb;
use janus_model::chat::NewChat;
use janus_model::record::status::RunOrigin;
use janus_model::who::{One, Who};
use janus_ports::SoloStarts;

/// `m1` may suggest and is the one the chat is with; `dev` and `web` do much the same.
fn duties(h: &Harness) {
    for (id, name) in [("dev", "顾远"), ("web", "方宁")] {
        let e = janus_library::testkit::test_employee(id, json!({ "agent": "fake", "name": name, "duty": "写代码" }));
        h.app.library.save_employee(&input(e)).unwrap();
    }
}

/// The chat sees how much each employee is used and where it is, suggests a merge, and is refused
/// one that cannot be; nothing changes until the person accepts, and then the one merged away takes
/// nothing new.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_suggests_and_the_person_decides() {
    let h = harness("tidy", &[("lead", false), ("m1", true)], json!({}));
    let hc = tool_chat(&h, true).await;
    duties(&h);
    let team = json!({ "name": "前端组", "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "web" }] });
    let preset = h.app.library.save_preset(&input(team)).unwrap();

    let (text, _) = hc.call("list_employees", json!({})).await;
    let listed: Vec<Value> = serde_json::from_str(&text).unwrap();
    let of = |id: &str| listed.iter().find(|e| e["id"] == id).unwrap();
    assert_eq!(of("m1")["usage"], "最近 30 天 1 件活，今天用过", "this chat");
    assert_eq!((&of("web")["usage"], &of("web")["presets"]), (&json!("还没用过"), &json!(["前端组"])));

    for (args, why) in [
        (json!({}), "suggestions"),
        (json!({ "suggestions": [{ "drop": { "who": "web" }, "why": "x" }] }), "drop"),
        (json!({ "suggestions": [{ "archive": { "who": "web" }, "why": "x" }] }), "团队预设「前端组」"),
        (json!({ "suggestions": [{ "archive": { "who": "m1" }, "why": "x" }] }), "你自己"),
    ] {
        let (text, err) = hc.call("propose_tidy", args).await;
        assert!(err && text.contains(why), "{why}: {text}");
    }
    assert!(h.app.library.tidy(Lang::Zh).unwrap().suggestions.is_empty(), "nothing wrong is kept");

    let args = json!({ "suggestions": [{ "merge": { "from": ["web"], "into": "dev" }, "why": "都在写代码" }] });
    let (text, err) = hc.call("propose_tidy", args).await;
    assert!(!err && text.contains("已交给用户：把方宁并进顾远"), "{text}");
    assert!(h.app.library.preset(&preset.id).unwrap().seats.iter().any(|s| s.who == One::Employee("web".into())));

    let base = format!("http://{}", h.app.k.cfg.addr);
    let http = crate::api::as_this_mac(&h.app.k.cfg.layout);
    let send = |req: reqwest::RequestBuilder| async move {
        let res = req.send().await.unwrap();
        let (status, body) = (res.status().as_u16(), res.text().await.unwrap());
        (status, serde_json::from_str::<Value>(&body).unwrap_or(Value::Null))
    };
    let (_, view) = send(http.get(format!("{base}/api/employees/tidy"))).await;
    let n = view["suggestions"][0]["n"].as_i64().unwrap();
    let decide = |body: Value| {
        http.post(format!("{base}/api/employees/tidy/{n}"))
            .header("content-type", "application/json")
            .body(body.to_string())
    };
    assert_ne!(send(decide(json!({}))).await.0, 200, "a decision says which");
    let (status, done) = send(decide(json!({ "accept": true }))).await;
    assert_eq!((status, &done["text"]), (200, &json!("已并进顾远，方宁归档了，随时能恢复")), "{done}");
    assert_ne!(send(decide(json!({ "accept": true }))).await.0, 200, "decided once");

    let (_, setup) = send(http.get(format!("{base}/api/setup"))).await;
    let of = |id: &str| setup["employees"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone();
    assert_eq!((&of("web")["archived"], &of("web")["memberChoice"]), (&json!(true), &json!(false)));
    assert_eq!(of("dev")["presets"], json!([{ "id": preset.id, "name": "前端组" }]));
    assert_eq!(of("m1")["usage"]["runs30"], 1);
    let grouped = setup["employeeGroups"].to_string();
    assert!(grouped.contains("\"dev\"") && !grouped.contains("\"web\""), "{grouped}");

    // Nothing new starts with someone archived, from the person or the steward; restored, it does.
    let who = One::Employee("web".into());
    let by = |id: &str, origin| {
        let new = NewChat { id: id.into(), who: who.clone(), text: "你好".into(), ..NewChat::default() };
        SoloStarts::start_chat(&*h.app.solos, new, origin)
    };
    let refused = by("r-u", RunOrigin::User).unwrap_err().to_string();
    assert!(refused.contains("「方宁」已归档"), "{refused}");
    let by_steward = |id| by(id, RunOrigin::Steward);
    assert!(by_steward("r-a").unwrap_err().to_string().contains("已归档"));
    assert!(h.app.library.checked_who(&Who::from(who.clone())).is_err());
    let (status, _) = send(http.post(format!("{base}/api/employees/web/unarchive"))).await;
    assert_eq!(status, 200);
    by_steward("r-b").unwrap();
    // What it is at goes on when it is archived again.
    let (status, _) = send(http.post(format!("{base}/api/employees/web/archive"))).await;
    assert_eq!(status, 200);
    wait_until(&h.app, "r-b", "the reply of someone archived meanwhile", |e| has(e, "member.message")).await;
    assert_eq!(send(http.post(format!("{base}/api/employees/nobody/archive"))).await.0, 404);
}

/// Asking for the list to be looked over starts a chat with the recruiter; without it, or
/// with it archived, it says so and starts none.
#[tokio::test(flavor = "multi_thread")]
async fn the_recruiter_is_asked_to_look_them_over() {
    let h = harness("tidy-ask", &[("lead", false), ("m1", true)], json!({}));
    let recruiter = |extra: Value| {
        let mut e = janus_library::testkit::test_employee("recruiter", extra);
        e["seed"] = janus_library::testkit::seed("recruiter");
        h.app.k.db.put_config(ConfigKind::Employee, "recruiter", &e, now_ms()).unwrap();
    };
    let nobody = || h.app.solos.ask_tidy().unwrap_err().to_string();
    assert!(nobody().contains("招聘顾问"), "{}", nobody());
    recruiter(json!({}));
    assert!(nobody().contains("选好 Agent"), "{}", nobody());
    recruiter(json!({ "agent": "fake" }));
    let with = |id: &str| {
        let row = h.app.k.db.record(id).unwrap().unwrap();
        (row.snapshot["members"][0]["employee"].clone(), row.snapshot["project"].clone())
    };
    let id = h.app.solos.ask_tidy().unwrap();
    assert_eq!(with(&id), (json!("recruiter"), Value::Null), "a temporary chat");
    wait_until(&h.app, &id, "what is asked", |e| {
        e.iter().any(|e| e.kind.as_str() == "user.message" && e.text.contains("数字员工"))
    })
    .await;
    recruiter(json!({ "agent": "fake", "archivedAt": 7 }));
    assert!(nobody().contains("归档"), "{}", nobody());
}
