//! What other editors do to a page's file beside its words: their line endings, a mark at its
//! start, its name in other letters. None of it makes the steward's words the person's, nor shows
//! the steward what the person keeps from it.

use super::store::Author;
use crate::Steward;
use crate::agent::work::{Task, Wake};
use crate::store::wiki::{FollowUp, NotedBy, Standing, Suggestion, SuggestionAction, SuggestionState, WikiDb};
use crate::tests::ready;
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use serde_json::json;

/// Let the file of page `name` have been left alone a while.
fn left_alone(app: &Steward, name: &str) {
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 60);
    let file = app.wiki().file(name).unwrap();
    std::fs::File::options().write(true).open(file).unwrap().set_modified(old).unwrap();
}

/// Page `name` as the steward wrote it.
fn written(app: &Steward, name: &str, text: &str) {
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    store.write(name, text).unwrap();
    store.commit(&[&format!("{name}.md")], Author::Steward, "setup").unwrap();
}

/// An editor that ends lines as Windows does changes every line of the file: only the ones with
/// other words are the person's, and the page keeps its own line endings.
#[tokio::test]
async fn an_editors_line_endings_do_not_make_a_page_the_person_s() {
    let (app, _d) = ready("wiki-crlf");
    let store = app.wiki();
    written(&app, "主题/Rust", "# Rust\n\n一门语言。\n\n## 概述\n- 编译慢 ^i1\n- 类型严格 ^i2\n");
    let file = store.file("主题/Rust").unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    // Nothing but the endings: no change of anyone's.
    std::fs::write(&file, text.replace('\n', "\r\n")).unwrap();
    left_alone(&app, "主题/Rust");
    assert_eq!(app.sync_wiki().unwrap(), 0);
    assert_eq!(store.history("主题/Rust", 9).len(), 1);
    assert!(store.pending().unwrap().is_empty(), "nor one that waits");
    assert_eq!(app.wiki_page_view("Rust", Lang::Zh).unwrap()["history"][0]["canUndo"], true);

    std::fs::write(&file, text.replace("编译慢", "编译快了").replace('\n', "\r\n")).unwrap();
    left_alone(&app, "主题/Rust");
    assert_eq!(app.sync_wiki().unwrap(), 1);
    let p = store.read("主题/Rust").unwrap().unwrap();
    assert!(!p.text.contains('\r'), "{:?}", p.text);
    let mine: Vec<usize> =
        (0..).zip(store.blame("主题/Rust")).filter(|(_, a)| a.is_none_or(Author::persons)).map(|(n, _)| n).collect();
    assert_eq!(mine, [p.parsed.item("i1").unwrap().line]);
}

/// A page whose endings another computer changed (it came in committed that way) is the steward's
/// where the words are.
#[test]
fn a_page_committed_with_other_line_endings_keeps_who_wrote_it() {
    let (app, _d) = ready("wiki-crlf-committed");
    let text = "# Rust\n\n## 概述\n- 编译慢 ^i1\n";
    written(&app, "主题/Rust", text);
    let store = app.wiki();
    store.write("主题/Rust", &text.replace('\n', "\r\n")).unwrap();
    store.commit(&["主题/Rust.md"], Author::Person, "endings").unwrap();
    assert!(store.blame("主题/Rust").iter().all(|a| *a == Some(Author::Steward)));
}

/// Notepad and PowerShell may put a byte order mark first: what the page says before its title,
/// that it is private above all, still counts.
#[tokio::test]
async fn a_mark_at_the_start_does_not_open_a_private_page() {
    let text = "\u{feff}---\nprivate: true\naliases: [检查]\n---\n# 体检\n\n## 结果\n- 血压偏高\n";
    let (app, _d) = ready("wiki-bom");
    written(&app, "我", "# 我\n");
    let store = app.wiki();
    std::fs::write(store.dir.join("体检.md"), text).unwrap();
    let p = store.read("体检").unwrap().unwrap().parsed;
    assert!(p.private && p.aliases == ["检查"] && p.summary_text.is_empty(), "{p:?}");
    left_alone(&app, "体检");
    assert_eq!(app.sync_wiki().unwrap(), 1);
    assert!(store.read("体检").unwrap().unwrap().text.starts_with("---\n"));
}

/// Nothing the steward or an Agent is given holds a private page that starts with such a mark: not
/// the pages it lists, searches, reads and changes, those a conversation names, the checks of a
/// look and a revisit, the brief (its name either, also once it was taken out), a follow-up sent
/// to a project, nor 「关于你」. What a merge asks is `sync_tests`'.
#[tokio::test]
async fn a_private_page_with_a_mark_at_its_start_reaches_nobody() {
    let private = |rest: &str| format!("\u{feff}---\nprivate: true\naliases: [检查]\n---\n{rest}");
    let (app, _d) = ready("wiki-bom-paths");
    let store = app.wiki();
    written(&app, "人/张三", "# 张三\n\n医生。\n");
    for (name, rest) in [
        ("主题/体检", "# 体检\n\n血压偏高。\n\n## 概述\n- 血压 150 ^i1\n"),
        ("我", "# 我\n\n## 偏好\n- 不提血压 ^i1\n"),
    ] {
        std::fs::create_dir_all(store.file(name).unwrap().parent().unwrap()).unwrap();
        // As Git may hold it: committed with its mark.
        std::fs::write(store.file(name).unwrap(), private(rest)).unwrap();
        store.commit(&[&format!("{name}.md")], Author::Person, "setup").unwrap();
    }
    let l = Lang::Zh;
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    for (tool, args) in [
        ("wiki_pages", json!({})),
        ("wiki_search", json!({ "words": "血压" })),
        ("wiki_search", json!({ "words": "检查" })),
    ] {
        let (text, _) = app.steward_tool(&mut w, tool, &args, l).await;
        assert!(!text.contains("血压") && !text.contains("体检"), "{tool}: {text}");
    }
    for (tool, args) in [
        ("read_page", json!({ "page": "体检" })),
        ("read_page", json!({ "page": "检查" })),
        ("edit_page", json!({ "page": "体检", "add": [{ "section": "概述", "text": "x" }] })),
    ] {
        let (text, error) = app.steward_tool(&mut w, tool, &args, l).await;
        assert!(error && text.contains("私有") && !text.contains("血压"), "{tool}: {text}");
    }
    assert!(app.named_pages("体检和检查怎么样", l).unwrap().1.is_empty());
    assert!(!app.wiki_lint(l).contains("体检"), "{}", app.wiki_lint(l));
    assert!(app.about_you_snapshot(l).is_none());
    let index = store.index();
    assert!(index.contains("[[体检]]\n") && !index.contains("血压"), "{index}");
    let f = FollowUp {
        id: "f1".into(),
        text: "约医生".into(),
        due: None,
        standing: Standing::Open,
        created_at: now_ms(),
        by: NotedBy::Steward,
        project: None,
        page: Some("体检".into()),
        sent: None,
    };
    let goal = app.follow_up_goal(&f, &app.k.clock(), l);
    assert!(!goal.contains("血压"), "{goal}");
    let materials = app
        .brief_materials(Some(&crate::brief_news_tests::since(now_ms() - 3_600_000)))
        .unwrap()
        .words(&app.k.clock(), l);
    assert!(materials.contains("- 张三") && !materials.contains("体检"), "{materials}");
    store.remove("主题/体检").unwrap();
    store.commit(&["主题/体检.md"], Author::Person, "gone").unwrap();
    let materials = app
        .brief_materials(Some(&crate::brief_news_tests::since(now_ms() - 3_600_000)))
        .unwrap()
        .words(&app.k.clock(), l);
    assert!(!materials.contains("体检"), "{materials}");
}

/// Its file named in other letters, `rust.md` for `Rust.md`, is one file to Windows and macOS: the
/// page keeps its history and who wrote it.
#[tokio::test]
async fn a_page_renamed_in_case_alone_keeps_its_history() {
    let (app, _d) = ready("wiki-case");
    written(&app, "主题/Rust", "# Rust\n\n## 概述\n- 编译慢 ^i1\n");
    let store = app.wiki();
    std::fs::rename(store.file("主题/Rust").unwrap(), store.file("主题/rust").unwrap()).unwrap();
    left_alone(&app, "主题/rust");
    app.sync_wiki().unwrap();
    assert_eq!(store.names(), ["主题/rust"]);
    assert!(store.pending().unwrap().is_empty());
    assert!(store.blame("主题/rust").iter().all(|a| *a == Some(Author::Steward)), "{:?}", store.blame("主题/rust"));
    assert!(!store.history("主题/rust", 9).is_empty());
    let base = store.read("主题/rust").unwrap().unwrap().text;
    app.save_wiki_page(crate::testkit::typed(
        json!({ "name": "主题/rust", "text": format!("{base}- 类型严格\n"), "base": base }),
    ))
    .unwrap();
    assert_eq!(app.wiki_page_view("rust", Lang::Zh).unwrap()["history"][0]["canUndo"], true);

    // Undone, both: the words, then the name.
    let undo = |n: usize| {
        let commit = store.history("主题/rust", 9)[n].sha.clone();
        app.restore_wiki_page(crate::testkit::typed(json!({ "name": "主题/rust", "commit": commit })))
    };
    undo(1).unwrap_err();
    undo(0).unwrap();
    assert_eq!(store.read("主题/rust").unwrap().unwrap().text, base);
}

/// The steward's suggestions on a page and its mark of a change not looked at go with it to its name in
/// other letters: the person still takes one or turns it down.
#[tokio::test]
async fn a_page_renamed_in_case_alone_keeps_its_suggestions_and_mark() {
    let (app, _d) = ready("wiki-case-suggested");
    written(&app, "主题/Rust", "# Rust\n\n## 概述\n- 编译慢 ^i1\n- 类型严格 ^i2\n");
    for (id, item, was, text, state) in [
        ("g3", "i2", "类型严格", "类型宽松", SuggestionState::Dismissed),
        ("g1", "i1", "编译慢", "增量编译不慢", SuggestionState::Open),
        ("g2", "i2", "类型严格", "类型很严格", SuggestionState::Open),
    ] {
        let g = Suggestion {
            id: id.into(),
            page: "主题/Rust".into(),
            item: Some(item.into()),
            action: SuggestionAction::Update,
            was: was.into(),
            text: text.into(),
            why: String::new(),
            refs: vec![],
            state,
            created_at: now_ms(),
            decided_at: None,
        };
        app.k.db.put_suggestion(&g).unwrap();
    }
    app.k.db.wiki_changed("主题/Rust", now_ms()).unwrap();
    let store = app.wiki();
    std::fs::rename(store.file("主题/Rust").unwrap(), store.file("主题/rust").unwrap()).unwrap();
    app.sync_wiki().unwrap();

    let open = app.k.db.open_suggestions().unwrap();
    assert_eq!(
        open.iter().map(|g| (g.id.as_str(), g.page.as_str())).collect::<Vec<_>>(),
        [("g1", "主题/rust"), ("g2", "主题/rust")]
    );
    assert!(app.k.db.wiki_unseen().unwrap().contains("主题/rust"));
    let turned_down = app.k.db.suggestion("g3").unwrap().unwrap();
    assert!(app.k.db.suggestion_dismissed(&turned_down).unwrap() && turned_down.page == "主题/rust");
    app.adopt_suggestion("g1").unwrap();
    app.dismiss_suggestion("g2").unwrap();
    assert!(app.k.db.open_suggestions().unwrap().is_empty());
    let text = store.read("主题/rust").unwrap().unwrap().text;
    assert!(text.contains("增量编译不慢") && text.contains("- 类型严格"), "{text}");
}

/// The commit of a name in other letters is of that page alone: what the person staged of other pages
/// stays staged, and is theirs to commit.
#[tokio::test]
async fn a_page_renamed_in_case_alone_leaves_what_is_staged() {
    let (app, _d) = ready("wiki-case-staged");
    written(&app, "主题/Rust", "# Rust\n\n## 概述\n- 编译慢 ^i1\n");
    written(&app, "主题/Go", "# Go\n\n## 概述\n- 编译快 ^i1\n");
    let store = app.wiki();
    let git = |args: &[&str]| janus_base::git::read(&store.dir, args).unwrap();
    store.write("主题/Go", "# Go\n\n## 概述\n- 编译很快 ^i1\n").unwrap();
    store.write("主题/新页", "# 新页\n").unwrap();
    janus_base::git::write(&store.dir, &["add", "--", "主题/Go.md", "主题/新页.md"]).unwrap();
    let staged = git(&["diff", "--cached"]);
    // The page itself is staged too, then written on.
    store.write("主题/Rust", "# Rust\n\n## 概述\n- 编译慢 ^i1\n- 一\n").unwrap();
    janus_base::git::write(&store.dir, &["add", "--", "主题/Rust.md"]).unwrap();
    store.write("主题/Rust", "# Rust\n\n## 概述\n- 编译慢 ^i1\n- 二\n").unwrap();
    std::fs::rename(store.file("主题/Rust").unwrap(), store.file("主题/rust").unwrap()).unwrap();
    app.sync_wiki().unwrap();

    let commit = store.history("主题/rust", 1)[0].sha.clone();
    let files = janus_base::git::files(&store.dir, &["show", "--no-renames", "--format=", "--name-only", &commit]);
    assert_eq!(files.unwrap(), ["主题/Rust.md", "主题/rust.md"]);
    assert_eq!(git(&["diff", "--cached"]), staged, "staged as it was");
    assert!(store.recased().is_empty() && git(&["show", "HEAD:主题/rust.md"]).contains("- 二"));
}

/// A name in other letters taken back is the name there was, the page whole.
#[tokio::test]
async fn a_page_renamed_in_case_alone_can_be_named_back() {
    let (app, _d) = ready("wiki-case-back");
    written(&app, "主题/Rust", "# Rust\n\n## 概述\n- 编译慢 ^i1\n");
    let store = app.wiki();
    std::fs::rename(store.file("主题/Rust").unwrap(), store.file("主题/rust").unwrap()).unwrap();
    assert_eq!(app.sync_wiki().unwrap(), 1);
    let commit = store.history("主题/rust", 1)[0].sha.clone();
    app.restore_wiki_page(crate::testkit::typed(json!({ "name": "主题/rust", "commit": commit }))).unwrap();
    assert_eq!(store.names(), ["主题/Rust"]);
    assert!(store.recased().is_empty() && store.pending().unwrap().is_empty());
    assert!(store.read("主题/Rust").unwrap().unwrap().text.contains("编译慢"));
}

/// A page's file that cannot be written leaves nothing beside it.
#[test]
fn a_page_not_written_leaves_nothing_behind() {
    let (app, _d) = ready("wiki-tmp");
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    std::fs::create_dir(store.dir.join("占着.md")).unwrap();
    store.write("占着", "# 占着\n").unwrap_err();
    assert!(!store.dir.join("占着.md.tmp").exists());
}

/// Who has a page's file open is not known, but that somebody does is what
/// stands in the way: said of the page, and nothing is lost over it.
#[test]
fn a_page_held_open_says_so() {
    let (app, _d) = ready("wiki-held-page");
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    store.write("咖啡", "# 咖啡\n旧的\n").unwrap();
    let file = store.dir.join("咖啡.md");
    let held = janus_base::testkit::system::hold(&file);
    if cfg!(windows) {
        let said = [store.write("咖啡", "# 咖啡\n新的\n").unwrap_err(), store.remove("咖啡").unwrap_err()];
        for why in said {
            let why = why.to_string();
            assert!(why.contains("「咖啡」的文件改不了"), "{why}");
            assert!(!why.contains(".md"), "{why}");
        }
        assert!(!store.dir.join("咖啡.md.tmp").exists());
        assert!(std::fs::read_to_string(&file).unwrap().contains("旧的"));
    }
    drop(held);
    store.write("咖啡", "# 咖啡\n新的\n").unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().contains("新的"));
}

/// A file that is there and is no UTF-8 text was not removed.
#[tokio::test]
async fn a_page_that_cannot_be_read_is_not_taken_for_gone() {
    let (app, _d) = ready("wiki-gbk");
    written(&app, "主题/Rust", "# Rust\n");
    let store = app.wiki();
    std::fs::write(store.file("主题/Rust").unwrap(), b"# Rust\n\n\xb1\xe0\xd2\xeb\n").unwrap();
    left_alone(&app, "主题/Rust");
    assert_eq!(app.sync_wiki().unwrap(), 1);
    assert!(store.history("主题/Rust", 1)[0].subject.contains("你改了这一页"));
}
