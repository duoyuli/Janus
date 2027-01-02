//! What the steward's page shows of the records it dealt with, over HTTP as the apps read it: the work it
//! handed out and what a record asks as cards that say how they stand now, what else it did as lines, and a
//! draft with where it goes, put back after the person said no.

use super::steward::{lead_ready, say, wait_note, with_project_hub, with_steward};
use super::steward_named::{ask, last, notes, turn_over};
use super::*;
use janus_kernel::records::RecordOrigin;
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::messages::HandedBy;
use janus_steward::store::projects::{StewardProjectsDb, TeamMessageKind};
use janus_steward::testkit::typed;

pub(super) async fn page(h: &Harness) -> Value {
    let (status, body) = get(&h.app, "/api/steward?lang=zh").await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// The newest of the page's messages of `kind`.
pub(super) async fn newest(h: &Harness, kind: &str) -> Value {
    let page = page(h).await;
    page["messages"].as_array().unwrap().iter().rfind(|m| m["kind"] == kind).unwrap().clone()
}

/// The words of a line, its places as they read.
pub(super) fn line(act: &Value) -> String {
    let spans: String = act["spans"].as_array().unwrap().iter().map(|s| s["text"].as_str().unwrap()).collect();
    spans + act["said"].as_str().unwrap_or_default()
}

/// Work handed out is a card under the answer, which follows the work: at work, then stopped. A 项目主控
/// whose own turn is over is at work while what it handed out is, and stopping it lists that, to stop one
/// by one. Each opens its record; once that is deleted, a line says so.
#[tokio::test(flavor = "multi_thread")]
async fn work_handed_out_stands_under_the_answer_as_it_is_now() {
    let h = notes("steward-shown-work");
    ask(&h, "说明太乱了，理一理", "dispatch", json!({ "project": "笔记", "goal": "理一理说明 [slow]" })).await;
    let desk = last(&h);
    wait_until(&h.app, &desk, "at work", |e| has(e, "session.prompt")).await;
    let answer = newest(&h, "reply").await;
    let card = &answer["dispatched"][0];
    let shown = |c: &Value| ["id", "owner", "title", "to"].map(|k| c[k].as_str().unwrap().to_string());
    assert_eq!(shown(card), [desk.as_str(), "solo", "理一理说明 [slow]", "交给笔记项目的主控"].map(String::from));
    assert_eq!((&card["state"]["text"], &card["canStop"]), (&json!("干活中"), &json!(true)), "{card}");
    assert_eq!(answer["kept"], json!([]), "told once");
    let listed = page(&h).await["projects"]["dispatched"][0].clone();
    assert_eq!((&listed["solo"], &listed["state"]), (&json!(desk), &card["state"]["text"]), "one name on both sides");

    let out = NewChat { who: One::Agent("fake".into()), project: "ws".into(), ..Default::default() };
    let out = h.app.solos.start_chat(out, RecordOrigin::Chat { chat_id: desk.clone() }).unwrap();
    let solo = h.app.solos.solo(&out).unwrap();
    let said = h.app.sessions.post_from_dispatcher(&*solo, HandedBy::Chat("项目主控"), "改说明 [slow]");
    h.app.sessions.send_steer(&*solo, janus_session::SendTo::LEAD, janus_session::Steer::Message(said)).unwrap();
    wait_until(&h.app, &out, "at work", |e| has(e, "session.prompt") && !turn_over(e)).await;
    ask(&h, "主控先停", "stop", json!({ "id": desk, "reason": "先想想" })).await;
    let answer = newest(&h, "reply").await;
    let act = &answer["acts"][0];
    assert_eq!(line(act), "停下「理一理说明 [slow]」这一轮：先想想", "{answer}");
    assert_eq!(act["spans"][1]["open"], json!({ "kind": "record", "id": desk, "owner": "solo" }));
    let left = &act["body"]["items"];
    assert_eq!((&act["body"]["kind"], left.as_array().unwrap().len()), (&json!("work"), 1), "{act}");
    assert_eq!((&left[0]["id"], &left[0]["canStop"]), (&json!(out), &json!(true)), "{left}");
    assert_eq!(left[0]["told"], "项目主控", "who dispatched it hears of it, not the steward: {left}");

    ask(&h, "那个也停", "stop", json!({ "id": out })).await;
    wait_until(&h.app, &out, "stopped", turn_over).await;
    let view = page(&h).await;
    let acts: Vec<&Value> =
        view["messages"].as_array().unwrap().iter().flat_map(|m| m["acts"].as_array()).flatten().collect();
    assert_eq!(acts.len(), 2, "{acts:?}");
    assert!(acts.iter().all(|a| a["body"].is_null()), "nothing it left goes on any more: {acts:?}");

    let deleted = mac(&h.app).delete(format!("http://{}/api/solos/{desk}", h.app.k.cfg.addr)).send().await.unwrap();
    assert_eq!(deleted.status(), 200);
    let view = page(&h).await;
    let first = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "reply").unwrap();
    assert!(first["dispatched"].is_null(), "{first}");
    assert_eq!(
        (line(&first["acts"][0]).as_str(), &first["acts"][0]["tail"]),
        ("交给笔记项目的主控：理一理说明 [slow]", &json!("已经删了"))
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A question that comes into the conversation is a card there, under its number; the person answers it
/// with the card's own request, or the steward passes it on, and either way the card says so.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_record_asks_is_a_card_that_answers_it() {
    let h = notes("steward-shown-asks");
    let run = h.app.runs.enqueue(ws_goal("人自己提的")).await.unwrap();
    lead_ready(&h.app, &run).await;
    let question = |q: &str| json!({ "question": q, "options": ["A", "B"] });
    let (text, err) = tool(&h.app, &run, "lead", "ask", question("先用哪个？")).await;
    assert!(!err, "{text}");
    wait_note(&h.app, TeamMessageKind::Question).await;
    let view = page(&h).await;
    let note = view["messages"].as_array().unwrap().iter().rfind(|m| m["kind"] == "team").unwrap();
    let asked = &note["asked"][0];
    assert_eq!((&asked["code"], &asked["text"], &asked["you"]), (&json!("#1"), &json!("先用哪个？"), &json!(true)));
    assert_eq!(asked["from"][1]["open"], json!({ "kind": "record", "id": run, "owner": "run" }), "{asked}");
    assert_eq!(note["parts"]["words"], "", "the card says it");
    let (_, english) = get(&h.app, "/api/steward?lang=en").await;
    let english: Value = serde_json::from_str(&english).unwrap();
    let head =
        &english["messages"].as_array().unwrap().iter().find(|m| m["id"] == note["id"]).unwrap()["parts"]["head"];
    assert!(head.as_str().unwrap().starts_with("◆ The "), "a line of its own begins as one: {head}");
    let card = &view["cards"][0];
    assert_eq!(card["key"], format!("{run}/{}", asked["key"].as_str().unwrap()), "{card}");
    assert_eq!((&card["of"]["id"], &card["code"]), (&json!(run), &json!("#1")));

    let mut body = card["reply"]["body"].clone();
    body[card["reply"]["pick"].as_str().unwrap()] = json!("B");
    post_ok(&h, &format!("/api/runs/{run}/actions"), body).await;
    let view = page(&h).await;
    let note = view["messages"].as_array().unwrap().iter().rfind(|m| m["kind"] == "team").unwrap();
    let asked = &note["asked"][0];
    assert_eq!((&asked["you"], &asked["answer"]), (&json!(false), &json!("你回答：B")), "{asked}");
    let lead = card["of"]["by"].clone();
    assert!(lead["name"].is_string() && asked["face"] == lead, "answered, it still has the face of who asked: {asked}");
    assert_eq!(view["cards"], json!([]), "nothing left to answer");

    let (text, err) = tool(&h.app, &run, "lead", "ask", question("再用哪个？")).await;
    assert!(!err, "{text}");
    for _ in 0..300 {
        if h.app.k.db.team_message_numbered(2).unwrap().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    say(&h.app, &format!("#2 选 A\ncall send {}", json!({ "to": "#2", "text": "选 A" }))).await;
    assert_eq!(line(&newest(&h, "reply").await["acts"][0]), "回答「人自己提的」：A");
    let answers: Vec<Value> = page(&h).await["messages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["asked"].as_array().cloned().unwrap_or_default())
        .map(|a| a["answer"].clone())
        .collect();
    assert_eq!(answers, [json!("你回答：B"), json!("你让管家转达，回答：A")]);

    // Ended, it is read once and kept as it was; its answers still show.
    act(&h, &run, json!({ "type": "cancel" }));
    wait_status(&h.app, &run, "cancelled").await;
    let (once, again) = (page(&h).await, page(&h).await);
    assert_eq!(once["messages"], again["messages"]);
    assert!(once["messages"].to_string().contains("你让管家转达，回答：A"));

    // Deleted, there is no card to draw: the note says in words what was asked.
    let deleted = mac(&h.app).delete(format!("http://{}/api/runs/{run}", h.app.k.cfg.addr)).send().await.unwrap();
    assert_eq!(deleted.status(), 200);
    let note = newest(&h, "team").await;
    assert!(note["asked"].is_null() && note["parts"]["words"].as_str().unwrap().contains("再用哪个？"), "{note}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A draft says where it goes and what that means. One the person said no to can be put back as it was,
/// while it could still go and its message has not gone there since; nobody without the token puts it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_not_wanted_is_put_back() {
    let h = harness("steward-shown-draft", &[("lead", false)], json!({}));
    with_steward(&h);
    with_project_hub(&h);
    let goal = |to: Value| {
        let mut args = json!({ "project": "ws", "goal": "修白屏" });
        args["to"] = to;
        format!("call dispatch {args}")
    };
    say(&h.app, &format!("{}\n{}", goal(Value::Null), goal(json!("ws-team")))).await;
    let drafts = page(&h).await["projects"]["drafts"].clone();
    let says = |d: &Value| (d["to"].as_str().unwrap().to_string(), d["how"].as_str().unwrap().to_string());
    let (to, how) = says(&drafts[0]);
    assert_eq!((to.as_str(), how.as_str()), ("交给 ws 项目的主控", "它先弄清背景，再决定派给谁，做完由它核对。"));
    let (to, how) = says(&drafts[1]);
    assert_eq!(
        (to.as_str(), how.as_str()),
        ("在 ws 里交给团队「ws」", "你点了名，所以不经过项目主控，结果由你自己看。")
    );

    // Its card says that it waits, so the answer does not; nor what the person decided, where they did.
    let said = async || {
        let answer = newest(&h, "reply").await;
        let acts = answer["acts"].as_array().cloned().unwrap_or_default();
        let kept = answer["kept"].as_array().unwrap().iter().map(|k| k.to_string()).collect::<String>();
        (acts.iter().map(|a| format!("{} · {}", line(a), a["tail"].as_str().unwrap_or_default())).collect(), kept)
    };
    let nothing: (Vec<String>, String) = (vec![], String::new());
    assert_eq!(said().await, nothing);

    let id = drafts[0]["id"].as_str().unwrap().to_string();
    let at = |what: &str| format!("/api/steward/dispatches/{id}/{what}");
    let (status, refused) = post(&h.app, &at("reopen"), json!({})).await;
    assert!(status >= 400 && refused.to_string().contains("不用放回来"), "it waits already: {refused}");
    post_ok(&h, &at("decline"), json!({})).await;
    assert_eq!(page(&h).await["projects"]["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(said().await, nothing);
    let bare = reqwest::Client::new().post(format!("http://{}{}", h.app.k.cfg.addr, at("reopen")));
    assert_eq!(bare.json(&json!({})).send().await.unwrap().status(), 401);
    post_ok(&h, &at("reopen"), json!({})).await;
    assert_eq!(page(&h).await["projects"]["drafts"], drafts, "as it was");

    // Declined again and too old, it stays so; so does one whose message went there since, and one sent.
    post_ok(&h, &at("decline"), json!({})).await;
    let created = |ms: i64| {
        let db = h.app.k.db.conn();
        db.execute("UPDATE steward_dispatches SET created_at = created_at + ?1 WHERE id = ?2", (ms, &id)).unwrap();
    };
    created(-25 * 3_600_000);
    assert_eq!(said().await, nothing, "they said no before it lapsed");
    let (status, old) = post(&h.app, &at("reopen"), json!({})).await;
    assert!(status >= 400 && old.to_string().contains("已经过期"), "{old}");
    created(25 * 3_600_000);
    let mut twin = h.app.k.db.dispatch(&id).unwrap().unwrap();
    (twin.id, twin.state) = ("d-twin".into(), janus_steward::store::projects::DispatchState::Draft);
    h.app.k.db.put_dispatch(&twin).unwrap();
    let (status, twice) = post(&h.app, &at("reopen"), json!({})).await;
    assert!(status >= 400 && twice.to_string().contains("后来已经交给过它"), "{twice}");
    h.app.steward.decline_steward_draft("d-twin").unwrap();
    post_ok(&h, &at("reopen"), json!({})).await;
    created(-25 * 3_600_000);
    let lapsed = said().await;
    assert_eq!(lapsed.0, ["没有派出「修白屏」 · 等了 24 小时没有确认，已经过期"], "nobody decided it");
    created(25 * 3_600_000);
    h.app.steward.send_steward_draft(&id, typed(json!({})), janus_steward::store::Via::App).unwrap();
    let (status, sent) = post(&h.app, &at("reopen"), json!({})).await;
    assert!(status >= 400 && sent.to_string().contains("不用放回来"), "{sent}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Under an answer stands how often it looked at how things stand and was turned back, each a click away,
/// and in amber what was refused and stayed undone; what it did put right is only counted. In both languages,
/// and an answer from before they were kept shows none.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_says_what_it_looked_at_and_did_not_get_done() {
    let h = harness("steward-shown-calls", &[("lead", false)], json!({}));
    with_steward(&h);
    let run = h.app.runs.enqueue(ws_goal("改导出")).await.unwrap();
    lead_ready(&h.app, &run).await;
    let call = |tool: &str, args: Value| format!("call {tool} {args}");
    let lines = |acts: &Value| acts.as_array().map_or(vec![], |a| a.iter().map(line).collect::<Vec<_>>());

    say(&h.app, &[call("status", json!({})), call("status", json!({ "id": run }))].join("\n")).await;
    let looked = newest(&h, "reply").await;
    assert_eq!(looked["calls"]["line"], "看进展 2 次", "{looked}");
    assert_eq!(lines(&looked["calls"]["acts"]), ["看进展", "看「改导出」"]);
    assert_eq!(looked["calls"]["acts"][1]["spans"][1]["open"], json!({ "kind": "record", "id": run, "owner": "run" }));
    assert!(looked["acts"].is_null(), "nothing to say of a look: {looked}");

    // Refused: said in amber, and not counted as well.
    let nowhere = json!({ "project": "没有的项目", "goal": "修白屏\n首页打不开" });
    let undone = [
        call("dispatch", nowhere.clone()),
        call("send", json!({ "to": "#9", "text": "A" })),
        call("stop", json!({ "id": "r-gone" })),
        call("stop", json!({ "id": "r-gone" })),
    ];
    let said = say(&h.app, &undone.join("\n")).await;
    assert!(said.contains("没有叫「没有的项目」的项目"), "{said}");
    let failed = newest(&h, "reply").await;
    assert_eq!(lines(&failed["acts"]), ["没有派出「修白屏」", "没有回答 #9：A", "没有停下那件活"], "{failed}");
    assert!(failed["acts"].as_array().unwrap().iter().all(|a| a["tone"] == "amber"), "{failed}");
    assert_eq!(failed["calls"]["line"], "退回 1 次", "the stop refused twice is said once: {failed}");

    // Put right in the same turn: only counted.
    let right = json!({ "project": "ws", "to": "ws-team", "goal": "修白屏" });
    let righted = [call("status", json!({ "id": "没有的" })), call("dispatch", nowhere), call("dispatch", right)];
    say(&h.app, &format!("让团队做：修白屏\n{}", righted.join("\n"))).await;
    let righted = newest(&h, "reply").await;
    assert!(righted["acts"].is_null(), "{righted}");
    assert_eq!(righted["calls"]["line"], "退回 2 次", "{righted}");
    assert!(lines(&righted["calls"]["acts"]).contains(&"没有派出「修白屏」".to_string()), "{righted}");

    // Two to stop: the one that went through does not hide the one that did not.
    let other = h.app.runs.enqueue(ws_goal("改首页")).await.unwrap();
    say(&h.app, &call("stop", json!({ "id": run }))).await;
    let both = [&run, &other].map(|id| call("stop", json!({ "id": id, "reason": "先不做" })));
    say(&h.app, &format!("两个都停\n{}", both.join("\n"))).await;
    let both = newest(&h, "reply").await;
    let said = lines(&both["acts"]);
    assert!(
        said.contains(&"没有停下「改导出」".into()) && said.iter().any(|s| s.contains("「改首页」：先不做")),
        "{both}"
    );
    assert!(both["calls"].is_null(), "nothing was put right: {both}");

    let (_, english) = get(&h.app, "/api/steward?lang=en").await;
    let english: Value = serde_json::from_str(&english).unwrap();
    let of = |id: &Value| english["messages"].as_array().unwrap().iter().find(|m| m["id"] == *id).unwrap().clone();
    assert_eq!(of(&looked["id"])["calls"]["line"], "Checked progress 2 times");
    assert_eq!(lines(&of(&failed["id"])["acts"])[0], "Did not hand out “修白屏”");
    assert_eq!(of(&righted["id"])["calls"]["line"], "Turned back 2 times");

    h.app.k.db.conn().execute("UPDATE steward_messages SET calls = '[]'", []).unwrap();
    let old = page(&h).await;
    for m in old["messages"].as_array().unwrap() {
        assert!(m["calls"].is_null() && (m["id"] != failed["id"] || m["acts"].is_null()), "{m}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A turn that did something and then failed says what it did, for the person to know of; one that did
/// nothing leaves no answer.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_failed_turn_did_is_still_shown() {
    let h = harness("steward-shown-failed", &[("lead", false)], json!({}));
    with_steward(&h);
    let run = h.app.runs.enqueue(ws_goal("改导出")).await.unwrap();
    lead_ready(&h.app, &run).await;
    let fails = async |text: String| {
        let failed = janus_steward::testkit::answered(&h.app.steward, typed(json!({ "text": text }))).await;
        assert!(failed.is_err(), "{failed:?}");
        janus_steward::testkit::idle(&h.app.steward).await;
    };
    let replies = async || {
        let page = page(&h).await;
        page["messages"].as_array().unwrap().iter().filter(|m| m["kind"] == "reply").cloned().collect::<Vec<_>>()
    };
    fails("call status {}\nfail 断了".into()).await;
    assert!(replies().await.is_empty(), "it did nothing");
    let send = json!({ "to": run, "text": "加上暗色" });
    fails(format!("加上暗色\ncall status {{}}\ncall send {send}\nfail 断了")).await;
    let said = replies().await;
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0]["text"].as_str().unwrap().contains("出错前已经做了"), "{said:?}");
    assert_eq!(line(&said[0]["acts"][0]), "告诉「改导出」：加上暗色", "{said:?}");
    assert_eq!(said[0]["calls"]["line"], "看进展 1 次");
    let _ = std::fs::remove_dir_all(&h.dir);
}
