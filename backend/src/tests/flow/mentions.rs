//! `@` and a file of the project, from the letters typed to what the agent is sent: the composer offers the
//! file (`POST /api/start/suggest` before anything has started, a record's `suggest` after), the pick is
//! written into the message, and the agent gets a resource link to that very file.

use super::files::q;
use super::*;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_library::project::ProjectInput;

/// What is offered at `path` for `draft`, the drafts the picks leave.
async fn offered(h: &Harness, path: &str, draft: &str) -> Vec<String> {
    let (status, body) = get(&h.app, &format!("{path}&draft={}", q(draft))).await;
    assert_eq!(status, 200, "{body}");
    drafts(&serde_json::from_str(&body).unwrap())
}

/// What the start page offers for `draft` in `project`.
async fn offered_to_start(h: &Harness, project: &str, draft: &str) -> Vec<String> {
    drafts(&post_ok(h, "/api/start/suggest", json!({ "project": project, "draft": draft })).await)
}

fn drafts(said: &Value) -> Vec<String> {
    said["rows"].as_array().unwrap().iter().map(|r| r["completion"].as_str().unwrap().to_string()).collect()
}

/// A project that is the folder `dir`, for the agent of the tests.
fn project(h: &Harness, dir: &Path) -> String {
    let who = Some(janus_model::who::Who::Agent("fake".into()));
    let input = ProjectInput { path: Some(dir.written()), who, ..ProjectInput::default() };
    h.app.library.save_project(&input).unwrap().id
}

/// A chat with `m1` in `project` that began with `text`, once it is answered.
async fn chat(h: &Harness, project: &str, text: &str) -> String {
    let body = json!({ "project": project, "who": { "employee": "m1" }, "text": text });
    let id = post_ok(h, "/api/start", body).await["id"].as_str().unwrap().to_string();
    wait_until(&h.app, &id, "the reply", |e| replied(e, text)).await;
    id
}

/// The files the agents were sent links to, in order.
fn linked(h: &Harness) -> Vec<String> {
    let log = std::fs::read_to_string(h.dir.join("fake/calls.log")).unwrap_or_default();
    log.lines().filter_map(|l| l.strip_prefix("link ")).map(str::to_string).collect()
}

fn address(path: &Path) -> String {
    janus_base::paths::file_url(&path.real_path().unwrap())
}

/// The page where something starts offers the project's files, and only them: nothing without a
/// project, nothing of a project that is not there, no command, and no way out of its folder.
#[tokio::test(flavor = "multi_thread")]
async fn the_start_page_offers_the_projects_files() {
    let h = harness("mentions-start", &[("lead", false), ("m1", true)], json!({}));
    std::fs::create_dir_all(h.repo.join("src")).unwrap();
    std::fs::write(h.repo.join("src/main.rs"), "").unwrap();
    std::fs::write(h.dir.join("secret.txt"), "").unwrap();
    assert_eq!(offered_to_start(&h, "ws", "看一下 @mai").await, ["看一下 @src/main.rs "]);
    assert!(offered_to_start(&h, "ws", "/").await.is_empty(), "no session is open to take a command");
    for out in ["@../", "@../secret", "@secret"] {
        assert!(offered_to_start(&h, "ws", out).await.is_empty(), "{out}");
    }
    assert!(offered_to_start(&h, "", "@mai").await.is_empty(), "a temporary chat has no files");
    for body in [json!({ "project": "gone", "draft": "@a" }), json!({ "path": h.dir.written(), "draft": "@secret" })] {
        let (status, said) = post(&h.app, "/api/start/suggest", body).await;
        assert!(status == 400 && !said.to_string().contains("secret.txt"), "{status} {said}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// `@` right after Chinese, as it is written without spaces, is offered files and sent as a link.
#[tokio::test(flavor = "multi_thread")]
async fn a_mention_right_after_chinese_counts() {
    let h = harness("mentions-chinese", &[("lead", false), ("m1", true)], json!({}));
    std::fs::create_dir_all(h.repo.join("src")).unwrap();
    std::fs::write(h.repo.join("src/main.rs"), "").unwrap();
    commit_all(&h.repo, "main");
    let id = chat(&h, "ws", "看一下@src/main.rs的开头，结果发到 me@src.com").await;
    let main = address(&cwd_of(&h, &id).join("src/main.rs"));
    assert_eq!(linked(&h), [main]);
    let at = format!("/api/solos/{id}/suggest?key=member:lead");
    assert_eq!(offered(&h, &at, "再看一下@mai").await, ["再看一下@src/main.rs "]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A project that is no Git repository has its files offered too.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_outside_git_has_its_files_offered() {
    let h = harness("mentions-folder", &[("lead", false), ("m1", true)], json!({}));
    let dir = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(dir.join("2026")).unwrap();
    std::fs::write(dir.join("2026/plan.md"), "").unwrap();
    let id = chat(&h, &project(&h, &dir), "看一下 @2026/plan.md").await;
    let at = format!("/api/solos/{id}/suggest?key=member:lead");
    assert_eq!(offered(&h, &at, "@plan").await, ["@2026/plan.md "]);
    assert_eq!(linked(&h), [address(&dir.join("2026/plan.md"))]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the menu writes for a name with spaces in it is read back whole, whatever follows it.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_with_spaces_goes_out_whole() {
    let h = harness("mentions-spaces", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.repo.join("预算 终稿.md"), "").unwrap();
    commit_all(&h.repo, "budget");
    let id = chat(&h, "ws", "你好").await;
    let at = format!("/api/solos/{id}/suggest?key=member:lead");
    let picked = offered(&h, &at, "对一下 @预算").await;
    assert_eq!(picked.len(), 1, "{picked:?}");
    let said = format!("{}，谢谢", picked[0].trim_end());
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": said }));
    wait_until(&h.app, &id, "the reply", |e| replied(e, &said)).await;
    assert_eq!(linked(&h), [address(&cwd_of(&h, &id).join("预算 终稿.md"))]);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A team works in a copy that leaves out what the person has not committed: a file of those they
/// name is linked where it is, in their own folder, and offered there while the run is open.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_copy_lacks_is_linked_where_it_is() {
    let h = harness("mentions-copy", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    std::fs::write(h.repo.join("spec.md"), "draft\n").unwrap();
    let goal = NewGoal { carry: false, ..ws_goal("照着@spec.md做") };
    let run = h.app.runs.enqueue(goal).await.unwrap();
    wait_until(&h.app, &run, "the lead's turn", |e| has(e, "session.prompt")).await;
    let cwd = cwd_of(&h, &run);
    assert!(cwd.join("README.md").exists() && !cwd.join("spec.md").exists(), "the copy leaves it out");
    eventually("the link", || !linked(&h).is_empty()).await;
    assert_eq!(linked(&h)[0], address(&h.repo.join("spec.md")));
    let at = format!("/api/runs/{run}/suggest?key=member:lead");
    assert_eq!(offered(&h, &at, "@spec").await, ["@spec.md "]);
    assert!(!cwd.join("spec.md").exists(), "naming it brings nothing into what is delivered");
    let _ = std::fs::remove_dir_all(&h.dir);
}
