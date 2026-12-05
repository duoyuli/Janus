//! The wiki: pages read and changed line by line, the assistant's changes checked (sources it
//! read, quotes found, the person's words left to them), the person's edits in the app and in
//! their own editor, history and undo, private pages, and what a judgment is shown.

use super::page::{self, Lines, PageKind};
use super::store::Author;
use crate::assistant::SourceKind;
use crate::assistant::tests::ready;
use crate::assistant::work::Job;
use crate::db::LogKind;
use crate::lang::Lang;
use crate::orchestrator::App;
use serde_json::{Value, json};
use std::sync::Arc;

const PAGE: &str = "---
kind: person
aliases: [老张, \"Zhang San\"]
---
# 张三

产品负责人，管设计评审。

## 工作
- 负责 Janus 的设计评审 [^e1] ^i1
- 周会在周二 ^i2
用户自己写的一段话

## 关系
- 和李四是同学 ^i3

[^e1]: 「下周的设计评审还是张三来主持」——Janus 对话 · 2026-12-03
";

#[test]
fn a_page_reads_as_its_parts() {
    let p = page::parse(PAGE);
    assert_eq!(p.kind, PageKind::Person);
    assert_eq!(p.aliases, ["老张", "Zhang San"]);
    assert!(!p.private);
    assert_eq!(p.summary_text, "产品负责人，管设计评审。");
    assert_eq!(p.items.len(), 3);
    assert_eq!((p.items[0].id.as_str(), p.items[0].text.as_str()), ("i1", "负责 Janus 的设计评审"));
    assert_eq!(p.items[0].refs, ["e1"]);
    assert_eq!(p.items[2].section, "关系");
    assert_eq!(p.note("e1"), Some("「下周的设计评审还是张三来主持」——Janus 对话 · 2026-12-03"));
    assert_eq!(p.free.len(), 1, "the person's own line is kept apart");
    assert_eq!(p.next_id(), 4);
    let block = page::parse("---\nkind: me\nprivate: true\naliases:\n  - 小周\n---\n# 我\n");
    assert!(block.private && block.kind == PageKind::Me && block.aliases == ["小周"]);
}

#[test]
fn a_change_leaves_every_other_line_as_it_was() {
    let mut lines = Lines::of(PAGE);
    lines.add_item("工作", page::render_item("i4", "负责发布", &["e9".into()]));
    lines.add_item("偏好", page::render_item("i5", "喜欢早上开会", &[]));
    lines.replace_item("i2", page::render_item("i2", "周会改到周三", &[]));
    lines.add_note("e9", "「他负责发布」——笔记 · 2026-12-04");
    let text = lines.text();
    let p = page::parse(&text);
    assert_eq!(p.item("i4").unwrap().section, "工作");
    assert_eq!(p.item("i5").unwrap().section, "偏好", "a new section");
    assert_eq!(p.item("i2").unwrap().text, "周会改到周三");
    assert!(p.note("e9").is_some() && p.note("e1").is_some());
    for kept in
        ["用户自己写的一段话", "- 和李四是同学 ^i3", "aliases: [老张, \"Zhang San\"]", "产品负责人，管设计评审。"]
    {
        assert!(text.contains(kept), "{kept} kept: {text}");
    }
    // The section's new item goes after its last line, before the next section.
    let at = |s: &str| text.find(s).unwrap();
    assert!(at("负责发布") < at("## 关系") && at("负责发布") > at("用户自己写的一段话"));
    assert!(at("## 偏好") < at("[^e1]:"), "new sections go before the footnotes");

    let mut lines = Lines::of(PAGE);
    lines.set_summary("产品负责人。");
    assert_eq!(page::parse(&lines.text()).summary_text, "产品负责人。");
    let mut lines = Lines::of("---\nkind: topic\n---\n# 跑步\n");
    lines.set_summary("每周三次");
    assert_eq!(page::parse(&lines.text()).summary_text, "每周三次");

    // What the person wrote in their editor becomes items.
    let mut lines = Lines::of("# 我\n\n## 偏好\n- 不喝咖啡\n- 早睡 ^i7\n");
    assert!(lines.number_bullets());
    let p = page::parse(&lines.text());
    assert_eq!(p.item("i8").unwrap().text, "不喝咖啡");
    assert!(!lines.number_bullets(), "once");
}

#[test]
fn names_are_checked_and_compared_loosely() {
    assert!(page::valid_name("张三") && page::valid_name("Janus 项目"));
    for bad in ["", " 张三", "a/b", "..", ".hidden", "a#b", "a^b", "a[b]", "a:b", &"长".repeat(61)] {
        assert!(!page::valid_name(bad), "{bad}");
    }
    assert!(
        page::valid_path("人/张三")
            && !page::valid_path("../x")
            && !page::valid_path("/x")
            && !page::valid_path("a/.b")
    );
    assert_eq!(page::same_key("Zhang San"), page::same_key("zhangsan"));
    assert_eq!(page::same_key("ＪＡＮＵＳ"), page::same_key("janus"));
}

/// An app with one folder source holding `files`, collected.
async fn with_items(name: &str, files: &[(&str, &str)]) -> (Arc<App>, std::path::PathBuf) {
    let (app, d) = ready(name);
    let f = d.join("notes");
    std::fs::create_dir_all(&f).unwrap();
    for (n, t) in files {
        std::fs::write(f.join(n), t).unwrap();
    }
    app.add_assistant_source(&json!({ "kind": "folder", "path": f })).unwrap();
    app.collect_assistant(SourceKind::ALL).await.unwrap();
    (app, d)
}

fn item_id(app: &App, word: &str) -> String {
    app.db.find_items(&[word.to_string()], None, 1).unwrap()[0].id.clone()
}

async fn tool(app: &Arc<App>, job: Job, name: &str, args: Value) -> (String, bool) {
    let mut lookups = 0;
    app.assistant_tool(job, &mut lookups, name, &args, Lang::Zh).await
}

fn wiki_log(app: &App) -> Vec<crate::db::LogEntry> {
    app.db.log(100).unwrap().into_iter().filter(|e| e.kind == LogKind::Wiki).collect()
}

/// While looking over what came in, what it writes rests on items it read in this wake, each
/// with words found in the item; the page gets a footnote and the words are kept as cited.
#[tokio::test]
async fn what_it_writes_rests_on_what_it_read() {
    let (app, _d) = with_items("wiki-refs", &[("a.md", "下周的设计评审还是张三来主持，地点在三楼。")]).await;
    let item = item_id(&app, "张三");
    let add = |quote: &str| {
        json!({ "page": "张三", "kind": "person", "summary": "管设计评审",
                "add": [{ "section": "工作", "text": "主持设计评审", "refs": [{ "item": item, "quote": quote }] }] })
    };
    // Not read in this wake: refused.
    let (text, error) = tool(&app, Job::Organize, "edit_page", add("张三来主持")).await;
    assert!(error && text.contains("没有读到"), "{text}");
    // Nothing to rest on: refused.
    let mut lookups = 0;
    app.assistant_tool(Job::Organize, &mut lookups, "search_items", &json!({ "words": "张三" }), Lang::Zh).await;
    let (text, error) = tool(
        &app,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "kind": "person", "add": [{ "section": "工作", "text": "主持设计评审" }] }),
    )
    .await;
    assert!(error && text.contains("依据"), "{text}");
    // A quote that is not in the item: refused.
    let (text, error) = tool(&app, Job::Organize, "edit_page", add("张三不主持")).await;
    assert!(error && text.contains("逐字"), "{text}");
    assert!(app.wiki().names().is_empty(), "nothing written while refused");

    let (text, error) = tool(&app, Job::Organize, "edit_page", add("张三来主持")).await;
    assert!(!error, "{text}");
    let p = app.wiki().read("张三").unwrap().unwrap();
    let it = &p.parsed.items[0];
    assert_eq!((it.id.as_str(), it.text.as_str()), ("i1", "主持设计评审"));
    let cite = app.db.citation(&it.refs[0]).unwrap().unwrap();
    assert!(cite.quote == "张三来主持" && cite.body.contains("三楼") && cite.source == "notes", "{cite:?}");
    assert!(p.parsed.note(&it.refs[0]).unwrap().starts_with("「张三来主持」——notes · "), "{}", p.text);
    // One commit by the assistant, logged and undone by putting the page back.
    let log = wiki_log(&app);
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].data["author"], Author::Assistant.email());
    assert_eq!(app.wiki().history("张三", 5)[0].author, Some(Author::Assistant));
    // A second page under the same name or another name of it is refused.
    app.assistant_tool(Job::Organize, &mut lookups, "read_item", &json!({ "id": item }), Lang::Zh).await;
    let again = json!({ "page": "老张", "kind": "person", "aliases": ["张三"],
                        "add": [{ "section": "工作", "text": "x", "refs": [{ "item": item, "quote": "三楼" }] }] });
    let (text, error) = tool(&app, Job::Organize, "edit_page", again).await;
    assert!(error && text.contains("已经有「张三」"), "{text}");
    let secret = json!({ "page": "张三", "add": [{ "section": "工作", "text": "key sk-abcdefghijklmnopqrstuvwxyz0123456789", "refs": [{ "item": item, "quote": "三楼" }] }] });
    let (text, error) = tool(&app, Job::Organize, "edit_page", secret).await;
    assert!(error && text.contains("密钥"), "{text}");

    app.undo_assistant(&log[0].id).await.unwrap();
    assert!(app.wiki().read("张三").unwrap().is_none(), "the page it made is gone again");
}

/// What the person wrote, in the app or told in the conversation, the assistant does not change:
/// its rewrite becomes a suggestion they accept or not.
#[tokio::test]
async fn what_the_person_wrote_is_theirs() {
    let (app, _d) = with_items("wiki-owner", &[("a.md", "张三下个月起不再管设计评审，改管发布。")]).await;
    app.save_wiki_page(&json!({ "name": "张三", "text": "---\nkind: person\n---\n# 张三\n\n## 工作\n- 管设计评审\n" }))
        .unwrap();
    let p = app.wiki().read("张三").unwrap().unwrap();
    assert_eq!(p.parsed.items[0].id, "i1", "the person's bullet got an id");
    let view = app.wiki_page_view("张三", Lang::Zh).unwrap();
    assert_eq!(view["sections"][0]["items"][0]["mine"], true, "{view}");

    let item = item_id(&app, "张三");
    let mut lookups = 0;
    app.assistant_tool(Job::Organize, &mut lookups, "read_item", &json!({ "id": item }), Lang::Zh).await;
    let (text, _) = tool(&app, Job::Organize, "read_page", json!({ "page": "张三" })).await;
    assert!(text.contains("用户自己写的条目") && text.contains("^i1"), "{text}");
    let rewrite = |why: &str| {
        json!({ "page": "张三", "update": [{ "id": "i1", "text": "管发布", "why": why,
                "refs": [{ "item": item, "quote": "改管发布" }] }] })
    };
    let (text, error) = tool(&app, Job::Organize, "edit_page", rewrite("")).await;
    assert!(error && text.contains("why"), "a change to theirs says why: {text}");
    let (text, error) = tool(&app, Job::Organize, "edit_page", rewrite("下个月起改管发布")).await;
    assert!(!error && text.contains("建议"), "{text}");
    assert_eq!(app.wiki().read("张三").unwrap().unwrap().parsed.items[0].text, "管设计评审", "their words stay");
    let open = app.db.open_suggestions().unwrap();
    assert_eq!((open.len(), open[0].was.as_str(), open[0].text.as_str()), (1, "管设计评审", "管发布"));
    let (text, _) =
        tool(&app, Job::Organize, "edit_page", json!({ "page": "张三", "retract": [{ "id": "i1", "why": "过时" }] }))
            .await;
    assert!(text.contains("建议"), "{text}");
    assert_eq!(app.db.open_suggestions().unwrap().len(), 1, "a newer one on the same item replaces it");
    app.dismiss_suggestion(&app.db.open_suggestions().unwrap()[0].id).unwrap();

    // Accepted, the change is made as theirs.
    tool(&app, Job::Organize, "edit_page", rewrite("下个月起改管发布")).await;
    let g = app.db.open_suggestions().unwrap()[0].clone();
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert_eq!(view["wiki"]["suggestions"][0]["id"], g.id.as_str(), "{}", view["wiki"]);
    app.accept_suggestion(&g.id).unwrap();
    let p = app.wiki().read("张三").unwrap().unwrap();
    assert_eq!(p.parsed.items[0].text, "管发布");
    assert!(p.parsed.note(&p.parsed.items[0].refs[0]).is_some(), "with its source");
    assert_eq!(app.wiki().history("张三", 1)[0].author, Some(Author::Person));
    assert!(app.accept_suggestion(&g.id).is_err(), "once");

    // What the person tells it in the conversation is theirs too.
    let (text, error) = tool(
        &app,
        Job::Reply,
        "edit_page",
        json!({ "page": "张三", "update": [{ "id": "i1", "text": "管发布和上线" }] }),
    )
    .await;
    assert!(!error && !text.contains("建议"), "{text}");
    assert_eq!(app.wiki().history("张三", 1)[0].author, Some(Author::Relayed));
    let (text, _) =
        tool(&app, Job::Organize, "edit_page", json!({ "page": "张三", "retract": [{ "id": "i1", "why": "x" }] }))
            .await;
    assert!(text.contains("建议"), "the assistant cannot take it back either: {text}");
}

/// A page changed in the person's own editor is committed as theirs once they leave it; while
/// they are at it, the assistant leaves it alone.
#[tokio::test]
async fn edits_in_another_editor_become_the_person_s() {
    let (app, _d) = ready("wiki-editor");
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    let file = store.dir.join("我.md");
    std::fs::write(&file, "---\nkind: me\n---\n# 我\n\n## 偏好\n- 不喝咖啡\n").unwrap();
    let (text, error) =
        tool(&app, Job::Reply, "edit_page", json!({ "page": "我", "add": [{ "section": "偏好", "text": "早睡" }] }))
            .await;
    assert!(error && text.contains("还没改完"), "{text}");
    assert_eq!(app.sync_wiki().unwrap(), 0, "not while it was just changed");

    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 60);
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    assert_eq!(app.sync_wiki().unwrap(), 1);
    let p = store.read("我").unwrap().unwrap();
    assert_eq!(p.parsed.items[0].id, "i1");
    assert_eq!(store.history("我", 1)[0].author, Some(Author::Person));
    assert!(store.blame("我").iter().all(|a| *a == Some(Author::Person)));
    assert!(store.pending().is_empty());
    let (text, error) =
        tool(&app, Job::Reply, "edit_page", json!({ "page": "我", "add": [{ "section": "偏好", "text": "早睡" }] }))
            .await;
    assert!(!error, "{text}");

    // Removed in the editor: committed as theirs too.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(app.sync_wiki().unwrap(), 1);
    assert!(store.names().is_empty());
    let row = &app.assistant_view(Lang::Zh, None).unwrap()["log"][0]["rows"][0];
    assert!(row["line"].as_str().unwrap().contains("你删了这一页"), "{row}");
}

/// A page the person marks private is never read, searched, changed or shown to a judgment.
#[tokio::test]
async fn a_private_page_is_the_person_s_alone() {
    let (app, _d) = ready("wiki-private");
    app.save_wiki_page(
        &json!({ "name": "体检", "text": "---\nkind: note\nprivate: true\n---\n# 体检\n\n## 结果\n- 血压偏高\n" }),
    )
    .unwrap();
    app.save_wiki_page(&json!({ "name": "张三", "text": "---\nkind: person\n---\n# 张三\n\n设计评审的负责人。\n" }))
        .unwrap();
    let (text, _) = tool(&app, Job::Reply, "wiki_pages", json!({})).await;
    assert!(text.contains("张三") && !text.contains("体检"), "{text}");
    let (text, _) = tool(&app, Job::Reply, "wiki_search", json!({ "words": "血压" })).await;
    assert!(!text.contains("血压"), "{text}");
    let (text, error) = tool(&app, Job::Reply, "read_page", json!({ "page": "体检" })).await;
    assert!(error && text.contains("私有"), "{text}");
    let (text, error) =
        tool(&app, Job::Reply, "edit_page", json!({ "page": "体检", "add": [{ "section": "结果", "text": "x" }] }))
            .await;
    assert!(error && text.contains("私有"), "{text}");
    let slices = app.wiki_slices(&["体检报告出来了", "张三说评审改期"], Lang::Zh);
    assert!(slices.contains("设计评审的负责人") && !slices.contains("血压"), "{slices}");
    assert!(app.wiki_slices(&["无关的通知"], Lang::Zh).is_empty(), "no page, nothing shown");
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let pages: Vec<&Value> =
        view["wiki"]["groups"].as_array().unwrap().iter().flat_map(|g| g["pages"].as_array().unwrap()).collect();
    assert!(pages.iter().any(|p| p["name"] == "体检" && p["private"] == true), "the person sees it: {view}");
}

/// The person's own edits: a new page, a change, history, undo of the latest while nothing
/// changed it since, removal.
#[tokio::test]
async fn the_person_edits_pages_and_undoes_changes() {
    let (app, _d) = ready("wiki-person");
    app.save_wiki_page(&json!({ "name": "跑步", "kind": "topic" })).unwrap();
    assert_eq!(app.wiki().read("跑步").unwrap().unwrap().parsed.kind, PageKind::Topic);
    assert!(app.save_wiki_page(&json!({ "name": "a/b", "kind": "topic" })).is_err());
    let text = app.wiki().read("跑步").unwrap().unwrap().text + "\n## 计划\n- 每周三次\n";
    app.save_wiki_page(&json!({ "name": "跑步", "text": text })).unwrap();
    let view = app.wiki_page_view("跑步", Lang::Zh).unwrap();
    let history = view["history"].as_array().unwrap();
    assert_eq!(history.len(), 2, "{view}");
    assert!(history[0]["canUndo"] == true && history[1]["canUndo"] == false, "{view}");
    assert_eq!(history[0]["who"], "你");
    let first = history[0]["commit"].as_str().unwrap().to_string();
    app.restore_wiki_page(&json!({ "name": "跑步", "commit": first })).unwrap();
    assert!(app.wiki().read("跑步").unwrap().unwrap().parsed.items.is_empty(), "put back");
    assert!(
        app.restore_wiki_page(&json!({ "name": "跑步", "commit": first })).is_err(),
        "a change made before a later one is not undone over it"
    );
    app.delete_wiki_page("跑步").unwrap();
    assert!(app.wiki().names().is_empty());
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert_eq!(view["context"]["wiki"], "还没有");
}

/// Before the wiki is made, the first look over what came in comes at once and goes a month back.
#[tokio::test]
async fn the_first_look_goes_a_month_back() {
    let (app, d) = ready("wiki-first");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    let old = std::fs::File::create(f.join("old.md")).unwrap();
    old.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 24 * 3600)).unwrap();
    app.add_assistant_source(&json!({ "kind": "folder", "path": f })).unwrap();
    app.save_assistant_settings(&json!({ "briefAt": "" })).unwrap();
    app.assistant_tick().await.unwrap();
    let start = app.cfg.layout.assistant_tmp().join("start.json");
    let prompt: Value = serde_json::from_str(&std::fs::read_to_string(&start).unwrap()).unwrap();
    assert!(prompt["prompt"].as_str().unwrap().contains("「我」"), "{prompt}");
}
