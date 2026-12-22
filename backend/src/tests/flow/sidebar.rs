//! Flow tests of the sidebar and the list of the records (`Holding::sidebar`, `Holding::records`):
//! goal runs and chats together, by project, by state, and page by page.

use super::*;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_kernel::testkit::TestRecords;
use janus_library::project::Project;
use janus_model::record::{RecordKind, SoloKind};
use janus_solos::testkit::{cron, new_loop};

const CHAT: RecordKind = RecordKind::Solo(SoloKind::Chat);

/// A project of the Agent itself in a folder of its own.
fn project(h: &Harness, name: &str) -> Project {
    let dir = h.dir.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let input = json!({ "name": name, "path": dir, "who": { "agent": "fake" } });
    h.app.library.save_project(&janus_base::testkit::input(input)).unwrap()
}

/// What a snapshot keeps of a record made in project `id`, by the lead and m1, or by the Agent
/// itself.
fn snapshot(id: Option<&str>, team: bool) -> Value {
    let m1 =
        json!({ "id": "m1", "name": "小明", "employee": "m1", "kind": "codex", "color": "#111111", "lead": !team });
    let lead = json!({ "id": "lead", "name": "Fake", "employee": "", "agent": "fake", "kind": "codex", "lead": true });
    let mut s = json!({ "members": if team { vec![m1, lead] } else { vec![m1] } });
    if let Some(id) = id {
        s["project"] = json!({ "id": id, "name": format!("{id} 当时的名字"), "path": "/tmp/x", "sharedContext": "长" });
    }
    s
}

fn at<'a>(sidebar: &'a Value, list: &str, id: &str) -> &'a Value {
    sidebar[list].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap_or(&Value::Null)
}

fn ids(records: &Value) -> Vec<&str> {
    records.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect()
}

async fn read(h: &Harness, path: &str) -> Value {
    let (status, body) = get(&h.app, path).await;
    assert_eq!(status, 200, "{path}: {body}");
    serde_json::from_str(&body).unwrap()
}

/// A project lists its five latest records and every one that waits on the person, the rest
/// counted; a removed project's records stay under the name it had; the temporary chats are apart;
/// and all of them are there by state. A Loop's own session and a consolidation are in none.
#[tokio::test(flavor = "multi_thread")]
async fn the_sidebar_sorts_everything_done_by_project_and_by_state() {
    let h = harness("sidebar", &[("lead", false), ("m1", true)], json!({}));
    let (db, side) = (&h.app.k.db, project(&h, "旁边"));
    for i in 0..8 {
        db.insert_record(&format!("g{i}"), RecordKind::Goal, "做一件事", "/tmp", &snapshot(Some("ws"), true), i)
            .unwrap();
        db.set_run_status(&format!("g{i}"), if i == 0 { RecordStatus::Failed } else { RecordStatus::Cancelled })
            .unwrap();
    }
    db.insert_record("talk", CHAT, "随口问一句", "/tmp", &snapshot(None, false), now_ms()).unwrap();
    db.insert_record(
        "tidy",
        RecordKind::Solo(SoloKind::Consolidation),
        "整理",
        "/tmp",
        &snapshot(Some("ws"), false),
        9,
    )
    .unwrap();
    db.insert_record("old", CHAT, "以前的事", "/tmp", &snapshot(Some(&side.id), false), 1).unwrap();
    let (_, watch) = new_loop(&h.app.solos, "看看有什么新 issue", cron("0 * * * *"), false).await;
    h.app.library.delete_project(&side.id).unwrap();

    let sidebar = read(&h, "/api/sidebar?lang=zh").await;
    let ws = at(&sidebar, "projects", "ws");
    assert_eq!(ids(&ws["records"]), ["g7", "g6", "g5", "g4", "g3", "g0"], "the failed one waits, however old");
    assert_eq!((&ws["more"], &ws["waiting"], &ws["working"]), (&json!(2), &json!(1), &json!(0)));
    assert_eq!((&ws["loops"]["count"], &ws["loops"]["waiting"]), (&json!(1), &json!(0)));
    assert!(ws["loops"]["line"].as_str().unwrap().ends_with(":00"), "when it wakes: {}", ws["loops"]);

    let failed = &ws["records"][5];
    assert_eq!((&failed["owner"], &failed["waiting"], &failed["time"]), (&json!("run"), &json!(1), &json!("失败了")));
    assert_eq!(ws["records"][0]["time"], "已停止");
    let people = &failed["people"];
    assert_eq!((&people[0]["name"], &people[0]["agentKind"]), (&json!("Fake"), &json!("codex")), "the lead first");
    assert_eq!((&people[1]["name"], &people[1]["initials"]), (&json!("小明"), &json!("小明")));
    assert!(people[1].get("agentKind").is_none(), "a digital employee is drawn as itself");
    let kept = &failed["snapshot"];
    assert!(kept.get("members").is_none() && kept["project"].get("sharedContext").is_none(), "{kept}");

    assert_eq!(ids(&sidebar["loose"]), ["talk"]);
    assert_eq!((&sidebar["loose"][0]["owner"], &sidebar["loose"][0]["project"]), (&json!("solo"), &Value::Null));
    assert!(sidebar["loose"][0]["time"].as_str().unwrap().contains(':'), "it moved today");
    let gone = at(&sidebar, "removed", &side.id);
    assert_eq!((ids(&gone["records"]), &gone["name"]), (vec!["old"], &json!(format!("{} 当时的名字", side.id))));
    assert_eq!(*at(&sidebar, "projects", &side.id), Value::Null);

    let states: Vec<_> = sidebar["byState"].as_array().unwrap().iter().map(|g| (&g["key"], &g["label"])).collect();
    assert_eq!(states, [(&json!("waiting"), &json!("等你")), (&json!("other"), &json!("其他"))]);
    assert_eq!(ids(&sidebar["byState"][0]["records"]), ["g0"]);
    let other = ids(&sidebar["byState"][1]["records"]);
    assert_eq!((other.len(), other[0]), (9, "talk"));
    let all = sidebar.to_string();
    assert!(!all.contains("\"tidy\"") && !all.contains(&watch), "{all}");

    // Let go, the failed one is old like the rest.
    h.app.holding.mark_inbox("g0/failed", Some(janus_holding::inbox::marks::InboxMark::Ignored)).unwrap();
    let sidebar = read(&h, "/api/sidebar?lang=en").await;
    let ws = at(&sidebar, "projects", "ws");
    assert_eq!((ids(&ws["records"]).len(), &ws["more"], &ws["waiting"]), (5, &json!(3), &json!(0)));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat is at work while its agent is in a turn, and at rest again after it, though its session
/// stays open.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_is_at_work_only_in_a_turn() {
    let h = harness("sidebar-turn", &[("lead", false), ("m1", true)], json!({}));
    let id = janus_solos::testkit::chat(&h.app.solos, "m1", "慢慢来 [slow]").await;
    let first = || {
        let mut s = h.app.holding.sidebar(janus_base::lang::Lang::Zh).unwrap();
        let group = s.by_state.remove(0);
        (group.key.as_str(), group.records[0].time.clone())
    };
    wait_until(&h.app, &id, "the turn", |e| has(e, "session.prompt")).await;
    let busy = settle(&h.app, Duration::from_secs(10), || first() == ("working", "进行中".into())).await;
    assert!(busy, "{:?}", first());
    act(&h, &id, json!({ "type": "interrupt", "member": "lead" }));
    let rested = settle(&h.app, Duration::from_secs(20), || first().0 == "other").await;
    assert!(rested && first().1.contains(':'), "{:?}", first());
    assert!(h.app.k.db.record(&id).unwrap().unwrap().status.is_active(), "its session is open");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The records page newest first with goal runs and chats in one order, each once; a project's, the
/// temporary chats' and a Loop's are lists of their own.
#[tokio::test(flavor = "multi_thread")]
async fn the_records_page_together() {
    let h = harness("records", &[("lead", false), ("m1", true)], json!({}));
    let db = &h.app.k.db;
    for i in 0..10 {
        let project = if i % 3 == 0 { None } else { Some("ws") };
        let kind = if i % 2 == 0 { RecordKind::Goal } else { CHAT };
        // Two share each millisecond.
        db.insert_record(&format!("r{i}"), kind, "x", "/tmp", &snapshot(project, false), i / 2).unwrap();
    }
    let from = RecordOrigin::Loop { loop_id: "l1".into(), dispatch_key: "k".into(), source_url: None };
    db.insert_solo("found", (SoloKind::Chat, &from), "x", "/tmp", &snapshot(Some("ws"), false), 0).unwrap();

    let mut seen = vec![];
    let mut path = "/api/records?limit=4&lang=zh".to_string();
    loop {
        let page = read(&h, &path).await;
        seen.extend(ids(&page["records"]).into_iter().map(str::to_owned));
        let Some(next) = page["next"].as_str() else { break };
        path = format!("/api/records?limit=4&lang=zh&cursor={next}");
    }
    assert_eq!(seen, ["r9", "r8", "r7", "r6", "r5", "r4", "r3", "r2", "r1", "r0", "found"]);
    let of = async |q: &str| ids(&read(&h, &format!("/api/records?{q}")).await["records"]).join(" ");
    assert_eq!(of("project=ws").await, "r8 r7 r5 r4 r2 r1 found");
    assert_eq!(of("loose=1").await, "r9 r6 r3 r0");
    assert_eq!(of("loop=l1").await, "found");
    for wrong in ["cursor=x", "project=ws&loose=1", "limit=x"] {
        assert_eq!(get(&h.app, &format!("/api/records?{wrong}")).await.0, 400, "{wrong}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A project from a Git repository is answered at once with its clone, which the sidebar lists until
/// the project is there; each step reaches the app as a change of its projects.
#[tokio::test(flavor = "multi_thread")]
async fn a_cloned_project_is_in_the_sidebar_from_the_start() {
    let h = harness("sidebar-clone", &[("lead", false), ("m1", true)], json!({}));
    let (of, into) = (h.dir.join("remote/calc"), h.dir.join("code"));
    std::fs::create_dir_all(&of).unwrap();
    std::fs::create_dir_all(&into).unwrap();
    std::fs::write(of.join("a.txt"), "a").unwrap();
    janus_base::testkit::git(&of, &["init", "-q"]);
    janus_base::testkit::git(&of, &["add", "a.txt"]);
    janus_base::testkit::git(&of, &["commit", "-qm", "a"]);
    let ask = |url: String| json!({ "from": { "git": { "url": url, "into": into } }, "who": { "agent": "fake" } });

    let mut heard = h.app.k.changes.subscribe();
    let clone = post_ok(&h, "/api/setup/projects?lang=zh", ask(format!("file://{}", of.display()))).await;
    let id = clone["cloning"]["id"].as_str().unwrap().to_string();
    assert_eq!((&clone["cloning"]["name"], &clone["cloning"]["state"]), (&json!("calc"), &json!("cloning")));
    let there = settle(&h.app, Duration::from_secs(30), || {
        h.app.library.find_project(&id).unwrap().is_some() && h.app.library.cloning().is_empty()
    })
    .await;
    assert!(there, "the project comes");
    let sidebar = read(&h, "/api/sidebar?lang=zh").await;
    assert_eq!((&sidebar["cloning"], &at(&sidebar, "projects", &id)["name"]), (&json!([]), &json!("calc")));
    let told =
        std::iter::from_fn(|| heard.try_recv().ok()).filter(|c| matches!(c, janus_kernel::Change::Projects)).count();
    assert!(told >= 2, "the start and the end are told: {told}");

    let gone = post_ok(&h, "/api/setup/projects?lang=zh", ask("file:///nowhere/gone.git".into())).await;
    let id = gone["cloning"]["id"].as_str().unwrap().to_string();
    assert!(settle(&h.app, Duration::from_secs(30), || h.app.library.cloning().is_empty()).await);
    let sidebar = read(&h, "/api/sidebar?lang=zh").await;
    let row = at(&sidebar, "cloning", &id);
    assert_eq!((&row["state"], &row["line"]), (&json!("failed"), &json!("没克隆下来")), "{row}");
    assert!(row["why"].as_str().is_some_and(|w| w.contains("gone")), "{row}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
