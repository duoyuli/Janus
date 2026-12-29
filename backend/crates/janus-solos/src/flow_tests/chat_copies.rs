//! Chats in a copy of the person's repository (`solo::copy`): when one gets it, what is in it, what of it
//! is not on the person's branch yet, and that it stays the chat's until the chat is deleted.

use super::*;
use crate::testkit::{chat, restart};
use janus_base::sys::RealPath;
use janus_base::testkit::{git, write};
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_ports::{FolderWork, SoloStarts};
use janus_session::action::ActionRequest;

fn scene_of(name: &str) -> Harness {
    harness(name, &[("lead", false), ("m1", true)], json!({}))
}

/// The folder with nothing uncommitted in it.
fn clean(name: &str) -> Harness {
    let mut h = scene_of(name);
    super::loop_hands::chats_in_project(&h);
    h.repo = h.dir.join("chats/repo");
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    h
}

async fn chat_in(h: &Harness, text: &str) -> String {
    let who = One::Employee("m1".into());
    let c = NewChat { who, project: "ws".into(), text: text.into(), ..NewChat::default() };
    h.solos.create_chat(c).await.unwrap()
}

/// `chat_in`, its reply there and its turn over.
async fn talked(h: &Harness, text: &str) -> String {
    let id = chat_in(h, text).await;
    wait_until(&h.solos, &id, text, |e| replied(e, text)).await;
    rested(h, &id).await;
    id
}

async fn say(h: &Harness, id: &str, text: &str) {
    let message = json!({ "type": "message", "member": "lead", "text": text });
    request(h, id, &req(message)).await.unwrap();
    wait_until(&h.solos, id, text, |e| replied(e, text)).await;
    rested(h, id).await;
}

/// Its session is open and in no turn: so it is too just before its first one, whose reply is waited for first.
async fn rested(h: &Harness, id: &str) {
    eventually("between turns", || {
        h.solos.solo(id).is_some_and(|s| s.hub.st.lock().unwrap().main.idle_since().is_some())
    })
    .await;
}

fn copy_of(h: &Harness, id: &str) -> PathBuf {
    h.solos.k.cfg.layout.chat_copy(id)
}

fn workdir(h: &Harness, id: &str) -> PathBuf {
    PathBuf::from(h.solos.k.db.record(id).unwrap().unwrap().workdir)
}

/// Where it was put, and why there.
fn place(h: &Harness, id: &str) -> Value {
    data_of(&events(&h.solos, id), "run.created")[0]["place"].clone()
}

/// How many files are said to be left in the copy, by each word of it.
fn left(h: &Harness, id: &str) -> Vec<u64> {
    data_of(&events(&h.solos, id), "chat.changes").iter().map(|d| d["files"].as_u64().unwrap()).collect()
}

async fn left_is(h: &Harness, id: &str, all: &[u64]) {
    wait_until(&h.solos, id, &format!("left in turn: {all:?}"), |_| left(h, id) == all).await;
}

/// What of the person's a chat must leave as it is.
fn theirs(h: &Harness) -> [String; 3] {
    [&["status", "--porcelain"][..], &["for-each-ref"], &["diff", "--cached"]].map(|args| git(&h.repo, args))
}

async fn delete(h: &Harness, id: &str) -> Result<Option<PathBuf>, janus_session::action::Refused> {
    h.solos.delete_solo(id).await.map(|d| d.patch)
}

/// With something not committed there, a chat works in a copy that has it, as a commit of its own the agent
/// is told of; the folder, the index and the branch are as they were. What the chat changes is said to be
/// left there until it is on the branch, and is again once there is more.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_gets_a_copy_with_what_is_not_committed() {
    let h = scene_of("copy-carried");
    write(&h.repo.join("README.md"), "test\nstaged\n");
    git(&h.repo, &["add", "README.md"]);
    let before = theirs(&h);
    let id = talked(&h, "你好").await;
    let copy = copy_of(&h, &id).real_path().unwrap();
    assert_eq!(workdir(&h, &id), copy);
    assert_eq!(std::fs::read_to_string(copy.join(LEFT_OPEN)).unwrap(), "mine\n");
    assert_eq!(std::fs::read_to_string(copy.join("README.md")).unwrap(), "test\nstaged\n");
    assert_eq!(theirs(&h), before);
    let made = &data_of(&events(&h.solos, &id), "run.created")[0];
    assert_eq!((&made["place"]["why"], &made["place"]["files"]), (&json!("uncommitted"), &json!(2)));
    assert_eq!(made["worktree"]["carried"], json!(["README.md", LEFT_OPEN]));
    let short = git(&copy, &["rev-parse", "HEAD"])[..8].to_string();
    let layer = h.solos.kinds.of(SoloKind::Chat).collaboration(&h.solos, &h.solos.solo(&id).unwrap());
    assert!(layer.contains(&format!("单独做成提交 {short}")) && layer.contains("合并时只有一种例外"), "{layer}");
    assert!(h.calls().contains("detached HEAD"), "in the system layer it opened with");
    assert!(left(&h, &id).is_empty(), "nothing of its own yet");

    say(&h, &id, "[write agent.md] 改一下").await;
    left_is(&h, &id, &[3]).await;
    assert_eq!(theirs(&h), before, "nothing is merged by itself");
    let told = data_of(&events(&h.solos, &id), "chat.changes").pop().unwrap();
    let diff = std::fs::read_to_string(told["path"].as_str().unwrap()).unwrap();
    let (own, carried) = diff.split_once(janus_model::worktrees::CARRIED).unwrap();
    assert!(own.contains("agent.md") && !own.contains("README.md") && carried.contains("README.md"), "{diff}");
    say(&h, &id, "再说一句").await;
    h.solos.tell_left(&id).unwrap();
    assert_eq!(left(&h, &id), [3], "said once");

    // Merged as the agent does, the person's own files being as they are in that commit.
    git(&copy, &["add", "-A"]);
    git(&copy, &["commit", "-qm", "agent"]);
    let tip = git(&copy, &["rev-parse", "HEAD"]);
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    git(&h.repo, &["checkout", "-q", "HEAD", "README.md"]);
    git(&h.repo, &["merge", "-q", "--ff-only", &tip]);
    say(&h, &id, "合并好了吗").await;
    left_is(&h, &id, &[3, 0]).await;
    say(&h, &id, "[write agent.md] 再改").await;
    left_is(&h, &id, &[3, 0, 1]).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A clean folder nobody works in is worked in itself. One a chat is in a turn in, or about to begin one, is
/// not free: whoever comes meanwhile gets a copy. Two chats there already are not kept apart, and each is
/// told of the other once.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_works_in_a_free_folder_itself() {
    let h = clean("copy-free");
    let top = h.repo.real_path().unwrap();
    let first = talked(&h, "你好").await;
    assert_eq!(workdir(&h, &first), top);
    assert!(!copy_of(&h, &first).exists());
    let layer = h.solos.kinds.of(SoloKind::Chat).collaboration(&h.solos, &h.solos.solo(&first).unwrap());
    assert!(!layer.contains("副本"), "{layer}");
    let second = talked(&h, "你好").await;
    assert_eq!(workdir(&h, &second), top, "nobody is in a turn there: {}", place(&h, &second));

    act(&h, &first, json!({ "type": "message", "member": "lead", "text": "[hold] 算一下" }));
    eventually("it is in a turn", || h.solos.chat_at_work(&top).is_some()).await;
    let third = talked(&h, "[write third.md]").await;
    assert_eq!(workdir(&h, &third), copy_of(&h, &third).real_path().unwrap());
    assert_eq!(place(&h, &third), json!({ "why": "at_work", "other": "你好" }));
    for text in ["一起改", "接着改"] {
        say(&h, &second, text).await;
    }
    let notices = data_of(&events(&h.solos, &second), "session.notice");
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0]["title"], "「你好」正在直接改这个文件夹");
    release(&h, "chat-go", "");
    rested(&h, &first).await;
    assert!(h.solos.chat_at_work(&top).is_none());
    say(&h, &second, "都停了").await;
    assert_eq!(count(&events(&h.solos, &second), "session.notice"), 1);

    // Two that start at once: the first has its message waiting while its session opens.
    std::fs::write(h.dir.join("fake/start-hold"), "").unwrap();
    let (a, b) = (chat_in(&h, "一").await, chat_in(&h, "二").await);
    assert_eq!((workdir(&h, &a), copy_of(&h, &b).exists()), (top, true));
    std::fs::remove_file(h.dir.join("fake/start-hold")).unwrap();
    rested(&h, &b).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// From the moment a chat is made until its reply is there, its folder is never free: not while its first
/// message goes from waiting into the turn either.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_is_not_free_while_a_chats_first_turn_begins() {
    let h = clean("copy-begins");
    let top = h.repo.real_path().unwrap();
    let id = chat_in(&h, "你好").await;
    // Asked over and over, on a thread of its own: the moment is short.
    let (solos, chat) = (h.solos.clone(), id.clone());
    let freed_early = tokio::task::spawn_blocking(move || {
        while solos.chat_at_work(&top).is_some() {}
        !replied(&events(&solos, &chat), "你好")
    });
    let freed_early = tokio::time::timeout(std::time::Duration::from_secs(30), freed_early).await;
    assert!(!freed_early.expect("its turn ends").unwrap(), "free before the chat's first turn was over");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a restart, and when its copy was removed by hand, the chat goes on where it was, with what it
/// committed; its session is told the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_keeps_its_copy() {
    let h = scene_of("copy-kept");
    let id = talked(&h, "[write agent.md] 你好").await;
    let copy = copy_of(&h, &id).real_path().unwrap();
    left_is(&h, &id, &[2]).await;
    restart(&h.solos, &id).await;
    h.solos.recover().unwrap();
    say(&h, &id, "接着说").await;
    assert_eq!((workdir(&h, &id), left(&h, &id)), (copy.clone(), vec![2]));
    assert!(h.calls().contains(&format!("loaded in {}", copy.display())), "{}", h.calls());

    git(&copy, &["add", "-A"]);
    git(&copy, &["commit", "-qm", "agent"]);
    restart(&h.solos, &id).await;
    janus_base::sys::remove_dir_all(&copy).unwrap();
    // Its session cannot be loaded either: a new one is told the same.
    std::fs::write(h.dir.join("fake/fail-load"), "").unwrap();
    say(&h, &id, "还在吗").await;
    assert!(copy.join("agent.md").exists() && copy.join(LEFT_OPEN).exists());
    let calls = h.calls();
    let layers: Vec<&str> = calls.lines().filter(|l| l.starts_with("layer new")).collect();
    assert!(layers.len() == 2 && layers.iter().all(|l| l.contains("detached HEAD")), "{layers:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Deleting a chat keeps what is on no branch as a patch before its copy goes, and nothing goes when that
/// cannot be kept. One that changed nothing, or whose changes are merged, leaves none.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_chats_changes_are_kept_as_a_patch() {
    let h = scene_of("copy-deleted");
    let row = |id: &str| h.solos.k.db.record(id).unwrap();
    let idle = talked(&h, "你好").await;
    assert_eq!(delete(&h, &idle).await.unwrap(), None);
    assert!(row(&idle).is_none() && !copy_of(&h, &idle).exists());

    let id = talked(&h, "[write agent.md] 你好").await;
    assert!(h.solos.unmerged_chat(&row(&id).unwrap()));
    let kept = h.solos.k.cfg.layout.deleted_runs();
    write(&kept, "in the way");
    let refused = delete(&h, &id).await.unwrap_err();
    assert!(matches!(&refused, janus_session::action::Refused::Invalid(_)), "{refused:?}");
    assert!(row(&id).is_some() && copy_of(&h, &id).join("agent.md").exists(), "nothing went");
    std::fs::remove_file(&kept).unwrap();
    let patch = delete(&h, &id).await.unwrap().unwrap();
    assert!(!copy_of(&h, &id).exists() && row(&id).is_none());
    assert_eq!(git(&h.repo, &["worktree", "list"]).lines().count(), 1);
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    git(&h.repo, &["apply", patch.to_str().unwrap()]);
    assert!(h.repo.join("agent.md").exists() && h.repo.join(LEFT_OPEN).exists());

    let id = talked(&h, "[write more.md] 你好").await;
    let copy = copy_of(&h, &id);
    git(&copy, &["add", "-A"]);
    git(&copy, &["commit", "-qm", "agent"]);
    let tip = git(&copy, &["rev-parse", "HEAD"]);
    git(&h.repo, &["update-ref", "refs/heads/picked", &tip]);
    git(&h.repo, &["clean", "-qfd"]);
    git(&h.repo, &["merge", "-q", "--squash", "picked"]);
    git(&h.repo, &["commit", "-qm", "squashed"]);
    assert_eq!(delete(&h, &id).await.unwrap(), None, "all of it is on the branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person merges in their terminal: the next reading of the lists finds out, and no clock asks.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_merged_is_found_when_the_lists_are_read() {
    let h = scene_of("copy-terminal");
    let id = talked(&h, "[write agent.md] 你好").await;
    left_is(&h, &id, &[2]).await;
    let copy = copy_of(&h, &id);
    git(&copy, &["add", "-A"]);
    git(&copy, &["commit", "-qm", "agent"]);
    let tip = git(&copy, &["rev-parse", "HEAD"]);
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    git(&h.repo, &["merge", "-q", "--ff-only", &tip]);
    SoloStarts::lists_read(&*h.solos);
    left_is(&h, &id, &[2, 0]).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A copy no chat came to work in goes at the next start, what was changed in it kept; one that is a chat's
/// stays, and so does one on its way to be a goal run's.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_nobody_works_in_goes_at_the_next_start() {
    let h = scene_of("copy-orphan");
    let id = talked(&h, "你好").await;
    let (stray, copy) = (copy_of(&h, "r-stray"), copy_of(&h, &id));
    janus_model::worktrees::create(&h.repo, &stray, "HEAD", "r-stray").unwrap();
    write(&stray.join("half.md"), "half\n");
    restart(&h.solos, &id).await;
    let away = RecordKind::Goal.dirs(&h.solos.k.cfg.layout, &id).work;
    std::fs::create_dir_all(away.parent().unwrap()).unwrap();
    janus_base::sys::rename(&copy, &away).unwrap();
    h.solos.recover().unwrap();
    assert!(!stray.exists() && copy.join(LEFT_OPEN).exists() && !away.exists());
    assert!(h.solos.k.cfg.layout.deleted_runs().join("r-stray.patch").exists());
    say(&h, &id, "接着说").await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat that cannot start leaves no copy, and one that cannot be put in the project keeps its files.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_does_not_come_to_work_leaves_no_copy() {
    let h = scene_of("copy-failed");
    let id = chat(&h.solos, "m1", "你好").await;
    rested(&h, &id).await;
    let own = workdir(&h, &id);
    write(&own.join("草稿.md"), "写好的");
    for (table, when) in [("INSERT ON solos", ""), ("UPDATE OF workdir ON solos", "")] {
        let stop = format!("CREATE TRIGGER stopped BEFORE {table} {when} BEGIN SELECT RAISE(ABORT, 'stopped'); END");
        h.solos.k.db.conn().execute_batch(&stop).unwrap();
        let who = One::Employee("m1".into());
        let new = NewChat { who, project: "ws".into(), ..NewChat::default() };
        let into: ActionRequest = req(json!({ "type": "project", "project": "ws" }));
        assert!(
            if table.starts_with("INSERT") {
                h.solos.create_chat(new).await.is_err()
            } else {
                request(&h, &id, &into).await.is_err()
            },
            "{table}"
        );
        h.solos.k.db.conn().execute_batch("DROP TRIGGER stopped").unwrap();
        let copies = std::fs::read_dir(h.solos.k.cfg.layout.chat_copies()).unwrap().flatten();
        assert_eq!(copies.filter(|e| e.path().is_dir()).count(), 0, "{table}");
        assert_eq!(git(&h.repo, &["worktree", "list"]).lines().count(), 1, "{table}");
    }
    assert_eq!(std::fs::read_to_string(own.join("草稿.md")).unwrap(), "写好的");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What a Loop hands to one person is done in a copy whether the folder is free or not, without what the
/// person has not committed.
#[tokio::test(flavor = "multi_thread")]
async fn a_dispatched_chat_leaves_what_is_not_committed() {
    let h = scene_of("copy-dispatched");
    let to = json!({ "prompt": "看看 CI", "to": { "employee": "m1" } });
    let (id, solo) = super::loop_hands::slept_loop(&h, to).await;
    super::loop_hands::dispatch(&h, &solo, "k", "[write fixed.md] 修好 lint").await;
    let chat = h.solos.k.db.dispatched_by(&id, 0, 10).unwrap()[0].id.clone();
    left_is(&h, &chat, &[1]).await;
    assert!(!copy_of(&h, &chat).join(LEFT_OPEN).exists());
    let layer = h.solos.kinds.of(SoloKind::Chat).collaboration(&h.solos, &h.solos.solo(&chat).unwrap());
    assert!(layer.contains("用户没提交的内容没有带进来") && !layer.contains("例外"), "{layer}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
