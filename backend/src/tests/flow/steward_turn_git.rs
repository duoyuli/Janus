//! What git shows of a turn is written back with what the Agent of a chat the steward started said of it
//! (`janus_solos::solo::turn_git`): nobody but the person checks such a chat.

use super::steward::{wait_note, with_steward};
use super::steward_chats::wait_replies;
use super::steward_named::{ask, last, notes};
use super::*;
use janus_base::sys::RealPath;
use janus_base::testkit::{git, write};
use janus_steward::store::projects::TeamMessageKind;
use janus_steward::testkit::typed;

const FOLDER: &str = "Git 里看到的：这一轮期间仓库里";
const COPY: &str = "Git 里看到的：这一轮期间副本里";

/// The project 站点, a repository where the scripted agent chats; what is dispatched there goes at once.
fn site(name: &str) -> Harness {
    let mut h = harness(name, &[("lead", false)], json!({}));
    let folder = h.dir.join("chats").join("site");
    write(&folder.join("README.md"), "test\n");
    git(&folder, &["init", "-q", "-b", "main"]);
    for (key, value) in [("user.name", "Person"), ("user.email", "p@example.com")] {
        git(&folder, &["config", key, value]);
    }
    git(&folder, &["add", "-A"]);
    git(&folder, &["commit", "-q", "-m", "init"]);
    h.repo = folder.real_path().unwrap();
    let mut site = h.app.k.db.get_config(ConfigKind::Project, "ws").unwrap().unwrap();
    (site["id"], site["name"], site["path"]) = (json!("site"), json!("站点"), json!(h.repo));
    h.app.k.db.put_config(ConfigKind::Project, "site", &site, now_ms()).unwrap();
    with_steward(&h);
    h.app.steward.save_steward_settings(typed(json!({ "autoDispatch": { "site": true } }))).unwrap();
    h
}

/// The `n`th reply written back: its second line, and the words under it.
async fn told(h: &Harness, n: usize) -> (String, String) {
    let text = wait_replies(&h.app, n).await.remove(n - 1).text;
    let (line, words) = text.split_once('\n').unwrap().1.split_once("\n\n").unwrap();
    (line.to_string(), words.to_string())
}

async fn dispatched(h: &Harness, goal: &str) -> String {
    ask(h, "让 Fake 去做", "dispatch", json!({ "project": "站点", "to": "Fake", "goal": goal })).await;
    last(h)
}

async fn more(h: &Harness, id: &str, text: &str) {
    ask(h, "再说一句", "send", json!({ "to": id, "text": text })).await;
}

/// In the person's folder what changed during the turn is told, never as the agent's: here the person wrote
/// one of the two files. It says it is done and git shows nothing: that is told as plainly.
#[tokio::test(flavor = "multi_thread")]
async fn in_the_persons_folder_git_tells_what_changed_and_not_who_did() {
    let h = site("turn-git-folder");
    let id = dispatched(&h, "[write agent.md] [stay] 改说明").await;
    eventually("the agent at work", || h.repo.join("agent.md").exists()).await;
    write(&h.repo.join("mine.md"), "the person's\n");
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    let (line, words) = told(&h, 1).await;
    assert_eq!(line, format!("{FOLDER}有 2 个文件变了（分不清是谁改的），没有新提交。"));
    assert!(words.starts_with("回复：[write agent.md]"), "{words}");

    more(&h, &id, "做完了吗").await;
    let (line, words) = told(&h, 2).await;
    assert_eq!(line, format!("{FOLDER}没有文件变化，也没有新提交。"), "what was there before is no part of it");
    assert!(words.contains("做完了吗"), "{words}");

    more(&h, &id, "[write agent.md] [stay] 提交").await;
    eventually("the agent wrote again", || {
        git(&h.repo, &["status", "--porcelain"]).contains("agent.md")
            && std::fs::read_to_string(h.repo.join("agent.md")).unwrap().lines().count() == 2
    })
    .await;
    git(&h.repo, &["add", "-A"]);
    git(&h.repo, &["commit", "-q", "-m", "all of it"]);
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    let (line, _) = told(&h, 3).await;
    assert_eq!(line, format!("{FOLDER}有 1 个文件变了（分不清是谁改的），main 上多了 1 个提交。"));

    // The app shows the same words.
    let view = h.app.steward.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let shown = view["messages"].as_array().unwrap().iter().filter_map(|m| m["parts"]["words"].as_str());
    assert_eq!(shown.filter(|w| w.starts_with(FOLDER)).count(), 3, "{view}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// In a copy it says too what has not reached the person's branch, and once all of it has.
#[tokio::test(flavor = "multi_thread")]
async fn in_a_copy_git_tells_what_has_not_reached_the_branch() {
    let h = site("turn-git-copy");
    write(&h.repo.join("draft.md"), "half done\n");
    let id = dispatched(&h, "[write agent.md] 改说明").await;
    let (line, _) = told(&h, 1).await;
    assert!(line.starts_with(&format!("{COPY}有 1 个文件变了，没有新提交；")), "{line}");
    assert!(line.ends_with("个文件还在副本里，没进 main。"), "{line}");

    let copy = h.app.k.cfg.layout.chat_copy(&id);
    more(&h, &id, "[write agent.md] [stay] 合并").await;
    eventually("the agent wrote again", || {
        std::fs::read_to_string(copy.join("agent.md")).is_ok_and(|t| t.lines().count() == 2)
    })
    .await;
    git(&copy, &["add", "-A"]);
    git(&copy, &["-c", "user.name=fake", "-c", "user.email=f@f", "commit", "-q", "-m", "agent"]);
    let tip = git(&copy, &["rev-parse", "HEAD"]);
    std::fs::remove_file(h.repo.join("draft.md")).unwrap();
    git(&h.repo, &["merge", "-q", "--ff-only", tip.trim()]);
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    let (line, _) = told(&h, 2).await;
    assert_eq!(line, format!("{COPY}有 1 个文件变了，多了 1 个提交；副本里的改动 main 都有了。"));

    more(&h, &id, "好了吗").await;
    let (line, _) = told(&h, 3).await;
    assert_eq!(line, format!("{COPY}没有文件变化，也没有新提交。"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Where git has nothing to say, neither does Janus: nor where it has only of a part of it, the folder having
/// become a repository after the work began.
#[tokio::test(flavor = "multi_thread")]
async fn outside_a_repository_only_its_words_come_back() {
    let h = notes("turn-git-none");
    ask(&h, "让 Fake 去做", "dispatch", json!({ "project": "笔记", "to": "Fake", "goal": "[write a.md] 理一理" }))
        .await;
    let note = wait_note(&h.app, TeamMessageKind::Replied).await;
    assert!(note.text.contains("回复：[write a.md]") && !note.text.contains("Git 里看到的"), "{}", note.text);

    let id = last(&h);
    let folder = h.dir.join("chats/notes");
    more(&h, &id, "[write b.md] [stay] 再理一理").await;
    eventually("the agent at work", || folder.join("b.md").exists()).await;
    git(&folder, &["init", "-q", "-b", "main"]);
    more(&h, &id, "还有这个").await;
    std::fs::write(h.dir.join("fake/chat-go"), "").unwrap();
    wait_until(&h.app, &id, "the last reply", |e| {
        data_of(e, "member.status").iter().filter(|d| d["note"] == "turn_over").count() == 2
    })
    .await;
    for note in wait_replies(&h.app, 2).await {
        assert!(!note.text.contains("Git 里看到的"), "{}", note.text);
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}
