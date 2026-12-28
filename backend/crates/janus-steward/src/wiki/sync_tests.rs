//! Keeping the wiki in sync with the person's Git repository: the address tested before it is
//! kept, a new Mac taking the wiki from the repository, changes from either side brought together
//! with every line still its writer's, conflicts settled by the code, the steward or both kept,
//! and what only the person decides. The repository is a bare one in the test's folder, and
//! "another device" a plain clone of it.

use super::remote::{AnswerAsk, RemoteAsk};
use super::store::Author;
use crate::Steward;
use crate::store::StewardDb;
use crate::store::activity::ActivityData;
use crate::testkit::typed;
use crate::tests::ready;
use janus_base::paths::Written;
use janus_base::process::Start;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const ZHANG: &str = "# 张三\n\n产品负责人。\n\n## 是谁\n- 主持设计评审 ^i1\n- 周会在周二 ^i2\n";

/// `git` as another device runs it: who commits is named here, never taken from the machine's
/// settings (a CI machine has none).
fn git(dir: &Path, args: &[&str]) -> String {
    git_by(dir, args, "device@example.com")
}

fn git_by(dir: &Path, args: &[&str], email: &str) -> String {
    let who = [("GIT_AUTHOR_NAME", "x"), ("GIT_COMMITTER_NAME", "x")];
    janus_base::testkit::git_as(
        dir,
        args,
        &[who[0], who[1], ("GIT_AUTHOR_EMAIL", email), ("GIT_COMMITTER_EMAIL", email)],
    )
}

/// An empty repository to sync with.
fn bare(d: &Path) -> String {
    let b = d.join("remote.git");
    git(d, &["init", "-q", "--bare", "-b", "main", b.to_str().unwrap()]);
    b.written()
}

/// Another device: a clone of the repository.
fn device(d: &Path, url: &str, name: &str) -> PathBuf {
    let dir = d.join(name);
    git(d, &["clone", "-q", url, dir.to_str().unwrap()]);
    dir
}

/// What changed on that device, committed by `email` and pushed.
fn push_from(dir: &Path, email: &str, what: &str) {
    git(dir, &["add", "-A"]);
    git_by(dir, &["commit", "-qm", what], email);
    git(dir, &["push", "-q", "origin", "main"]);
}

/// A page whose name git would quote is committed, told in the history and synced like any other.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_with_a_quote_in_its_name_is_kept_and_synced() {
    let (app, d, _, other) = synced("quote").await;
    let name = &*janus_base::testkit::system::odd("他说的\"预 算\"");
    write(&app, name, "# 预算\n\n- 一百万\n", Author::Person);
    let store = app.wiki();
    assert_eq!(store.pending().unwrap(), []);
    let sha = store.latest_commits().get(name).cloned().expect("its commit");
    assert_eq!(store.pages_of(&sha), [name]);
    let now = janus_base::util::now_ms();
    assert!(store.log_between(now - 3_600_000, now + 60_000).iter().any(|c| c.pages == [name]));

    app.sync_wiki_now().await.unwrap();
    git(&other, &["pull", "-q"]);
    std::fs::write(other.join(format!("{name}.md")), "# 预算\n\n- 两百万\n").unwrap();
    push_from(&other, "device@example.com", "edit");
    app.sync_wiki_now().await.unwrap();
    assert!(page(&app, name).contains("两百万"), "{}", page(&app, name));
    let _ = std::fs::remove_dir_all(&d);
}

/// Page `name` written and committed on this Mac as `author`.
fn write(app: &Steward, name: &str, text: &str, author: Author) {
    let store = app.wiki();
    store.ensure(app.k.language()).unwrap();
    store.write(name, text).unwrap();
    store.commit(&[&format!("{name}.md")], author, "改了").unwrap().unwrap();
}

async fn connect(app: &Arc<Steward>, url: &str) -> Value {
    app.connect_wiki_remote(RemoteAsk { url: url.to_string() }).await.unwrap()
}

fn states(v: &Value) -> Vec<String> {
    v["checks"].as_array().unwrap().iter().map(|c| c["state"].as_str().unwrap().to_string()).collect()
}

fn remote_view(app: &Steward) -> Value {
    app.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["wiki"]["remote"].clone()
}

fn page(app: &Steward, name: &str) -> String {
    std::fs::read_to_string(app.wiki().dir.join(format!("{name}.md"))).unwrap()
}

/// A connected app with page 「人/张三」 pushed, and a device that has it.
async fn synced(name: &str) -> (Arc<Steward>, PathBuf, String, PathBuf) {
    let (app, d) = ready(name);
    let url = bare(&d);
    write(&app, "人/张三", ZHANG, Author::Steward);
    assert!(connect(&app, &url).await["connected"] == true);
    app.wiki_sync(true).await.unwrap();
    let phone = device(&d, &url, "phone");
    (app, d, url, phone)
}

/// An address is tested before it is kept: one that is not https or ssh, one that does not
/// answer, and a repository holding something else are refused, the lines saying why, and nothing
/// is kept; an empty one is connected and gets this Mac's wiki with its history.
#[tokio::test]
async fn an_address_is_tested_before_the_wiki_syncs_with_it() {
    let (app, d) = ready("wiki-remote-test");
    write(&app, "人/张三", ZHANG, Author::Steward);
    let v = connect(&app, "http://git.example.com/me/wiki.git").await;
    assert_eq!((v["connected"].clone(), states(&v)), (json!(false), vec!["failed".to_string()]), "{v}");
    let v = connect(&app, d.join("nowhere.git").to_str().unwrap()).await;
    assert_eq!(states(&v), ["ok", "failed"], "{v}");
    // A repository holding something else is not mixed with the wiki.
    let other = bare(&d);
    let code = device(&d, &other, "code");
    std::fs::write(code.join("main.rs"), "fn main() {}\n").unwrap();
    push_from(&code, "me@example.com", "code");
    let v = connect(&app, &other).await;
    assert_eq!(states(&v), ["ok", "ok", "ok", "ok", "failed"], "{v}");
    assert!(v["checks"][4]["detail"].as_str().unwrap().contains("别的内容"), "{v}");
    assert_eq!(app.steward_settings().unwrap().wiki_remote, None, "nothing kept");
    assert_eq!(remote_view(&app)["connected"], false);
    // An empty one: every line passes, and the wiki goes up with its history.
    let url = d.join("empty.git");
    git(&d, &["init", "-q", "--bare", "-b", "main", url.to_str().unwrap()]);
    let url = url.written();
    let v = connect(&app, &url).await;
    assert_eq!(states(&v), ["ok", "ok", "ok", "ok", "ok"], "{v}");
    assert!(v["checks"][4]["detail"].as_str().unwrap().contains("空的"), "{v}");
    app.wiki_sync(true).await.unwrap();
    let head = git(&app.wiki().dir, &["rev-parse", "HEAD"]);
    assert_eq!(git(&d, &["--git-dir", &url, "rev-parse", "main"]), head, "the repository has this Mac's history");
    let view = remote_view(&app);
    assert_eq!((view["connected"].clone(), view["tone"].clone()), (json!(true), json!("green")), "{view}");
    assert!(view["detail"].as_str().unwrap().contains("推送"), "{view}");
    // Disconnected: nothing syncs any more, and both sides stay.
    app.disconnect_wiki_remote().await.unwrap();
    assert_eq!(app.steward_settings().unwrap().wiki_remote, None);
    assert!(app.wiki().dir.join("人/张三.md").exists());
    assert_eq!(git(&d, &["--git-dir", &url, "rev-parse", "main"]), head);
}

/// Another Mac with no page yet takes the wiki from the repository, history and all: who wrote
/// each line is the same there.
#[tokio::test]
async fn a_new_mac_takes_the_wiki_with_who_wrote_what() {
    let (app, d, url, _) = synced("wiki-remote-new-mac").await;
    write(&app, "我", "# 我\n\n## 偏好\n- 喜欢简洁的界面 ^i1\n", Author::Person);
    app.wiki_sync(true).await.unwrap();
    let (other, _d2) = ready("wiki-remote-new-mac-2");
    let v = connect(&other, &url).await;
    assert!(v["checks"][4]["detail"].as_str().unwrap().contains("已有的 Wiki"), "{v}");
    other.wiki_sync(true).await.unwrap();
    assert_eq!(page(&other, "人/张三"), ZHANG);
    let store = other.wiki();
    assert_eq!(store.blame("我")[3], Some(Author::Person));
    assert_eq!(store.blame("人/张三")[5], Some(Author::Steward));
    assert_eq!(git(&store.dir, &["rev-parse", "HEAD"]), git(&app.wiki().dir, &["rev-parse", "HEAD"]));
    drop(d);
}

/// What changed on another device comes in, the person's; what changed here goes up; both at once
/// make a merge by Janus's sync, and every line stays with whoever wrote it.
#[tokio::test]
async fn changes_on_both_sides_come_together() {
    let (app, _d, url, phone) = synced("wiki-remote-both").await;
    // Only the repository moved: it comes in as it is; a line written there without an id gets one.
    std::fs::write(phone.join("人/张三.md"), format!("{ZHANG}- 喜欢喝茶\n")).unwrap();
    push_from(&phone, "me@phone.example", "手机上改的");
    app.wiki_sync(true).await.unwrap();
    let text = page(&app, "人/张三");
    assert!(text.contains("- 喜欢喝茶 ^i3"), "{text}");
    let p = app.wiki_page_view("人/张三", janus_base::lang::Lang::Zh).unwrap();
    let tea = p["sections"][0]["items"].as_array().unwrap().iter().find(|i| i["text"] == "喜欢喝茶").cloned().unwrap();
    assert_eq!(tea["mine"], true, "what came from the phone is the person's");
    // Both moved, on different pages: one merge commit by the sync, then pushed.
    git(&phone, &["pull", "-q", "--ff-only"]);
    std::fs::create_dir_all(phone.join("项目")).unwrap();
    std::fs::write(phone.join("项目/Janus.md"), "# Janus\n\n## 现状\n- 在做同步 ^i1\n").unwrap();
    push_from(&phone, "me@phone.example", "新项目");
    write(&app, "我", "# 我\n\n## 偏好\n- 早起 ^i1\n", Author::Steward);
    app.wiki_sync(true).await.unwrap();
    let store = app.wiki();
    assert!(page(&app, "项目/Janus").contains("在做同步"));
    let head = git(&store.dir, &["log", "-1", "--format=%ae %P"]);
    assert!(head.starts_with("sync@janus.local ") && head.split(' ').count() == 3, "a merge by the sync: {head}");
    assert_eq!(store.blame("我")[3], Some(Author::Steward), "what the steward wrote stays its own");
    assert_eq!(store.blame("项目/Janus")[3], Some(Author::Person));
    assert_eq!(git(Path::new("/"), &["--git-dir", &url, "rev-parse", "main"]), git(&store.dir, &["rev-parse", "HEAD"]));
    // What the merge brought in cannot be undone from the page as if the commit before it were
    // the latest.
    let p = app.wiki_page_view("项目/Janus", janus_base::lang::Lang::Zh).unwrap();
    assert!(p["history"].as_array().unwrap().iter().all(|h| h["canUndo"] == false), "{p}");
}

/// The same lines changed on both sides: the person's side wins over the steward's without a
/// wake, whichever side it is on.
#[tokio::test]
async fn the_person_s_lines_win_over_the_steward_s() {
    let (app, _d, _url, phone) = synced("wiki-remote-person-wins").await;
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周会在周二", "周会改到周三")).unwrap();
    push_from(&phone, "me@phone.example", "手机上改的");
    write(&app, "人/张三", &ZHANG.replace("周会在周二", "周会在周四"), Author::Steward);
    app.wiki_sync(true).await.unwrap();
    let text = page(&app, "人/张三");
    assert!(text.contains("周会改到周三 ^i2") && !text.contains("周四") && !text.contains("<<<<"), "{text}");
    assert!(!app.merge_due(), "nothing for the steward");
    // The other way round: the person here, the steward there.
    git(&phone, &["pull", "-q", "--ff-only"]);
    std::fs::write(phone.join("人/张三.md"), text.replace("周会改到周三", "周会改到周五")).unwrap();
    push_from(&phone, "steward@janus.local", "另一台 Mac 的管家");
    write(&app, "人/张三", &text.replace("周会改到周三", "周会改到周一"), Author::Person);
    app.wiki_sync(true).await.unwrap();
    let text = page(&app, "人/张三");
    assert!(text.contains("周会改到周一") && !text.contains("周五"), "{text}");
}

/// Both sides the steward's (two Macs' stewards): a wake of its own picks a side for each place,
/// with why, and the log says so; then the merge goes up.
#[tokio::test]
async fn the_steward_picks_between_two_stewards() {
    let (app, _d, url, phone) = synced("wiki-remote-steward-picks").await;
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周会在周二", "周会在周三，以仓库为准")).unwrap();
    push_from(&phone, "steward@janus.local", "另一台 Mac 的管家");
    write(&app, "人/张三", &ZHANG.replace("周会在周二", "周会在周四"), Author::Steward);
    app.wiki_sync(true).await.unwrap();
    assert!(app.merge_due(), "waits for the steward");
    assert!(page(&app, "人/张三").contains("周四"), "nothing merged meanwhile");
    // The merge was tried apart: the wiki's own files hold no conflict, and no merge is under way
    // in its folder or left behind.
    let wiki = app.wiki().dir;
    assert_eq!(git(&wiki, &["status", "--porcelain"]), "");
    assert!(
        std::process::Command::new("git")
            .current_dir(&wiki)
            .args(["rev-parse", "-q", "--verify", "MERGE_HEAD"])
            .start_output()
            .unwrap()
            .stdout
            .is_empty()
    );
    assert_eq!(git(&wiki, &["worktree", "list"]).lines().count(), 1);
    assert!(!app.k.cfg.layout.wiki_merge_tmp().exists());
    let view = remote_view(&app);
    assert!(view["line"].as_str().unwrap().contains("「张三」"), "{view}");
    // The steward may not change the page meanwhile.
    let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Organize { first_look: false }, None, None);
    let refused = app.edit_page(&json!({ "page": "张三", "summary": "别的" }), &mut w, janus_base::lang::Lang::Zh);
    assert!(format!("{:#}", refused.unwrap_err()).contains("合并"));
    app.steward_tick_done().await.unwrap();
    let text = page(&app, "人/张三");
    assert!(text.contains("周会在周三，以仓库为准 ^i2") && !text.contains("周四"), "{text}");
    assert!(!app.merge_due());
    let rows = app.k.db.activity(20).unwrap();
    let merged = rows.iter().find_map(|e| match &e.data {
        ActivityData::Wiki(w) if w.line.contains("合并了和仓库里的冲突") => Some(w.clone()),
        _ => None,
    });
    let merged = merged.expect("logged");
    assert_eq!(merged.author, Author::Steward);
    assert!(merged.line.contains("用仓库里的（看了两边）"), "{}", merged.line);
    assert_eq!(
        git(Path::new("/"), &["--git-dir", &url, "rev-parse", "main"]),
        git(&app.wiki().dir, &["rev-parse", "HEAD"]),
        "pushed"
    );
    let tools = crate::tests::started(&app)["tools"].clone();
    let names: Vec<&str> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"resolve_conflicts") && !names.contains(&"edit_page"), "{names:?}");
}

/// When the steward cannot pick (not set up, a private page, or its wakes fail twice), both sides
/// stay, nothing is lost, and the page asks the person to tidy it.
#[tokio::test]
async fn without_the_steward_both_sides_stay() {
    let (app, _d, _url, phone) = synced("wiki-remote-both-kept").await;
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周会在周二", "周会在周三 合并不了")).unwrap();
    push_from(&phone, "steward@janus.local", "另一台 Mac 的管家");
    write(&app, "人/张三", &ZHANG.replace("周会在周二", "周会在周四"), Author::Steward);
    app.wiki_sync(true).await.unwrap();
    // The stand-in fails on 「合并不了」: two tries, then both kept.
    app.steward_tick_done().await.unwrap();
    assert!(app.merge_due(), "one more try");
    app.steward_tick_done().await.unwrap();
    assert!(!app.merge_due());
    let text = page(&app, "人/张三");
    assert!(text.contains("周会在周四 ^i2") && text.contains("周会在周三 合并不了 ^i3"), "{text}");
    let view = remote_view(&app);
    assert!(view["tidy"][0].as_str().unwrap().contains("「张三」"), "{view}");
    let p = app.wiki_page_view("人/张三", janus_base::lang::Lang::Zh).unwrap();
    assert!(p["tidy"].as_str().unwrap().contains("两边的内容都留着"), "{p}");
    // Once the person tidies it, the page no longer asks.
    let base = page(&app, "人/张三");
    app.save_wiki_page(typed(json!({ "name": "人/张三", "base": base, "text": ZHANG }))).unwrap();
    assert!(app.wiki_page_view("人/张三", janus_base::lang::Lang::Zh).unwrap()["tidy"].is_null());
    assert!(remote_view(&app)["tidy"].as_array().unwrap().is_empty());
}

/// A private page is never shown to the steward: both sides stay. A byte order mark before what says
/// so, which only one side may have, changes nothing.
#[tokio::test]
async fn a_private_page_keeps_both_sides() {
    let private = "---\nprivate: true\n---\n# 日记本\n\n## 记\n- 原来 ^i1\n";
    let marked = &*format!("\u{feff}{private}");
    for (name, here, there) in [
        ("wiki-remote-private", private, private),
        ("wiki-remote-private-marked", marked, marked),
        // Private on the side with the mark alone.
        ("wiki-remote-private-there", "# 日记本\n\n## 记\n- 原来 ^i1\n", marked),
    ] {
        let (app, _d, _url, phone) = synced(name).await;
        write(&app, "日记本", here, Author::Steward);
        app.wiki_sync(true).await.unwrap();
        git(&phone, &["pull", "-q", "--ff-only"]);
        std::fs::write(phone.join("日记本.md"), there.replace("原来", "手机上")).unwrap();
        push_from(&phone, "steward@janus.local", "另一台 Mac 的管家");
        write(&app, "日记本", &here.replace("原来", "这台 Mac"), Author::Steward);
        app.wiki_sync(true).await.unwrap();
        assert!(!app.merge_due(), "{name}");
        let text = page(&app, "日记本");
        assert!(text.contains("这台 Mac") && text.contains("手机上"), "{name}: {text}");
    }
}

/// Another device's editor ended every line as Windows does: only the words it changed meet the
/// ones changed here, and the rest stays whose it was.
#[tokio::test]
async fn other_line_endings_are_no_change() {
    let (app, _d, _url, phone) = synced("wiki-remote-crlf").await;
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周会在周二", "周会改到周三").replace('\n', "\r\n"))
        .unwrap();
    push_from(&phone, "me@phone.example", "记事本里改的");
    write(&app, "人/张三", &ZHANG.replace("产品负责人", "产品和设计负责人"), Author::Steward);
    app.wiki_sync(true).await.unwrap();
    assert!(!app.merge_due(), "no conflict");
    let store = app.wiki();
    let p = store.read("人/张三").unwrap().unwrap();
    assert!(p.text.contains("产品和设计负责人") && p.text.contains("周会改到周三 ^i2"), "{}", p.text);
    let who = store.blame("人/张三");
    let of = |id: &str| who[p.parsed.item(id).unwrap().line];
    assert_eq!((who[2], of("i1")), (Some(Author::Steward), Some(Author::Steward)));
    assert!(of("i2").is_none_or(Author::persons));
}

/// The repository has two pages whose names differ in case alone, one from here: one file on
/// this computer. The sync says so and writes nothing, until one goes by another name.
#[tokio::test]
async fn names_that_are_one_file_here_are_said() {
    let (app, _d, _url, phone) = synced("wiki-remote-twins").await;
    std::fs::create_dir_all(phone.join("主题")).unwrap();
    std::fs::write(phone.join("主题/rust.md"), "# rust\n\n手机上的。\n").unwrap();
    push_from(&phone, "me@phone.example", "手机上建的");
    write(&app, "主题/Rust", "# Rust\n\n这边的。\n", Author::Steward);
    let before = git(&app.wiki().dir, &["rev-parse", "HEAD"]);
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    let title = view["problem"]["title"].as_str().unwrap();
    assert!(title.contains("「主题/Rust」和「主题/rust」") && title.contains("只差大小写"), "{view}");
    assert!(page(&app, "主题/Rust").contains("这边的"));
    assert_eq!(git(&app.wiki().dir, &["rev-parse", "HEAD"]), before);
    git(&phone, &["mv", "主题/rust.md", "主题/Rust 语言.md"]);
    push_from(&phone, "me@phone.example", "改名");
    app.wiki_sync(true).await.unwrap();
    assert_eq!(remote_view(&app)["tone"], "green");
    assert!(page(&app, "主题/Rust 语言").contains("手机上的") && page(&app, "主题/Rust").contains("这边的"));
}

/// A page another device named in other letters comes in under that name, its words changed here
/// meanwhile or not.
#[tokio::test]
async fn a_page_renamed_in_case_elsewhere_follows() {
    for changed in [false, true] {
        let (app, d, url, phone) = synced(if changed { "wiki-remote-case-both" } else { "wiki-remote-case" }).await;
        let text = "# Rust\n\n一门语言。\n\n## 概述\n- 编译慢 ^i1\n- 类型严格 ^i2\n";
        write(&app, "主题/Rust", text, Author::Steward);
        app.wiki_sync(true).await.unwrap();
        git(&phone, &["pull", "-q", "--ff-only"]);
        git(&phone, &["mv", "主题/Rust.md", "主题/rust.md"]);
        push_from(&phone, "me@phone.example", "改名");
        if changed {
            write(&app, "主题/Rust", &text.replace("编译慢", "编译快了"), Author::Steward);
        }
        app.wiki_sync(true).await.unwrap();
        let store = app.wiki();
        assert_eq!(remote_view(&app)["tone"], "green", "{}", remote_view(&app));
        assert_eq!(store.names(), ["主题/rust", "人/张三"]);
        assert!(store.recased().is_empty() && store.pending().unwrap().is_empty());
        assert_eq!(page(&app, "主题/rust").contains("编译快了"), changed);
        assert_eq!(git(&d, &["--git-dir", &url, "rev-parse", "main"]), git(&store.dir, &["rev-parse", "HEAD"]));
    }
}

/// A file Windows does not take stops the sync with what to do; elsewhere it comes in.
#[tokio::test]
async fn a_name_the_system_does_not_take_is_said() {
    let (app, _d, _url, phone) = synced("wiki-remote-names").await;
    // Put in the repository without a file of that name, which Windows would not make either.
    let blob = git(&phone, &["rev-parse", "HEAD:人/张三.md"]);
    git(
        &phone,
        &["-c", "core.protectNTFS=false", "update-index", "--add", "--cacheinfo", &format!("100644,{blob},吃什么?.md")],
    );
    git(&phone, &["commit", "-qm", "手机上建的"]);
    git(&phone, &["push", "-q", "origin", "main"]);
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    if cfg!(windows) {
        assert!(view["problem"]["title"].as_str().unwrap().contains("「吃什么?」"), "{view}");
        assert!(app.wiki().pending().unwrap().is_empty());
    } else {
        assert_eq!(view["tone"], "green", "{view}");
    }
}

/// A file that cannot be changed now (another program holds it on Windows) leaves the wiki as it was:
/// what else came in is not taken for the person's, and all of it comes in once it can.
#[tokio::test]
async fn a_file_held_open_leaves_the_wiki_as_it_was() {
    let (app, _d, _url, phone) = synced("wiki-remote-held").await;
    write(&app, "主题/Rust", "# Rust\n\n一门语言。\n", Author::Steward);
    app.wiki_sync(true).await.unwrap();
    git(&phone, &["pull", "-q", "--ff-only"]);
    std::fs::write(phone.join("主题/Rust.md"), "# Rust\n\n系统语言。\n").unwrap();
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周二", "周三")).unwrap();
    std::fs::write(phone.join("主题/新页.md"), "# 新页\n").unwrap();
    push_from(&phone, "steward@janus.local", "另一台 Mac 的管家");
    let store = app.wiki();
    let before = git(&store.dir, &["rev-parse", "HEAD"]);
    let changed = |page: &str| std::fs::metadata(store.dir.join(page)).unwrap().modified().unwrap();
    let written = changed("主题/Rust.md");
    let free = janus_base::testkit::system::hold(&store.dir.join("人/张三.md"));
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    assert!(view["problem"]["title"].as_str().unwrap().contains("「张三」的文件改不了"), "{view}");
    assert!(store.pending().unwrap().is_empty(), "{:?}", store.pending());
    assert_eq!(git(&store.dir, &["rev-parse", "HEAD"]), before);
    assert_eq!(store.names(), ["主题/Rust", "人/张三"]);
    if cfg!(windows) {
        assert_eq!(changed("主题/Rust.md"), written, "looked at before any file is written");
    }
    drop(free);
    app.wiki_sync(false).await.unwrap();
    assert_eq!(remote_view(&app)["tone"], "green");
    assert_eq!(store.names(), ["主题/Rust", "主题/新页", "人/张三"]);
    assert!(store.blame("主题/Rust").iter().all(|a| *a == Some(Author::Steward)));
}

/// More than a few pages taken out in the repository wait for the person: kept, they go back up.
#[tokio::test]
async fn many_pages_taken_out_wait_for_the_person() {
    let (app, _d, url, phone) = synced("wiki-remote-removes").await;
    for n in 1..=4 {
        write(&app, &format!("主题/题{n}"), &format!("# 题{n}\n\n## 概述\n- 内容 ^i1\n"), Author::Person);
    }
    app.wiki_sync(true).await.unwrap();
    git(&phone, &["pull", "-q", "--ff-only"]);
    std::fs::remove_dir_all(phone.join("主题")).unwrap();
    push_from(&phone, "me@phone.example", "删了");
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    assert!(view["ask"]["line"].as_str().unwrap().contains("删了 4 页"), "{view}");
    assert!(app.wiki().dir.join("主题/题1.md").exists(), "nothing taken out yet");
    app.answer_wiki_remote(AnswerAsk { choice: super::remote::Choice::Keep }).await.unwrap();
    assert!(app.wiki().dir.join("主题/题4.md").exists());
    let head = git(&app.wiki().dir, &["rev-parse", "HEAD"]);
    assert_eq!(git(Path::new("/"), &["--git-dir", &url, "rev-parse", "main"]), head, "put back in the repository");
    assert!(remote_view(&app)["ask"].is_null());
}

/// A rewritten history waits for the person: the repository's taken, this Mac follows it.
#[tokio::test]
async fn a_rewritten_history_waits_for_the_person() {
    let (app, _d, _url, phone) = synced("wiki-remote-rewritten").await;
    git(&phone, &["commit", "-q", "--amend", "-m", "改写", "--allow-empty"]);
    git(&phone, &["push", "-q", "--force", "origin", "main"]);
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    assert!(view["ask"]["line"].as_str().unwrap().contains("历史被改写"), "{view}");
    app.answer_wiki_remote(AnswerAsk { choice: super::remote::Choice::Theirs }).await.unwrap();
    assert_eq!(git(&app.wiki().dir, &["rev-parse", "HEAD"]), git(&phone, &["rev-parse", "HEAD"]));
    assert!(remote_view(&app)["ask"].is_null());
}

/// A rewritten history asked about is asked again after a restart: the sync point stays where it
/// was until the person answers, so a sync with nothing remembered does not merge it unasked.
#[tokio::test]
async fn a_rewritten_history_is_asked_again_after_a_restart() {
    let (app, _d, url, phone) = synced("wiki-remote-rewritten-restart").await;
    let before = git(&app.wiki().dir, &["rev-parse", "HEAD"]);
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周二", "周五")).unwrap();
    git(&phone, &["add", "-A"]);
    git(&phone, &["commit", "-q", "--amend", "-m", "改写"]);
    git(&phone, &["push", "-q", "--force", "origin", "main"]);
    app.wiki_sync(true).await.unwrap();
    assert!(remote_view(&app)["ask"]["line"].as_str().unwrap().contains("历史被改写"));
    // What a restart forgets.
    *app.state.wiki_sync.state.lock().unwrap() = Default::default();
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    assert!(view["ask"]["line"].as_str().unwrap().contains("历史被改写"), "asked again: {view}");
    assert_eq!(git(&app.wiki().dir, &["rev-parse", "HEAD"]), before, "nothing merged unasked");
    assert!(!page(&app, "人/张三").contains("周五"));
    app.answer_wiki_remote(AnswerAsk { choice: super::remote::Choice::Ours }).await.unwrap();
    assert_eq!(git(Path::new("/"), &["--git-dir", &url, "rev-parse", "main"]), before, "this Mac's stands");
    assert!(remote_view(&app)["ask"].is_null());
}

/// Git may open a window to sign in with only for what the person just asked for: the first word with
/// the repository when they connect it or sync now, never a sync by the clock. Without a sign-in, both
/// say where to get one.
#[tokio::test]
async fn only_the_person_s_own_click_may_ask_for_a_sign_in() {
    let (app, d) = ready("wiki-remote-sign-in");
    let store = app.wiki();
    write(&app, "人/张三", ZHANG, Author::Steward);
    // In ssh's place: what Janus told Git of its window, and no sign-in. A machine may say `Never` for itself.
    let log = d.join("asked.txt");
    let ssh = format!(
        "if [ \"$GCM_INTERACTIVE\" = never ]; then echo never; else echo may; fi >> '{}'; echo 'git@git.example.com: Permission denied (publickey).' >&2; false",
        log.written().replace('\\', "/")
    );
    git(&store.dir, &["config", "core.sshCommand", &ssh]);
    // Or Git first runs it once to see which ssh it is.
    git(&store.dir, &["config", "ssh.variant", "ssh"]);
    let asked = || std::fs::read_to_string(&log).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let url = "git@git.example.com:me/wiki.git";

    let v = connect(&app, url).await;
    assert_eq!((states(&v), asked()), (vec!["ok".into(), "failed".into()], "may".into()), "{v}");
    let how = format!("git ls-remote {url}");
    assert!(v["checks"][1]["detail"].as_str().unwrap().contains(&how), "{v}");

    let mut s = app.steward_settings().unwrap();
    s.wiki_remote = Some(url.into());
    app.k.db.put_app_setting(&s, janus_base::util::now_ms()).unwrap();
    app.wiki_sync(false).await.unwrap();
    app.wiki_sync(true).await.unwrap();
    assert_eq!(asked(), "may never never");
    app.sync_wiki_now().await.unwrap();
    assert_eq!(asked(), "may never never may");
    let view = remote_view(&app);
    assert!(view["problem"]["fix"].as_str().unwrap().contains(&how), "{view}");
}

/// A push that fails is said on the wiki, this Mac keeps its changes, and the next sync tries
/// again.
#[tokio::test]
async fn a_failed_push_is_said_and_tried_again() {
    let (app, d, url, _) = synced("wiki-remote-failed").await;
    std::fs::rename(&url, d.join("moved.git")).unwrap();
    write(&app, "我", "# 我\n\n## 偏好\n- 早起 ^i1\n", Author::Person);
    app.wiki_sync(true).await.unwrap();
    let view = remote_view(&app);
    assert_eq!(view["tone"], "red", "{view}");
    assert!(view["line"].as_str().unwrap().contains("没能同步"), "{view}");
    std::fs::rename(d.join("moved.git"), &url).unwrap();
    app.wiki_sync(true).await.unwrap();
    assert_eq!(remote_view(&app)["tone"], "green");
    assert_eq!(
        git(Path::new("/"), &["--git-dir", &url, "rev-parse", "main"]),
        git(&app.wiki().dir, &["rev-parse", "HEAD"])
    );
}

/// A sync that changes nothing else still moves the times the page shows, which are to the
/// minute: the app hears of it when the minute changed. It used to keep showing the push before,
/// as long as nothing else of the steward changed.
#[tokio::test]
async fn a_push_in_another_minute_tells_the_app() {
    let (app, _d, _url, _) = synced("wiki-remote-minute").await;
    // The sync connecting started in the background is over before the app listens.
    app.wiki_sync(false).await.unwrap();
    write(&app, "我", "# 我\n\n## 偏好\n- 早起 ^i1\n", Author::Person);
    app.state.wiki_sync.age(60_000);
    let before = remote_view(&app);
    let mut heard = app.k.changes.subscribe();
    app.wiki_sync(false).await.unwrap();
    let after = remote_view(&app);
    assert!(after["tone"] == "green" && after["detail"] != before["detail"], "{before} → {after}");
    assert!(
        std::iter::from_fn(|| heard.try_recv().ok()).any(|c| matches!(c, janus_kernel::Change::Steward)),
        "the app hears that the time it pushed moved: {after}"
    );
}

/// A page the repository holds as a link to a file elsewhere comes in as a file holding the
/// link's target: nothing outside the wiki is read through it.
#[tokio::test]
async fn a_link_in_the_repository_is_not_followed() {
    let (app, d, _url, phone) = synced("wiki-remote-link").await;
    let secret = d.join("secret.txt");
    std::fs::write(&secret, "密钥\n").unwrap();
    janus_base::sys::link(&secret, phone.join("人/李四.md")).unwrap();
    push_from(&phone, "me@phone.example", "链接");
    app.wiki_sync(true).await.unwrap();
    let file = app.wiki().dir.join("人/李四.md");
    assert!(!std::fs::symlink_metadata(&file).unwrap().file_type().is_symlink());
    assert!(!std::fs::read_to_string(&file).unwrap().contains("密钥"));
}

/// The person changed the same line on two devices: the steward picks, as between two stewards.
#[tokio::test]
async fn the_steward_picks_between_the_person_s_two_devices() {
    let (app, _d, _url, phone) = synced("wiki-remote-person-twice").await;
    std::fs::write(phone.join("人/张三.md"), ZHANG.replace("周会在周二", "周会改到周三，以仓库为准")).unwrap();
    push_from(&phone, "me@phone.example", "手机上改的");
    let base = page(&app, "人/张三");
    app.save_wiki_page(typed(
        json!({ "name": "人/张三", "base": base, "text": ZHANG.replace("周会在周二", "周会改到周四") }),
    ))
    .unwrap();
    app.sync_wiki_now().await.unwrap();
    assert!(app.merge_due(), "waits for the steward: {}", remote_view(&app));
    app.steward_tick_done().await.unwrap();
    let text = page(&app, "人/张三");
    assert!(text.contains("周会改到周三，以仓库为准") && !text.contains("周四"), "{text}");
}
