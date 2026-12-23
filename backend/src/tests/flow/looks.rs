//! Who is which color, with the pictures Janus ships: each default face and default employee by its
//! own, and the people of one record told apart the same way wherever it is shown.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_library::employee::looks::Looks;
use janus_model::employee::hue::Hue;
use janus_model::record::{RecordKind, SoloKind};
use janus_solos::testkit::{cron, loop_input};

async fn read(app: &Arc<App>, path: &str) -> Value {
    let (status, body) = get(app, path).await;
    assert_eq!(status, 200, "{path}: {body}");
    serde_json::from_str(&body).unwrap()
}

/// Every default face stands on one of the seven colors, in turn, so seven new employees have
/// seven; the default employees are the colors their pictures stand on.
#[tokio::test(flavor = "multi_thread")]
async fn the_shipped_pictures_give_the_colors() {
    let h = harness("looks-shipped", &[("lead", false)], json!({}));
    let (library, turn) = (&h.app.library, Hue::people());
    let of = |id: &str| library.face(&janus_model::who::One::Employee(id.into()), janus_base::lang::Lang::Zh).hue;
    let one = json!({ "id": "one", "name": "一位" });
    library.save_employee(&janus_base::testkit::input(one)).unwrap();
    use base64::Engine;
    for (i, face) in library.faces().iter().enumerate() {
        let png = base64::engine::general_purpose::STANDARD.encode(face.png);
        library.set_employee_avatar("one", &png).unwrap();
        assert_eq!(of("one"), turn[i % 7], "faces/{:02}.png", i + 1);
    }
    library.sync_seeds().unwrap();
    for (id, hue) in [
        ("zhang-yiming", Hue::Violet),
        ("li-yanhong", Hue::Violet),
        ("ma-huateng", Hue::Blue),
        ("qiu-bojun", Hue::Green),
        ("lei-jun", Hue::Orange),
        ("friend", Hue::Pink),
        ("recruiter", Hue::Orange),
    ] {
        assert_eq!(of(id), hue, "{id}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Three to seven people in one task have as many colors, the same in the sidebar, on the timeline
/// and among the members; one of them on a Loop alone has their own, on its card and in its session.
#[tokio::test(flavor = "multi_thread")]
async fn a_records_people_have_the_same_colors_on_every_page() {
    let h = harness("looks-pages", &[("lead", false), ("m1", true)], json!({}));
    let library = &h.app.library;
    library.sync_seeds().unwrap();
    let team = ["zhang-yiming", "li-yanhong", "ma-huateng", "qiu-bojun", "lei-jun", "friend", "recruiter"];
    for n in 3..=team.len() {
        let members: Vec<Value> = team[..n]
            .iter()
            .enumerate()
            .map(|(i, id)| json!({ "id": if i == 0 { "lead" } else { id }, "name": id, "employee": id, "kind": "codex", "lead": i == 0 }))
            .collect();
        let (id, snapshot) = (format!("team{n}"), json!({ "members": members }));
        h.app.k.db.insert_record(&id, RecordKind::Goal, "做一件事", "/tmp", &snapshot, n as i64).unwrap();
        let created = json!({ "ts": 1000, "type": "run.created", "actor": "user", "data": { "goal": "做一件事" } });
        h.app.k.db.insert_event(&janus_agents::testkit::event_from_json(&id, &created)).unwrap();

        let listed = read(&h.app, "/api/records").await;
        let row = listed["records"].as_array().unwrap().iter().find(|r| r["id"] == id.as_str()).unwrap().clone();
        let in_list: HashMap<String, Value> = row["people"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["id"].as_str().unwrap().to_string(), p["hue"].clone()))
            .collect();
        let colors: std::collections::HashSet<String> = in_list.values().map(Value::to_string).collect();
        assert_eq!((in_list.len(), colors.len()), (n, n), "{in_list:?}");
        assert_eq!(in_list["zhang-yiming"], "violet", "the lead keeps its own");

        let layout = janus_view::Layout::default();
        let view = json!(h.app.pages.record_view(&id, None, janus_base::lang::Lang::Zh, layout).unwrap().unwrap());
        for (i, employee) in team[..n].iter().enumerate() {
            let (track, member) = (&view["timeline"]["tracks"][i]["person"], &view["members"][i]);
            assert_eq!((&track["hue"], &member["hue"]), (&in_list[*employee], &in_list[*employee]), "{employee}");
            assert_eq!(track["employee"], *employee);
        }
    }

    let bound = serde_json::from_value(json!({ "agent": "fake" })).unwrap();
    library.bind_employee("li-yanhong", &bound).unwrap();
    let watch = json!({ "by": { "employee": "li-yanhong" }, "prompt": "看", "schedule": cron("0 9 * * *") });
    let made = h.app.solos.create_loop("ws", loop_input(&h.app.solos, watch)).await.unwrap();
    let shown = read(&h.app, "/api/loops").await;
    let card = shown["loops"].as_array().or(shown.as_array()).unwrap().iter().find(|l| l["id"] == made["id"]).unwrap();
    assert_eq!(card["byPerson"]["hue"], "violet");
    let looks: Looks = library.looks().unwrap();
    let session = h.app.k.db.record(made["solo"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!(session.kind, RecordKind::Solo(SoloKind::Loop));
    assert_eq!(looks.of_members(&session.snapshot["members"]).get("li-yanhong"), Some(&Hue::Violet));
    let _ = std::fs::remove_dir_all(&h.dir);
}
