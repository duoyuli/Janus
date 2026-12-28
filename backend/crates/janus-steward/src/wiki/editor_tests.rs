//! What other editors do to a page's file beside its words: their line endings, a mark at its
//! start, its name in other letters. None of it makes the steward's words the person's, nor shows
//! the steward what the person keeps from it.

use super::store::Author;
use crate::Steward;
use crate::tests::ready;
use janus_base::lang::Lang;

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
        serde_json::json!({ "name": "主题/rust", "text": format!("{base}- 类型严格\n"), "base": base }),
    ))
    .unwrap();
    assert_eq!(app.wiki_page_view("rust", Lang::Zh).unwrap()["history"][0]["canUndo"], true);

    // Undone, both: the words, then the name.
    let undo = |n: usize| {
        let commit = store.history("主题/rust", 9)[n].sha.clone();
        app.restore_wiki_page(crate::testkit::typed(serde_json::json!({ "name": "主题/rust", "commit": commit })))
    };
    undo(1).unwrap_err();
    undo(0).unwrap();
    assert_eq!(store.read("主题/rust").unwrap().unwrap().text, base);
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
    app.restore_wiki_page(crate::testkit::typed(serde_json::json!({ "name": "主题/rust", "commit": commit }))).unwrap();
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
