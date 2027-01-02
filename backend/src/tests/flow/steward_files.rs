//! A file the person sends the steward from Telegram goes on with the work it is for: to the chat it starts,
//! in a message to one under way, and with the answer to a team's question; as a copy of theirs, named by
//! the steward by number and never by a path.

use super::steward::{handed_to_team, lead_ready, say, wait_note};
use super::steward_telegram::connected;
use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::record::{RecordKind, SoloKind};
use janus_steward::store::StewardDb;
use janus_steward::store::projects::{StewardProjectsDb, TeamMessageKind};
use janus_steward::testkit::telegram::{ME, Telegram};

/// The person sends file `name` with `text` in it; its number.
async fn sends(h: &Harness, t: &Telegram, name: &str, text: &str) -> String {
    t.script().picture = text.as_bytes().to_vec();
    let before = t.script().texts().len();
    t.message(ME, ME, json!({ "document": { "file_id": "d", "file_name": name } }));
    assert!(settle(&h.app, Duration::from_secs(30), || t.script().texts().len() > before).await);
    let m = h.app.k.db.messages(0).unwrap().into_iter().rfind(|m| !m.files.is_empty()).unwrap();
    format!("{}/1", m.id)
}

/// The path of the file called `name` in what an agent was told, which holds `is`.
fn path_in(text: &str, name: &str, is: &str) -> PathBuf {
    let line = text.lines().find(|l| l.starts_with(&format!("- 「{name}」"))).unwrap_or_else(|| panic!("{text}"));
    let path = PathBuf::from(line.split_once(" B：").unwrap_or_else(|| panic!("{line}")).1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), is);
    path
}

fn last_told(h: &Harness, id: &str) -> Value {
    data_of(&events(&h.app, id), "user.message").pop().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_goes_to_the_chat_it_is_for_and_stays_there() {
    let (h, t) = connected("steward-files-chat", &[("lead", false)], json!({})).await;
    let file = sends(&h, &t, "报价.csv", "甲,1").await;
    // Not one of the files the person sent: a path, a number there is none of, somebody's word for one.
    for files in [json!(["/etc/hosts"]), json!(["../../x/1"]), json!([file.replace("/1", "/2")]), json!("报价.csv")] {
        let ask = json!({ "goal": "算总价", "to": "fake", "files": files });
        let refused = say(&h.app, &format!("算一下\ncall dispatch {ask}")).await;
        assert!(refused.contains("files") || refused.contains("没有收到过文件"), "{files}: {refused}");
    }
    assert!(h.app.k.db.drafts().unwrap().is_empty());

    let ask = json!({ "goal": "算总价", "to": "fake", "files": [file, file] });
    let drafted = say(&h.app, &format!("算一下\ncall dispatch {ask}")).await;
    assert!(drafted.contains("带上文件「报价.csv」"), "{drafted}");
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    assert_eq!(view["projects"]["drafts"][0]["files"], "附上文件：「报价.csv」");
    say(&h.app, "派1").await;
    let chat = h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().remove(0);
    wait_until(&h.app, &chat.id, "its first turn", |e| replied(e, "算总价")).await;
    let told = last_told(&h, &chat.id);
    let first = path_in(told["text"].as_str().unwrap(), "报价.csv", "甲,1");
    let attachments = chat.kind.dirs(&h.app.k.cfg.layout, &chat.id).attachments();
    assert!(first.starts_with(&attachments) && first.ends_with("报价.csv"), "{first:?}");
    assert!(told["passed"]["text"].as_str().unwrap().ends_with("附了文件：「报价.csv」"), "{told}");

    let more = sends(&h, &t, "con.txt", "乙,2").await;
    let tell = json!({ "to": chat.id, "text": "还有一份", "files": [more] });
    let said = say(&h.app, &format!("还有这个\ncall send {tell}")).await;
    assert!(said.starts_with("已转给"), "{said}");
    wait_until(&h.app, &chat.id, "its second turn", |e| replied(e, "来自用户的管家，转述用户的话：还有一份")).await;
    let second = path_in(last_told(&h, &chat.id)["text"].as_str().unwrap(), "con.txt", "乙,2");
    assert!(second.ends_with("_con.txt"), "a name every system takes: {second:?}");

    // The steward's conversation goes, and its copy of the files; the chat's are its own.
    h.app.steward.clear_steward_messages().unwrap();
    assert!(first.is_file() && second.is_file());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person clears the conversation, and its files with it, while a draft waits: the draft says it goes without
/// them, and goes, and whoever does the work knows one is missing.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_goes_without_the_files_the_person_cleared() {
    let (h, t) = connected("steward-files-cleared", &[("lead", false)], json!({})).await;
    let file = sends(&h, &t, "合同.pdf", "甲,1").await;
    let ask = json!({ "goal": "按合同算", "to": "fake", "files": [file] });
    say(&h.app, &format!("算一下\ncall dispatch {ask}")).await;
    h.app.steward.clear_steward_messages().unwrap();
    let card = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["projects"]["drafts"][0].clone();
    let files = card["files"].as_str().unwrap();
    assert!(files.starts_with("「合同.pdf」已随对话清空，派出时不附上"), "{files}");

    say(&h.app, "派1").await;
    let chat = h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().remove(0);
    wait_until(&h.app, &chat.id, "its first turn", |e| replied(e, "按合同算")).await;
    let told = last_told(&h, &chat.id);
    let text = told["text"].as_str().unwrap();
    assert!(text.contains("原来还附了「合同.pdf」，开始之前已经删掉了") && !text.contains("用户发来的文件"), "{text}");
    assert!(!told["passed"]["text"].as_str().unwrap().contains("合同.pdf"), "nothing is said to be attached: {told}");
    assert!(!chat.kind.dirs(&h.app.k.cfg.layout, &chat.id).attachments().exists());
    let draft = h.app.k.db.dispatch(card["id"].as_str().unwrap()).unwrap().unwrap();
    assert!(draft.files.is_empty(), "{draft:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_goes_with_the_answer_to_a_question_and_with_no_approval() {
    let (h, t) = connected("steward-files-ask", &[("lead", false)], json!({})).await;
    let run = handed_to_team(&h.app, "核对报价").await;
    lead_ready(&h.app, &run).await;
    let (text, err) = tool(&h.app, &run, "lead", "ask", json!({ "question": "报价单在哪？" })).await;
    assert!(!err, "{text}");
    wait_note(&h.app, TeamMessageKind::Question).await;
    let file = sends(&h, &t, "报价.csv", "甲,1").await;
    let n = h.app.k.db.next_team_message().unwrap() - 1;
    let tell = json!({ "to": format!("#{n}"), "text": "在这个文件里", "files": [file] });
    let said = say(&h.app, &format!("#{n} 在这个文件里\ncall send {tell}")).await;
    assert!(said.contains("的回答转给"), "{said}");
    let answered = data_of(&events(&h.app, &run), "question.answered")[0].clone();
    path_in(answered["note"].as_str().unwrap(), "报价.csv", "甲,1");

    // Settled by now: refused, and nothing is left behind.
    let attachments = RecordKind::Goal.dirs(&h.app.k.cfg.layout, &run).attachments();
    let copies = || std::fs::read_dir(&attachments).unwrap().count();
    assert_eq!(copies(), 1);
    let again = say(&h.app, &format!("#{n} 在这个文件里\ncall send {tell}")).await;
    assert!(again.contains("已经有人处理过了"), "{again}");
    assert_eq!(copies(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}
