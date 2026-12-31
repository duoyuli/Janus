//! The answers the apps read, as the service gives them: `testdata/replies.json`, which the Mac
//! app's and the Windows app's tests both decode, so what one of them reads by another name than
//! the service writes fails in its own tests.

use super::*;
use janus_base::paths::Written;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::chat::NewChat;
use janus_model::dispatch::{HandedBack, HandedWhy, Merged, MergedBy, WorkDispatched, WorkMerged};
use janus_model::who::One;
use janus_session::messages::HandedBy;
use janus_session::{SendTo, Steer};
use std::collections::BTreeSet;

/// Set to a file, the answers of this run are written there (`just replies`).
const OUT: &str = "JANUS_REPLIES_OUT";

/// The answers' maps from a record's or a project's id: which ids they hold is no part of their shape.
const BY_ID: [&str; 3] = [".inbox.byRun", ".inbox.byProject", ".inbox.projectCounts"];

/// The fields of the answers and the kinds of their values are those the apps' tests are given.
/// What differs from run to run (times, ids, what an agent was quick enough to say in one piece)
/// is no part of the comparison.
#[tokio::test(flavor = "multi_thread")]
async fn the_apps_are_tested_on_what_the_service_answers() {
    let h = harness("replies", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let answers = answers(&h).await;
    let _ = std::fs::remove_dir_all(&h.dir);
    if let Some(out) = std::env::var_os(OUT) {
        std::fs::write(out, serde_json::to_string_pretty(&answers).unwrap() + "\n").unwrap();
        return;
    }
    let kept = std::fs::read(janus_base::testkit::testdata("replies.json")).unwrap();
    let kept = shape(&serde_json::from_slice(&kept).unwrap());
    let now = shape(&answers);
    let gone = beyond(&kept, &now);
    let new = beyond(&now, &kept);
    assert!(
        gone.is_empty() && new.is_empty(),
        "接口的回复变了：运行 just replies 更新 testdata/replies.json，再跑两个应用的测试。\n少了 {gone:#?}\n多了 {new:#?}"
    );
}

/// Everything the first pages of an app read: what is set up, the sidebar, what starting would
/// do, a chat with an answer, one that waits on the person, a team's work, and the two streams.
async fn answers(h: &Harness) -> Value {
    let mut news = Stream::open(h, "/api/stream").await;
    // The scripted agent chats in a folder under a `chats` one.
    let dir = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&dir).unwrap();
    let who = json!({ "agent": "fake" });
    let project = json!({ "name": "笔记", "path": dir, "who": who });
    let project = post_ok(h, "/api/setup/projects?lang=zh", project).await["id"].as_str().unwrap().to_string();
    let projects = news.next(|name, _| name == "projects").await;

    let begin = json!({ "project": project, "who": who, "text": "记一笔 [notice] [write todo.md]" });
    let started = post_ok(h, "/api/start?lang=zh", begin).await;
    let run = news.next(|name, _| name == "run").await;
    let event = news.next(|name, _| name == "event").await;
    let chat = started["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &chat, "the reply", |e| rests_after(e, 1)).await;
    let at = format!("/api/solos/{chat}");
    let record = read(h, &format!("{at}?events=0&lang=zh")).await;
    let view = format!("{at}/view?session=member:lead&events=1&lang=zh");
    let answered = read(h, &view).await;

    let say = |text: &str| json!({ "type": "message", "member": "lead", "text": text });
    let mut own = Stream::open(h, &format!("{at}/stream?after={}", record["seq"])).await;
    act(h, &chat, say("写长一点 [stream]"));
    let live = own.next(|name, d| name == "live" && d["previews"]["member:lead"]["text"].is_string()).await;
    wait_until(&h.app, &chat, "the long reply", |e| rests_after(e, 2)).await;
    act(h, &chat, say("写一份说明 [ask-diff]"));
    wait_until(&h.app, &chat, "the request", |e| has(e, "approval.requested")).await;
    let waiting = read(h, &view).await;

    let goal = delivered_run(h).await;
    let team =
        json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] } });
    let sidebar = read(h, "/api/sidebar?lang=zh").await;

    // In a repository with something not committed, so in a copy, where it changes a file too.
    let begin = json!({ "project": "ws", "who": who, "text": "改一下 [write agent.md]" });
    let in_copy = post_ok(h, "/api/start?lang=zh", begin).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &in_copy, "what is left in the copy", |e| has(e, "chat.changes")).await;
    // Read apart from the sidebar: an answered chat is a first result, and the first steps go with it.
    let with_copy = read(h, "/api/sidebar?lang=zh").await;
    let rows = with_copy["projects"].as_array().unwrap().iter().flat_map(|p| p["records"].as_array().unwrap());
    let row_in_copy = rows.clone().find(|r| r["id"] == in_copy.as_str()).unwrap();
    let hub = dispatching(h).await;
    let answers = json!({
        "setup": read(h, "/api/setup?lang=zh").await,
        "sidebar": sidebar,
        "rowInCopy": row_in_copy,
        "inbox": read(h, "/api/inbox?lang=zh").await,
        "draftForOne": post_ok(h, "/api/start/draft?lang=zh", json!({ "project": project, "who": who })).await,
        "draftForProjectHub": post_ok(h, "/api/start/draft?lang=zh", json!({ "project": "ws", "who": { "employee": "project-hub" } })).await,
        "draftForTeam": post_ok(h, "/api/start/draft?lang=zh", json!({ "project": "ws", "who": team })).await,
        "started": started,
        "record": record,
        "chat": answered,
        "chatWaiting": waiting,
        "chatInCopy": read(h, &format!("/api/solos/{in_copy}/view?session=member:lead&events=1&lang=zh")).await,
        "task": read(h, &format!("/api/runs/{goal}/view?session=member:lead&events=1&lang=zh")).await,
        "chatDispatching": hub.page,
        "chatDispatched": hub.work_page,
        "rowDispatching": hub.row,
        "live": live,
        "notices": { "projects": projects, "run": run, "event": event },
    });
    stop(&h.app).await;
    anywhere(answers, &h.dir, &[(project, "notes"), (chat, "chat"), (goal, "goal")])
}

/// A chat whose digital employee dispatched a piece of work that came back, as the apps read it.
struct Dispatching {
    page: Value,
    work_page: Value,
    row: Value,
}

async fn dispatching(h: &Harness) -> Dispatching {
    let desk = janus_library::testkit::test_employee(
        "project-hub",
        json!({ "name": "项目主控", "agent": "fake", "seed": janus_library::testkit::seed("project-hub") }),
    );
    h.app.k.db.put_config(ConfigKind::Employee, "project-hub", &desk, now_ms()).unwrap();
    let begin = json!({ "project": "ws", "who": { "employee": "project-hub" }, "text": "对账的两个问题" });
    let desk = post_ok(h, "/api/start?lang=zh", begin).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &desk, "the reply", |e| rests_after(e, 1)).await;
    let work = NewChat { who: One::Agent("fake".into()), project: "ws".into(), ..Default::default() };
    let work = h.app.solos.start_chat(work, RecordOrigin::Chat { chat_id: desk.clone() }).unwrap();
    h.app.k.db.set_title(&work, LogOwner::Solo, "改 CSV 导出").unwrap();
    let solo = |id: &str| h.app.solos.solo(id).unwrap();
    let sessions = &h.app.sessions;
    let said =
        sessions.post_from_dispatcher(&*solo(&work), HandedBy::Chat("项目主控"), "改 CSV 导出 [write export.md]");
    sessions.send_steer(&*solo(&work), SendTo::LEAD, Steer::Message(said)).unwrap();
    let dispatched = json!(WorkDispatched { id: work.clone(), owner: LogOwner::Solo });
    sessions.emit(&*solo(&desk), ev(EventKind::WorkDispatched, Actor::Lead, "").data(dispatched));
    wait_until(&h.app, &work, "what is left in the copy", |e| has(e, "chat.changes")).await;
    let back = HandedBack {
        id: work.clone(),
        title: "改 CSV 导出".into(),
        who: "Fake".into(),
        why: HandedWhy::Done,
        until: h.app.k.db.max_seq(&work).unwrap(),
        said: "改好了。\n\n测试都过了。".into(),
        key: None,
    };
    let back = sessions.post_handed_back(&*solo(&desk), &back, "Fake 交回来了");
    sessions.send_steer(&*solo(&desk), SendTo::LEAD, Steer::Message(back)).unwrap();
    wait_until(&h.app, &desk, "the reply to it", |e| rests_after(e, 2)).await;
    // What it did about that work: a word to it, and its result brought to the branch.
    let told = json!({ "callId": "told", "tool": "janus.send", "status": "completed",
                       "args": { "to": work, "text": "表头也要\n\n旧文件不用改。" } });
    sessions.emit(&*solo(&desk), ev(EventKind::ToolCompleted, Actor::Lead, "").data(told));
    let there = Merged {
        branch: "main".into(),
        result: "a1b2c3d4".into(),
        files: Some(2),
        commits: Some(1),
        by: Some(MergedBy::Chat),
        why: "测试都过了".into(),
        ..Merged::default()
    };
    let merged = json!(WorkMerged { id: work.clone(), there });
    sessions.emit(&*solo(&desk), ev(EventKind::WorkMerged, Actor::Lead, "").data(merged));
    // Another piece waits for the person: they answer it on the chat's page or on its own.
    let asks = NewChat { who: One::Agent("fake".into()), project: "ws".into(), ..Default::default() };
    let asks = h.app.solos.start_chat(asks, RecordOrigin::Chat { chat_id: desk.clone() }).unwrap();
    h.app.k.db.set_title(&asks, LogOwner::Solo, "写说明").unwrap();
    let said = sessions.post_from_dispatcher(&*solo(&asks), HandedBy::Chat("项目主控"), "写说明 [ask-diff]");
    sessions.send_steer(&*solo(&asks), SendTo::LEAD, Steer::Message(said)).unwrap();
    // The chat reads it first and leaves it.
    wait_until(&h.app, &asks, "the approval come to the person", |e| has(e, "question.returned")).await;
    wait_until(&h.app, &desk, "its turn over", |e| rests_after(e, 3)).await;
    let page = |id: &str| format!("/api/solos/{id}/view?session=member:lead&events=1&lang=zh");
    let rows = read(h, "/api/sidebar?lang=zh").await;
    let mut rows = rows["projects"].as_array().unwrap().iter().flat_map(|p| p["records"].as_array().unwrap());
    let row = rows.find(|r| r["id"] == desk.as_str()).unwrap().clone();
    Dispatching { page: read(h, &page(&desk)).await, work_page: read(h, &page(&work)).await, row }
}

/// Whether the agent has given `replies` replies and its turn is over.
fn rests_after(evs: &[Event], replies: usize) -> bool {
    count(evs, "member.message") == replies && evs.last().is_some_and(|e| e.kind.as_str() == "member.status")
}

async fn read(h: &Harness, path: &str) -> Value {
    let (status, body) = get(&h.app, path).await;
    assert_eq!(status, 200, "{path}: {body}");
    serde_json::from_str(&body).unwrap()
}

/// `answers` as any computer could have given them: the test's own folder `dir`, its program and
/// the ids `made` are written as others, and of a text pages long the start is enough.
fn anywhere(mut answers: Value, dir: &Path, made: &[(String, &str)]) -> Value {
    use janus_base::sys::RealPath;
    fn told(v: &mut Value, known: &[(String, &str)]) {
        let as_known = |s: &str| known.iter().fold(s.to_string(), |s, (own, other)| s.replace(own, other));
        match v {
            Value::String(s) => *s = clip(&as_known(s), 600),
            Value::Array(items) => items.iter_mut().for_each(|i| told(i, known)),
            Value::Object(fields) => {
                *fields = std::mem::take(fields).into_iter().map(|(name, f)| (as_known(&name), f)).collect();
                fields.values_mut().for_each(|f| told(f, known));
            }
            _ => {}
        }
    }
    let program = std::env::current_exe().unwrap();
    let paths = [
        (dir.real_path().unwrap(), "/work"),
        (dir.into(), "/work"),
        (program.real_path().unwrap(), "/work/janus"),
        (program, "/work/janus"),
    ];
    let mut known = paths.map(|(own, other)| (own.written(), other)).to_vec();
    known.extend_from_slice(made);
    told(&mut answers, &known);
    answers
}

/// An event stream of the service, as an app follows it.
pub(super) struct Stream {
    answer: reqwest::Response,
    read: String,
}

impl Stream {
    pub(super) async fn open(h: &Harness, path: &str) -> Self {
        let answer = mac(&h.app).get(format!("http://{}{path}", h.app.k.cfg.addr)).send().await.unwrap();
        assert_eq!(answer.status(), 200, "{path}");
        Stream { answer, read: String::new() }
    }

    /// The content of the next message `wanted` takes, by its name (empty for one without).
    pub(super) async fn next(&mut self, wanted: impl Fn(&str, &Value) -> bool) -> Value {
        let until = tokio::time::Instant::now() + Duration::from_secs(60);
        loop {
            while let Some((one, rest)) = self.read.split_once("\n\n") {
                let field = |name: &str| one.lines().find_map(|l| l.strip_prefix(name)).unwrap_or_default().trim();
                let data = serde_json::from_str(field("data:")).unwrap_or(Value::Null);
                let taken = wanted(field("event:"), &data);
                self.read = rest.to_string();
                if taken {
                    return data;
                }
            }
            let more = tokio::time::timeout_at(until, self.answer.chunk()).await;
            let more = more.expect("the stream does not say it").unwrap().expect("the stream ended");
            self.read.push_str(std::str::from_utf8(&more).unwrap());
        }
    }
}

/// What `one` has and `other` does not. A field that is null in one of them and something in the
/// other is the same field: how far an agent is when it is read decides which.
fn beyond<'a>(
    one: &'a BTreeSet<(String, &'static str)>,
    other: &BTreeSet<(String, &str)>,
) -> Vec<&'a (String, &'static str)> {
    let known =
        |at: &str, is: &str| other.iter().any(|(o, was)| o == at && (is == "null" || *was == is || *was == "null"));
    one.iter().filter(|(at, is)| !known(at, is)).collect()
}

/// Every field of `v` with the kind of its value, once each: those of a list's items together, of
/// an object that says its `kind` by that kind, and of a map as one: those by event number, and
/// the fields `BY_ID` names.
fn shape(v: &Value) -> BTreeSet<(String, &'static str)> {
    fn walk(v: &Value, at: &str, out: &mut BTreeSet<(String, &'static str)>) {
        let is = match v {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(items) => {
                items.iter().for_each(|i| walk(i, &format!("{at}[]"), out));
                "list"
            }
            Value::Object(fields) => {
                let at = v["kind"].as_str().map_or(at.to_string(), |kind| format!("{at}<{kind}>"));
                let by_id = BY_ID.iter().any(|map| at.ends_with(map));
                for (name, field) in fields {
                    let name = if by_id || name.parse::<u64>().is_ok() { "#" } else { name };
                    walk(field, &format!("{at}.{name}"), out);
                }
                "object"
            }
        };
        out.insert((at.to_string(), is));
    }
    let mut out = BTreeSet::new();
    walk(v, "", &mut out);
    out
}
