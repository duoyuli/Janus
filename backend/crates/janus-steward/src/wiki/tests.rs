//! The wiki: pages read and changed line by line, the steward's changes checked (sources it
//! read, quotes found, the person's words left to them), the person's edits in the app and in
//! their own editor, history and undo, private pages, and what a judgment is shown.

use super::about_you;
use super::page::{self, Lines, PageKind};
use super::store::Author;
use crate::SourceKind;
use crate::Steward;
use crate::agent::work::{Job, Task, Wake};
use crate::store::StewardDb;
use crate::store::activity::{ActivityData, ActivityKind, WikiLog};
use crate::store::wiki::WikiDb;
use crate::testkit::typed;
use crate::tests::ready;
use janus_base::lang::Lang;
use serde_json::{Value, json};
use std::sync::Arc;

const PAGE: &str = "---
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
    assert_eq!(p.aliases, ["老张", "Zhang San"]);
    assert!(!p.private);
    assert_eq!(p.summary_text, "产品负责人，管设计评审。");
    assert_eq!(p.items.len(), 3);
    assert_eq!((p.items[0].id.as_str(), p.items[0].text.as_str()), ("i1", "负责 Janus 的设计评审"));
    assert_eq!(p.items[0].refs, ["e1"]);
    assert_eq!(p.items[2].section, "关系");
    assert_eq!(p.footnote("e1"), Some("「下周的设计评审还是张三来主持」——Janus 对话 · 2026-12-03"));
    assert_eq!(p.free.len(), 1, "the person's own line is kept apart");
    assert_eq!(p.next_id(), 4);
    let block = page::parse("---\nprivate: true\naliases:\n  - 小周\n---\n# 我\n");
    assert!(block.private && block.aliases == ["小周"]);
    // The kind is the folder, in either language; the person's own page is at the top.
    for (name, kind) in [
        ("人/张三", PageKind::Person),
        ("Projects/Janus", PageKind::Project),
        ("组织/Rust 社区", PageKind::Org),
        ("日记/2026-12-05", PageKind::Journal),
        ("我", PageKind::Me),
        ("Me", PageKind::Me),
        ("随笔", PageKind::Other),
        ("旅行/京都", PageKind::Other),
    ] {
        assert_eq!(page::kind_of(name), kind, "{name}");
    }
}

#[test]
fn a_change_leaves_every_other_line_as_it_was() {
    let mut lines = Lines::of(PAGE);
    lines.add_item(PageKind::Other, "工作", page::render_item("i4", "负责发布", &["e9".into()]));
    lines.add_item(PageKind::Other, "偏好", page::render_item("i5", "喜欢早上开会", &[]));
    lines.replace_item("i2", page::render_item("i2", "周会改到周三", &[]));
    lines.add_note("e9", "「他负责发布」——笔记 · 2026-12-04");
    let text = lines.text();
    let p = page::parse(&text);
    assert_eq!(p.item("i4").unwrap().section, "工作");
    assert_eq!(p.item("i5").unwrap().section, "偏好", "a new section");
    assert_eq!(p.item("i2").unwrap().text, "周会改到周三");
    assert!(p.footnote("e9").is_some() && p.footnote("e1").is_some());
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
    let mut lines = Lines::of("# 跑步\n");
    lines.set_summary("每周三次");
    assert_eq!(page::parse(&lines.text()).summary_text, "每周三次");

    // What the person wrote in their editor becomes items.
    let mut lines = Lines::of("# 我\n\n## 偏好\n- 不喝咖啡\n- 早睡 ^i7\n");
    let next = page::parse(&lines.text()).next_id();
    assert!(lines.number_bullets(next));
    let p = page::parse(&lines.text());
    assert_eq!(p.item("i8").unwrap().text, "不喝咖啡");
    assert!(!lines.number_bullets(p.next_id()), "once");

    // A line copied with its id is the person's own new item, not hidden behind the first.
    let mut lines = Lines::of("# 我\n\n## 偏好\n- 早睡 ^i7\n- 早睡，十一点前 ^i7\n");
    let p = page::parse(&lines.text());
    assert_eq!(p.items.len(), 1);
    assert_eq!(p.free.len(), 1, "the copy shows as the person's text");
    assert!(lines.number_bullets(12), "ids past every one the page had");
    let p = page::parse(&lines.text());
    assert_eq!(p.item("i7").unwrap().text, "早睡");
    assert_eq!(p.item("i12").unwrap().text, "早睡，十一点前");
}

/// A kind's sections come in its order; the timeline takes the newest first; links are read out
/// of the words.
#[test]
fn sections_keep_their_kind_s_order() {
    let mut lines = Lines::of("# 张三\n\n## 往来\n- 2026-12-01 第一次见 ^i1\n");
    lines.add_item(PageKind::Person, "是谁", page::render_item("i2", "设计师", &[]));
    lines.add_item(PageKind::Person, "往来", page::render_item("i3", "2026-12-04 评审", &[]));
    lines.add_item(PageKind::Person, "怎么打交道", page::render_item("i4", "先发文字", &[]));
    let p = page::parse(&lines.text());
    let heads: Vec<&str> = p.sections.iter().map(|(h, _)| h.as_str()).collect();
    assert_eq!(heads, ["是谁", "怎么打交道", "往来"], "{}", lines.text());
    let timeline: Vec<&str> = p.items.iter().filter(|it| it.section == "往来").map(|it| it.id.as_str()).collect();
    assert_eq!(timeline, ["i3", "i1"], "newest first");
    assert!(lines.move_item(PageKind::Person, "i4", "是谁"));
    assert_eq!(page::parse(&lines.text()).item("i4").unwrap().section, "是谁");
    assert!(PageKind::Person.rank("Timeline").is_some() && PageKind::Person.timeline("Timeline"));
    assert!(PageKind::Topic.rank("往来").is_none() && PageKind::Other.rank("随便").is_none());

    assert_eq!(page::links("和 [[张三]] 聊 [[Janus#^i2|发布]]，见 [[]]"), ["张三", "Janus"]);
    let parts = page::parts("和 [[张三|老张]] 聊");
    assert_eq!(parts, [("和 ".into(), None), ("老张".into(), Some("张三".into())), (" 聊".into(), None)]);
    assert!(page::dated("2026-12-05 见面") && page::dated("2026-09 至 2026-10 来往") && !page::dated("上周见面"));
}

#[test]
fn names_are_checked_and_compared_loosely() {
    assert!(page::valid_name("张三") && page::valid_name("Janus 项目"));
    for bad in [
        "",
        " 张三",
        "a/b",
        "..",
        ".hidden",
        "a#b",
        "a^b",
        "a[b]",
        "a:b",
        "index",
        "LOG",
        "con",
        "Aux.v2",
        &"长".repeat(61),
    ] {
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
async fn with_items(name: &str, files: &[(&str, &str)]) -> (Arc<Steward>, std::path::PathBuf) {
    let (app, d) = ready(name);
    let f = d.join("notes");
    std::fs::create_dir_all(&f).unwrap();
    for (n, t) in files {
        std::fs::write(f.join(n), t).unwrap();
    }
    app.add_steward_source(typed(json!({ "kind": "folder", "path": f }))).unwrap();
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    (app, d)
}

fn item_id(app: &Steward, word: &str) -> String {
    app.k.db.find_items(word, None, 1).unwrap()[0].id.clone()
}

/// Call tool `name` in `w`, as a wake doing `job`.
async fn tool(app: &Arc<Steward>, w: &mut Wake, job: Job, name: &str, args: Value) -> (String, bool) {
    if w.job() != job {
        w.task = Task::of(job);
    }
    app.steward_tool(w, name, &args, Lang::Zh).await
}

fn wiki_log(app: &Steward) -> Vec<crate::store::activity::Activity> {
    app.k.db.activity(100).unwrap().into_iter().filter(|e| e.kind() == ActivityKind::Wiki).collect()
}

/// The change of the wiki a row of `wiki_log` records.
fn change(e: &crate::store::activity::Activity) -> &WikiLog {
    match &e.data {
        ActivityData::Wiki(w) => w,
        other => panic!("not a change of the wiki: {other:?}"),
    }
}

/// What a wake read is its own: once it fails half way, the next wake has read nothing and cannot
/// cite what the failed one read.
#[tokio::test]
async fn a_failed_wake_leaves_nothing_to_the_next() {
    let (app, _d) = with_items("wiki-wake-ends", &[("a.md", "下周的设计评审还是张三来主持。")]).await;
    let item = item_id(&app, "张三");
    let read = format!("call read_item {{\"id\":\"{item}\"}}\nfail 模型不可用");
    crate::testkit::answered(&app, typed(json!({ "text": read }))).await.unwrap_err();
    let cite = format!(
        r#"call edit_page {{"page":"张三","kind":"person","add":[{{"section":"是谁","text":"主持设计评审","refs":[{{"item":"{item}","quote":"张三来主持"}}]}}]}}"#
    );
    crate::testkit::answered(&app, typed(json!({ "text": cite }))).await.unwrap();
    let reply = app.k.db.messages(0).unwrap().last().unwrap().text.clone();
    assert!(reply.contains("这次没有读到"), "{reply}");
    assert!(!app.wiki().dir.join("人/张三.md").exists(), "nothing written");
}

/// While looking over what came in, what it writes rests on items it read in this wake, each
/// with words found in the item; the page gets a footnote and the words are kept as cited.
#[tokio::test]
async fn what_it_writes_rests_on_what_it_read() {
    let (app, _d) = with_items("wiki-refs", &[("a.md", "下周的设计评审还是张三来主持，地点在三楼。")]).await;
    let item = item_id(&app, "张三");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    let add = |quote: &str| {
        json!({ "page": "张三", "kind": "person", "summary": "管设计评审",
                "add": [{ "section": "和你的关系", "text": "主持设计评审", "refs": [{ "item": item, "quote": quote }] }] })
    };
    // Not read in this wake: refused.
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", add("张三来主持")).await;
    assert!(error && text.contains("没有读到"), "{text}");
    // Nothing to rest on: refused.
    tool(&app, &mut w, Job::Organize, "search_items", json!({ "words": "张三" })).await;
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "kind": "person", "add": [{ "section": "和你的关系", "text": "主持设计评审" }] }),
    )
    .await;
    assert!(error && text.contains("依据"), "{text}");
    // A quote that is not in the item: refused.
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", add("张三不主持")).await;
    assert!(error && text.contains("逐字"), "{text}");
    assert!(app.wiki().names().is_empty(), "nothing written while refused");

    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", add("张三来主持")).await;
    assert!(!error, "{text}");
    assert_eq!(app.wiki().names(), ["人/张三"], "a person's page goes in their folder");
    let p = app.wiki().read("人/张三").unwrap().unwrap();
    assert!(!p.text.contains("kind:"), "the folder says its kind: {}", p.text);
    let it = &p.parsed.items[0];
    assert_eq!((it.id.as_str(), it.text.as_str()), ("i1", "主持设计评审"));
    let cite = app.k.db.citation(&it.refs[0]).unwrap().unwrap();
    assert!(cite.quote == "张三来主持" && cite.body.contains("三楼") && cite.source == "notes", "{cite:?}");
    assert!(p.parsed.footnote(&it.refs[0]).unwrap().starts_with("「张三来主持」——notes · "), "{}", p.text);
    // One commit by the steward, logged and undone by putting the page back.
    let log = wiki_log(&app);
    assert_eq!(log.len(), 1);
    assert_eq!(change(&log[0]).author, Author::Steward);
    assert_eq!(app.wiki().history("人/张三", 5)[0].author, Some(Author::Steward));
    assert_eq!(change(&log[0]).page, "人/张三");
    let index = std::fs::read_to_string(app.wiki().dir.join("index.md")).unwrap();
    assert!(index.contains("## 人\n\n- [[张三]]：管设计评审"), "the index goes with the change: {index}");
    // A second page under the same name or another name of it is refused.
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": item })).await;
    let again = json!({ "page": "老张", "kind": "person", "aliases": ["张三"],
                        "add": [{ "section": "是谁", "text": "x", "refs": [{ "item": item, "quote": "三楼" }] }] });
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", again).await;
    assert!(error && text.contains("已经有「张三」"), "{text}");
    let secret = json!({ "page": "张三", "add": [{ "section": "是谁", "text": "key sk-abcdefghijklmnopqrstuvwxyz0123456789", "refs": [{ "item": item, "quote": "三楼" }] }] });
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", secret).await;
    assert!(error && text.contains("密钥"), "{text}");

    // Changed since (here in the person's editor, not committed yet): no undo is offered.
    let file = app.wiki().dir.join("人/张三.md");
    let was = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{was}- 我加的\n")).unwrap();
    let undo = |app: &Steward| {
        let view = app.steward_view(Lang::Zh, None).unwrap();
        view["activity"][0]["rows"].as_array().unwrap().iter().find(|e| e["id"] == log[0].id.as_str()).unwrap()["action"]
            .clone()
    };
    assert!(undo(&app).is_null());
    assert!(app.undo_steward(&log[0].id).await.unwrap_err().to_string().contains("之后又改过"));
    std::fs::write(&file, was).unwrap();
    assert_eq!(undo(&app), "undo");
    app.undo_steward(&log[0].id).await.unwrap();
    assert!(app.wiki().read("人/张三").unwrap().is_none(), "the page it made is gone again");
}

/// What the person wrote, in the app or told in the conversation, the steward does not change:
/// its rewrite becomes a suggestion they adopt or not.
#[tokio::test]
async fn what_the_person_wrote_is_theirs() {
    let (app, _d) = with_items("wiki-owner", &[("a.md", "张三下个月起不再管设计评审，改管发布。")]).await;
    let made = app
        .save_wiki_page(typed(
            json!({ "name": "张三", "kind": "person", "text": "# 张三\n\n## 和你的关系\n- 管设计评审\n" }),
        ))
        .unwrap();
    assert_eq!(made["name"], "人/张三");
    let p = app.wiki().read("人/张三").unwrap().unwrap();
    assert_eq!(p.parsed.items[0].id, "i1", "the person's bullet got an id");
    let view = app.wiki_page_view("张三", Lang::Zh).unwrap();
    assert_eq!(view["sections"][0]["items"][0]["mine"], true, "{view}");

    let item = item_id(&app, "张三");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": item })).await;
    let (text, _) = tool(&app, &mut w, Job::Organize, "read_page", json!({ "page": "张三" })).await;
    assert!(text.contains("用户自己写的条目") && text.contains("^i1"), "{text}");
    let rewrite = |why: &str| {
        json!({ "page": "张三", "update": [{ "id": "i1", "text": "管发布", "why": why,
                "refs": [{ "item": item, "quote": "改管发布" }] }] })
    };
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", rewrite("")).await;
    assert!(error && text.contains("why"), "a change to theirs says why: {text}");
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", rewrite("下个月起改管发布")).await;
    assert!(!error && text.contains("建议"), "{text}");
    assert_eq!(app.wiki().read("人/张三").unwrap().unwrap().parsed.items[0].text, "管设计评审", "their words stay");
    let open = app.k.db.open_suggestions().unwrap();
    assert_eq!((open.len(), open[0].was.as_str(), open[0].text.as_str()), (1, "管设计评审", "管发布"));
    let (text, _) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "retract": [{ "id": "i1", "why": "过时" }] }),
    )
    .await;
    assert!(text.contains("建议"), "{text}");
    assert_eq!(app.k.db.open_suggestions().unwrap().len(), 1, "a newer one on the same item replaces it");
    app.dismiss_suggestion(&app.k.db.open_suggestions().unwrap()[0].id).unwrap();

    // Adopted, the change is made as theirs.
    tool(&app, &mut w, Job::Organize, "edit_page", rewrite("下个月起改管发布")).await;
    let g = app.k.db.open_suggestions().unwrap()[0].clone();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["wiki"]["suggestions"][0]["id"], g.id.as_str(), "{}", view["wiki"]);
    assert_eq!(g.page, "人/张三", "a suggestion names the page by its path");
    app.adopt_suggestion(&g.id).unwrap();
    let p = app.wiki().read("人/张三").unwrap().unwrap();
    assert_eq!(p.parsed.items[0].text, "管发布");
    assert!(p.parsed.footnote(&p.parsed.items[0].refs[0]).is_some(), "with its source");
    assert_eq!(app.wiki().history("人/张三", 1)[0].author, Some(Author::Person));
    assert!(app.adopt_suggestion(&g.id).is_err(), "once");

    // The same change the person turned down is not suggested again.
    let (text, _) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "retract": [{ "id": "i1", "why": "过时" }] }),
    )
    .await;
    assert!(text.contains("建议"), "{text}");
    let g = app.k.db.open_suggestions().unwrap()[0].clone();
    app.dismiss_suggestion(&g.id).unwrap();
    let (text, _) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "retract": [{ "id": "i1", "why": "过时了" }] }),
    )
    .await;
    assert!(text.contains("不要过"), "{text}");
    assert!(app.k.db.open_suggestions().unwrap().is_empty(), "turned down once is enough");

    // Answering the person, what they wrote themselves is still theirs: a suggestion.
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "张三", "update": [{ "id": "i1", "text": "管发布和上线", "why": "用户刚说的" }] }),
    )
    .await;
    assert!(!error && text.contains("建议"), "{text}");
    assert_eq!(app.wiki().read("人/张三").unwrap().unwrap().parsed.items[0].text, "管发布");
    let (text, error) =
        tool(&app, &mut w, Job::Reply, "edit_page", json!({ "page": "张三", "retract": [{ "id": "i1", "why": "x" }] }))
            .await;
    assert!(!error && text.contains("建议"), "nor take it back: {text}");

    // What it writes down of what the person told it is theirs too.
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "张三", "add": [{ "section": "往来", "text": "2026-12-04 说下周一起吃饭" }] }),
    )
    .await;
    assert!(!error, "{text}");
    assert_eq!(app.wiki().history("人/张三", 1)[0].author, Some(Author::Relayed));
    let p = app.wiki().read("人/张三").unwrap().unwrap();
    let said = p.parsed.items.iter().find(|it| it.text.contains("吃饭")).unwrap().id.clone();
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "张三", "update": [{ "id": said, "text": "2026-12-04 说下周二一起吃饭" }] }),
    )
    .await;
    assert!(!error && !text.contains("建议"), "answering, it corrects what it wrote down of them: {text}");
    let (text, _) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "retract": [{ "id": said, "why": "x" }] }),
    )
    .await;
    assert!(text.contains("建议"), "looking over what came in, it cannot take it back: {text}");

    // Answering with what it found in items (cited), it writes as itself.
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "张三", "add": [{ "section": "往来", "text": "2026-12-03 改管发布",
                "refs": [{ "item": item, "quote": "改管发布" }] }] }),
    )
    .await;
    assert!(!error, "{text}");
    assert_eq!(app.wiki().history("人/张三", 1)[0].author, Some(Author::Steward));
}

/// When git cannot tell what the person changed, the steward does not take it for nothing
/// changed: it writes no page and commits nothing.
#[tokio::test]
async fn a_wiki_git_cannot_read_is_not_taken_for_one_unchanged() {
    let (app, _d) = ready("wiki-unreadable");
    let mut w = Wake::new(Task::Reply, None, None);
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    let file = store.dir.join("我.md");
    std::fs::write(&file, "# 我\n\n## 偏好\n- 不喝咖啡\n").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 60);
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    std::fs::write(store.dir.join(".git/index"), "not an index").unwrap();
    assert!(store.pending().is_err());
    assert!(app.sync_wiki().is_err());
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "我", "add": [{ "section": "偏好", "text": "早睡" }] }),
    )
    .await;
    assert!(error, "{text}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# 我\n\n## 偏好\n- 不喝咖啡\n");
}

/// A page changed in the person's own editor is committed as theirs once they leave it; while
/// they are at it, the steward leaves it alone.
#[tokio::test]
async fn edits_in_another_editor_become_the_person_s() {
    let (app, _d) = ready("wiki-editor");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    let file = store.dir.join("我.md");
    std::fs::write(&file, "# 我\n\n## 偏好\n- 不喝咖啡\n").unwrap();
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "我", "add": [{ "section": "偏好", "text": "早睡" }] }),
    )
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
    assert!(store.pending().unwrap().is_empty());
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "我", "add": [{ "section": "偏好", "text": "早睡" }] }),
    )
    .await;
    assert!(!error, "{text}");

    // Removed in the editor: committed as theirs too.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(app.sync_wiki().unwrap(), 1);
    assert!(store.names().is_empty());
    let row = &app.steward_view(Lang::Zh, None).unwrap()["activity"][0]["rows"][0];
    assert!(row["line"].as_str().unwrap().contains("你删了这一页"), "{row}");
}

/// A phrase finds the wiki in other words than its own: a Chinese phrase by its pairs of
/// characters, without spaces between words; a page whose name holds the words comes before an
/// item that only mentions them.
#[tokio::test]
async fn the_wiki_is_searched_by_the_terms_of_a_phrase() {
    let (app, _d) = ready("wiki-search");
    let mut w = Wake::new(Task::Reply, None, None);
    app.save_wiki_page(typed(
        json!({ "name": "李四", "kind": "person", "text": "# 李四\n\n## 备注\n- 喜欢燕麦拿铁，不加糖\n" }),
    ))
    .unwrap();
    app.save_wiki_page(typed(json!({ "name": "设计评审", "kind": "topic", "text": "# 设计评审\n\n每周四下午。\n\n## 备注\n- 李四主持设计评审\n" })))
        .unwrap();
    let (text, _) = tool(&app, &mut w, Job::Reply, "wiki_search", json!({ "words": "拿铁咖啡" })).await;
    assert!(text.contains("燕麦拿铁") && !text.contains("设计评审"), "{text}");
    let (text, _) = tool(&app, &mut w, Job::Reply, "wiki_search", json!({ "words": "设计评审在什么时候" })).await;
    let page = text.find("[[设计评审]]").or_else(|| text.find("设计评审")).unwrap();
    assert!(page < text.find("李四主持").unwrap(), "{text}");
    let (text, _) = tool(&app, &mut w, Job::Reply, "wiki_search", json!({ "words": "血压" })).await;
    assert!(text.contains("没有找到"), "{text}");
}

/// A page the person marks private is never read, searched or changed.
#[tokio::test]
async fn a_private_page_is_the_person_s_alone() {
    let (app, _d) = ready("wiki-private");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    app.save_wiki_page(typed(
        json!({ "name": "体检", "text": "---\nprivate: true\n---\n# 体检\n\n## 结果\n- 血压偏高\n" }),
    ))
    .unwrap();
    app.save_wiki_page(typed(json!({ "name": "张三", "kind": "person", "text": "# 张三\n\n设计评审的负责人。\n" })))
        .unwrap();
    let (text, _) = tool(&app, &mut w, Job::Reply, "wiki_pages", json!({})).await;
    assert!(text.contains("张三") && !text.contains("体检"), "{text}");
    let (text, _) = tool(&app, &mut w, Job::Reply, "wiki_search", json!({ "words": "血压" })).await;
    assert!(!text.contains("血压"), "{text}");
    let (text, error) = tool(&app, &mut w, Job::Reply, "read_page", json!({ "page": "体检" })).await;
    assert!(error && text.contains("私有"), "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "体检", "add": [{ "section": "结果", "text": "x" }] }),
    )
    .await;
    assert!(error && text.contains("私有"), "{text}");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let pages: Vec<&Value> =
        view["wiki"]["groups"].as_array().unwrap().iter().flat_map(|g| g["top"].as_array().unwrap()).collect();
    assert!(pages.iter().any(|p| p["name"] == "体检" && p["private"] == true), "the person sees it: {view}");
    let index = std::fs::read_to_string(app.wiki().dir.join("index.md")).unwrap();
    assert!(index.contains("[[体检]]\n") && !index.contains("血压"), "the index names it, no more: {index}");
}

/// The person's own edits: a new page, a change, history, undo of the latest while nothing
/// changed it since, removal.
#[tokio::test]
async fn the_person_edits_pages_and_undoes_changes() {
    let (app, _d) = ready("wiki-person");
    app.save_wiki_page(typed(json!({ "name": "跑步", "kind": "topic" }))).unwrap();
    assert_eq!(app.wiki().read("主题/跑步").unwrap().unwrap().kind, PageKind::Topic);
    assert!(app.save_wiki_page(typed(json!({ "name": "a/b", "kind": "topic" }))).is_err());
    assert!(app.save_wiki_page(typed(json!({ "name": "跑步", "kind": "person" }))).is_err(), "one page a name");
    let base = app.wiki().read("主题/跑步").unwrap().unwrap().text;
    let text = base.clone() + "\n## 概述\n- 每周三次\n";
    let stale = app.save_wiki_page(typed(json!({ "name": "主题/跑步", "text": text, "base": "# 跑步\n\n旧的\n" })));
    assert!(stale.unwrap_err().to_string().contains("又改过了"), "not written over what changed meanwhile");
    app.save_wiki_page(typed(json!({ "name": "主题/跑步", "text": text, "base": base }))).unwrap();
    let view = app.wiki_page_view("跑步", Lang::Zh).unwrap();
    assert_eq!(view["name"], "主题/跑步", "a page opens by its title too");
    let history = view["history"].as_array().unwrap();
    assert_eq!(history.len(), 2, "{view}");
    assert!(history[0]["canUndo"] == true && history[1]["canUndo"] == false, "{view}");
    assert_eq!(history[0]["who"], "你");
    let first = history[0]["commit"].as_str().unwrap().to_string();
    app.restore_wiki_page(typed(json!({ "name": "主题/跑步", "commit": first }))).unwrap();
    assert!(app.wiki().read("主题/跑步").unwrap().unwrap().parsed.items.is_empty(), "put back");
    assert!(
        app.restore_wiki_page(typed(json!({ "name": "主题/跑步", "commit": first }))).is_err(),
        "a change made before a later one is not undone over it"
    );
    app.delete_wiki_page("主题/跑步").unwrap();
    assert!(app.wiki().names().is_empty());
}

/// Before the wiki is made, the first look over what came in comes at once and goes a month back.
#[tokio::test]
async fn the_first_look_goes_a_month_back() {
    let (app, d) = ready("wiki-first");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    let old = std::fs::File::create(f.join("old.md")).unwrap();
    old.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 24 * 3600)).unwrap();
    app.add_steward_source(typed(json!({ "kind": "folder", "path": f }))).unwrap();
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    app.steward_tick_done().await.unwrap();
    let start = app.k.cfg.layout.steward_tmp().join("start.json");
    let prompt: Value = serde_json::from_str(&std::fs::read_to_string(&start).unwrap()).unwrap();
    assert!(prompt["prompt"].as_str().unwrap().contains("「我」"), "{prompt}");
}

/// What the steward writes keeps the wiki's shape: items in their kind's sections, links to pages
/// there are, a journal page named by its date, the timeline dated and full at 20 until the
/// oldest are merged (their sources kept), its own items moved where they belong, the person's
/// not.
#[tokio::test]
async fn the_steward_keeps_the_wiki_s_shape() {
    let (app, _d) = with_items("wiki-shape", &[("a.md", "和张三在三楼过了 Janus 的设计评审，定下周五发布。")]).await;
    let item = item_id(&app, "张三");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": item })).await;
    let r = |quote: &str| json!([{ "item": item, "quote": quote }]);

    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "kind": "person", "add": [{ "section": "工作", "text": "设计", "refs": r("张三") }] }),
    )
    .await;
    assert!(error && text.contains("是谁、和你的关系、怎么打交道、关心什么、往来"), "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "kind": "person",
        "add": [{ "section": "和你的关系", "text": "一起做 [[Janus]]", "refs": r("张三") }] }),
    )
    .await;
    assert!(error && text.contains("[[Janus]] 这一页不存在"), "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "Janus", "kind": "project",
        "add": [{ "section": "定下的事", "text": "周五发布", "refs": r("定下周五发布") }] }),
    )
    .await;
    assert!(!error, "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "kind": "person",
        "add": [{ "section": "和你的关系", "text": "一起做 [[Janus]] 的设计评审", "refs": r("设计评审") },
                { "section": "往来", "text": "上周评审", "refs": r("三楼") }] }),
    )
    .await;
    assert!(error && text.contains("以日期开头"), "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "kind": "person",
        "add": [{ "section": "和你的关系", "text": "一起做 [[Janus]] 的设计评审", "refs": r("设计评审") },
                { "section": "往来", "text": "2026-12-04 在三楼过了评审", "refs": r("三楼") }] }),
    )
    .await;
    assert!(!error, "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "12月5日", "kind": "journal",
        "add": [{ "section": "发生了什么", "text": "评审", "refs": r("三楼") }] }),
    )
    .await;
    assert!(error && text.contains("YYYY-MM-DD"), "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "2026-12-04", "kind": "journal",
        "add": [{ "section": "和谁有往来", "text": "[[张三]]：过了 [[Janus]] 的评审", "refs": r("三楼") }] }),
    )
    .await;
    assert!(!error, "{text}");
    assert_eq!(app.wiki().names(), ["人/张三", "日记/2026-12-04", "项目/Janus"]);

    // Linked from the journal and the person, Janus shows who mentions it, and its links open.
    let view = app.wiki_page_view("Janus", Lang::Zh).unwrap();
    let back: Vec<&str> = view["backlinks"].as_array().unwrap().iter().map(|b| b["title"].as_str().unwrap()).collect();
    assert_eq!(back, ["张三", "2026-12-04"], "{view}");
    let view = app.wiki_page_view("张三", Lang::Zh).unwrap();
    let rel = &view["sections"][0]["items"][0];
    assert_eq!(rel["parts"][1], json!({ "text": "Janus", "page": "项目/Janus" }), "{rel}");
    assert_eq!(rel["refs"][0]["n"], 1, "sources are numbered, not named by their ids: {rel}");
    assert!(view["meta"].as_str().unwrap().starts_with("管家改过 · "), "{view}");

    // The timeline: 20 at most; the oldest merged into one, with their sources.
    let dates: Vec<Value> = (1..=19)
        .map(|d| json!({ "section": "往来", "text": format!("2026-11-{d:02} 来往"), "refs": r("三楼") }))
        .collect();
    let (text, error) = tool(&app, &mut w, Job::Organize, "edit_page", json!({ "page": "张三", "add": dates })).await;
    assert!(!error, "{text}");
    let p = app.wiki().read("人/张三").unwrap().unwrap();
    let timeline: Vec<&str> =
        p.parsed.items.iter().filter(|it| it.section == "往来").map(|it| it.text.as_str()).collect();
    // Newest first by date, whatever order they came in.
    assert_eq!(
        (timeline.len(), timeline[0], timeline[1]),
        (20, "2026-12-04 在三楼过了评审", "2026-11-19 来往"),
        "{timeline:?}"
    );
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "add": [{ "section": "往来", "text": "2026-12-05 又见", "refs": r("三楼") }] }),
    )
    .await;
    assert!(error && text.contains("merge"), "{text}");
    let old: Vec<String> =
        p.parsed.items.iter().filter(|it| it.text.starts_with("2026-11-1")).map(|it| it.id.clone()).collect();
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "merge": [{ "ids": old, "text": "2026-11-10 至 2026-11-19 常来往" }],
        "add": [{ "section": "往来", "text": "2026-12-05 又见", "refs": r("三楼") }] }),
    )
    .await;
    assert!(!error && text.contains("合成一条"), "{text}");
    let p = app.wiki().read("人/张三").unwrap().unwrap();
    let merged = p.parsed.items.iter().find(|it| it.text.starts_with("2026-11-10 至")).unwrap();
    assert_eq!(merged.refs.len(), 10, "every source of the ones merged");
    assert_eq!(p.parsed.items.iter().filter(|it| it.section == "往来").count(), 12);

    // Its own item out of place is moved; the person's is not.
    let text = p.text.replace("## 往来", "## 工作\n- 管评审 ^i90\n\n## 往来");
    app.save_wiki_page(typed(json!({ "name": "人/张三", "text": text, "base": p.text }))).unwrap();
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三", "move": [{ "id": "i90", "section": "是谁" }] }),
    )
    .await;
    assert!(error && text.contains("用户写的"), "{text}");
    assert!(app.wiki_lint(Lang::Zh).is_empty(), "nothing of its own astray, every page linked");
}

/// A page the steward changed is marked for the person until they open it; what the first look
/// writes is not. A look's changes and the pages it let be go in `log.md`.
#[tokio::test]
async fn pages_it_changed_are_new_until_opened() {
    let (app, _d) = with_items("wiki-seen", &[("a.md", "张三负责 Janus 的设计评审。")]).await;
    let item = item_id(&app, "张三");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": item })).await;
    let add = |page: &str, kind: &str| {
        json!({ "page": page, "kind": kind, "add": [{ "section": "是谁", "text": "设计评审的负责人",
                "refs": [{ "item": item, "quote": "设计评审" }] }] })
    };
    let unseen = |app: &Steward| -> Vec<String> {
        let view = app.steward_view(Lang::Zh, None).unwrap();
        view["wiki"]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["top"].as_array().unwrap())
            .filter(|p| p["unseen"] == true)
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect()
    };
    w.task = Task::Organize { first_look: true };
    *app.state.doing.lock().unwrap() = crate::agent::work::Doing { front: None, back: Some(Job::Organize) };
    tool(&app, &mut w, Job::Organize, "edit_page", add("张三", "person")).await;
    tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": ["李四"], "why": "只出现过一次" })).await;
    assert!(unseen(&app).is_empty(), "the first look lights up nothing");
    w.task = Task::Organize { first_look: false };
    tool(&app, &mut w, Job::Organize, "edit_page", add("王五", "person")).await;
    assert_eq!(unseen(&app), ["人/王五"]);
    let lines = w.wiki_log(Lang::Zh);
    assert_eq!(lines, ["「张三」：新增 1 条", "「王五」：新增 1 条", "没建「李四」：只出现过一次"]);
    *app.state.doing.lock().unwrap() = crate::agent::work::Doing::default();
    app.wiki().append_log("2026-12-05 06:00", &lines).unwrap();
    let log = std::fs::read_to_string(app.wiki().dir.join("log.md")).unwrap();
    assert!(
        log.contains(
            "## 2026-12-05 06:00\n\n- 「张三」：新增 1 条\n- 「王五」：新增 1 条\n- 没建「李四」：只出现过一次\n"
        ),
        "{log}"
    );
    assert!(app.wiki().pending().unwrap().is_empty() && !app.wiki().names().contains(&"log".to_string()));

    app.wiki_page_view("人/王五", Lang::Zh).unwrap();
    assert!(unseen(&app).is_empty(), "opened, seen");
}

/// Each kind says how many of its pages are new to the person, the ones past the first few counted
/// too, and nothing once they are all seen.
#[tokio::test]
async fn a_kind_says_how_many_of_its_pages_are_new() {
    let (app, _d) = ready("wiki-fresh");
    for n in 1..=7 {
        app.save_wiki_page(typed(json!({ "name": format!("主题 {n}"), "kind": "topic" }))).unwrap();
    }
    app.save_wiki_page(typed(json!({ "name": "张三", "kind": "person" }))).unwrap();
    let groups = |l: Lang| app.steward_view(l, None).unwrap()["wiki"]["groups"].as_array().unwrap().clone();
    assert!(groups(Lang::Zh).iter().all(|g| g["fresh"].is_null()), "the person's own pages are not new to them");
    for n in 1..=7 {
        app.k.db.wiki_changed(&format!("主题/主题 {n}"), 1).unwrap();
    }
    let fresh = |l: Lang| -> Vec<(Value, Value, usize)> {
        groups(l).iter().map(|g| (g["kind"].clone(), g["fresh"].clone(), g["top"].as_array().unwrap().len())).collect()
    };
    assert_eq!(fresh(Lang::Zh), [(json!("person"), Value::Null, 1), (json!("topic"), json!("7 新"), 5)]);
    assert_eq!(fresh(Lang::En)[1].1, "7 new");
    app.wiki_page_view("主题/主题 1", Lang::Zh).unwrap();
    assert_eq!(fresh(Lang::Zh)[1].1, "6 新", "opened, seen");
}

/// Pages let be for one reason share one line of `log.md`, however many calls name them and
/// however often: a class of senders costs a line, not a line each; past eight names the line
/// counts the rest. A call naming none, or no reason, is refused.
#[tokio::test]
async fn pages_let_be_for_one_reason_share_a_line() {
    let (app, _d) = ready("wiki-skipped");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    let mass = "群发和自动发来的消息";
    tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": ["95588", "招商银行信用卡"], "why": mass })).await;
    tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": ["李四"], "why": "只在群里被别人提到" })).await;
    tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": ["GitHub Actions", "95588"], "why": mass })).await;
    assert_eq!(
        w.wiki_log(Lang::Zh),
        ["没建「95588」「招商银行信用卡」「GitHub Actions」：群发和自动发来的消息", "没建「李四」：只在群里被别人提到"]
    );
    let many: Vec<String> = (1..=11).map(|n| format!("服务号{n}")).collect();
    tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": many, "why": "服务号" })).await;
    assert_eq!(
        w.wiki_log(Lang::Zh)[2],
        "没建「服务号1」「服务号2」「服务号3」「服务号4」「服务号5」「服务号6」「服务号7」「服务号8」等 11 个：服务号"
    );
    assert_eq!(
        w.wiki_log(Lang::En)[2],
        "Let 服务号1, 服务号2, 服务号3, 服务号4, 服务号5, 服务号6, 服务号7, 服务号8 and 3 more be: 服务号"
    );
    for args in [
        json!({ "pages": [], "why": mass }),
        json!({ "pages": ["  "], "why": mass }),
        json!({ "pages": ["王五"], "why": " " }),
    ] {
        let (text, error) = tool(&app, &mut w, Job::Organize, "skip_page", args).await;
        assert!(error && text.contains("pages 和 why 都要写"), "{text}");
    }
    assert_eq!(w.wiki_log(Lang::Zh).len(), 3);
}

/// A model sometimes writes several names in one element of `pages`; they are taken apart at
/// commas, enumeration commas and semicolons, so a name counts once whether it came alone or in
/// such a list.
#[tokio::test]
async fn names_written_together_are_taken_apart() {
    let (app, _d) = ready("wiki-skipped-together");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    let mass = "群发和自动发来的消息";
    tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": ["95588"], "why": mass })).await;
    let together =
        json!({ "pages": ["95588, 招商银行信用卡，GitHub Actions", "京东、 ;美团；95588", " , "], "why": mass });
    tool(&app, &mut w, Job::Organize, "skip_page", together).await;
    assert_eq!(
        w.wiki_log(Lang::Zh),
        ["没建「95588」「招商银行信用卡」「GitHub Actions」「京东」「美团」：群发和自动发来的消息"]
    );

    let (text, error) =
        tool(&app, &mut w, Job::Organize, "skip_page", json!({ "pages": ["，、;"], "why": mass })).await;
    assert!(error && text.contains("pages 和 why 都要写"), "{text}");
}

/// A look over what came in writes the pages, appends what it did and let be to `log.md`, and
/// says when it looked; the first look marks nothing new.
#[tokio::test]
async fn a_look_writes_its_log() {
    let (app, _d) = with_items("wiki-look", &[("a.md", "这一条值得记下：网站改版下周上线。")]).await;
    let page = "主题/看过的新内容";
    app.steward_organize(0, true, None).await.unwrap();
    assert_eq!(app.wiki().names(), [page]);
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["wiki"]["groups"][0]["top"][0]["unseen"], false, "the first look: {}", view["wiki"]);
    let line = view["wiki"]["status"]["line"].as_str().unwrap();
    assert!(line.contains(" 归纳过 · 下次："), "{line}");
    let log = std::fs::read_to_string(app.wiki().dir.join("log.md")).unwrap();
    assert!(log.contains("- 「看过的新内容」：新增 1 条\n- 没建「猫」：只出现过一次\n"), "{log}");

    app.steward_organize(0, false, None).await.unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["wiki"]["groups"][0]["top"][0]["unseen"], true, "{}", view["wiki"]);
    assert_eq!(std::fs::read_to_string(app.wiki().dir.join("log.md")).unwrap().matches("## ").count(), 2);
}

/// The nightly revisit: due once a night when the wiki changed before it, made up for once; what
/// it changed goes in `log.md` and the steward's activity, and the next night has nothing to do when
/// nothing changed since.
#[tokio::test]
async fn the_night_revisits_what_changed() {
    let (app, _d) = with_items("wiki-revisit", &[("a.md", "这一条值得记下：网站改版下周上线。")]).await;
    let now = janus_base::util::now_ms();
    assert_eq!(app.revisit_due_for(now - 1).unwrap(), None, "no wiki, nothing to revisit");
    app.steward_organize(0, false, None).await.unwrap();
    // Its time comes after the look: what the look wrote is for that night. Commits are timed in
    // seconds.
    let a_moment = std::time::Duration::from_millis(1100);
    tokio::time::sleep(a_moment).await;
    let night = janus_base::util::now_ms();
    assert_eq!(app.revisit_due_for(night + 60_000).unwrap(), None, "not before its time");
    let (due, since) = app.revisit_due_for(night).unwrap().expect("the wiki changed before that night");
    assert_eq!(since, night - 24 * 3600 * 1000, "a day back before the first revisit");
    // Begun and cut off, or failed: not again while Janus runs, once more when it opens, no more.
    for made_up in [false, true] {
        let t = janus_kernel::when::Try { made_up, ..due };
        app.k.db.note_tried(crate::store::activity::Timed::Revisit, &t).unwrap();
        assert_eq!(app.revisit_due_for(night).unwrap(), None);
        tokio::time::sleep(std::time::Duration::from_millis(3)).await;
        app.k.opened();
        assert_eq!(app.revisit_due_for(night).unwrap().map(|(t, _)| t.made_up), (!made_up).then_some(true));
    }
    app.steward_revisit(since).await.unwrap();
    assert_eq!(app.revisit_due_for(night).unwrap(), None, "done");
    let page = app.wiki_page_view("看过的新内容", Lang::Zh).unwrap();
    assert_eq!(page["summary"], "回看时补上的摘要", "{page}");
    let log = std::fs::read_to_string(app.wiki().dir.join("log.md")).unwrap();
    assert!(log.contains(" 回看\n\n- 「看过的新内容」"), "{log}");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let rows = view["activity"][0]["rows"].as_array().unwrap();
    assert!(rows.iter().any(|r| r["kind"] == "回看" && r["line"] == "回看了 Wiki：改了 1 处"), "{rows:?}");
    // The next night: nothing changed since the revisit (its log and index do not count).
    tokio::time::sleep(a_moment).await;
    assert_eq!(app.revisit_due_for(janus_base::util::now_ms()).unwrap(), None);
    let prompt = crate::agent::prompts::revisit(Lang::Zh, "2026-12-05 03:00", "我", "");
    assert!(prompt.starts_with("回看 Wiki") && prompt.contains("不新建页"), "{prompt}");
}

/// The revisit comes at the hour the person picks next to the organizing interval, on the hour
/// only, in Janus's time: 03:00 until they change it. Picked later, last night's is the one due
/// until today's hour comes.
#[tokio::test]
async fn the_revisit_comes_at_the_hour_the_person_picks() {
    use crate::agent::work::revisit_slot;
    let (app, _d) = ready("wiki-revisit-at");
    let setup = |app: &Steward| app.steward_view(Lang::Zh, None).unwrap()["setup"].clone();
    assert_eq!(setup(&app)["revisitAt"], "03:00");
    let choices = setup(&app)["revisitChoices"].as_array().unwrap().clone();
    assert_eq!(choices.len(), 24, "each hour of the day");
    assert_eq!(choices[3], json!({ "at": "03:00", "label": "每天 03:00" }));
    let (midnight, hour, day) = (1_765_000_000_000_i64, 3600 * 1000, 24 * 3600 * 1000);
    let at = |app: &Steward| app.steward_settings().unwrap().revisit_at;
    assert_eq!(revisit_slot(midnight, 4 * 60, at(&app)), midnight + 3 * hour, "today's 03:00 once it came");
    for refused in ["05:30", "24:00", "5", ""] {
        assert!(
            app.save_steward_settings(typed(json!({ "revisitAt": refused }))).is_err(),
            "{refused}: on the hour only"
        );
    }
    assert_eq!(setup(&app)["revisitAt"], "03:00", "nothing saved");
    app.save_steward_settings(typed(json!({ "revisitAt": "05:00" }))).unwrap();
    assert_eq!(setup(&app)["revisitAt"], "05:00");
    assert_eq!(revisit_slot(midnight, 4 * 60, at(&app)), midnight + 5 * hour - day, "at 04:00, last night's");
    assert_eq!(revisit_slot(midnight, 5 * 60, at(&app)), midnight + 5 * hour, "from 05:00, tonight's");
}

/// The person's items never fill up what the steward may add; a revisit folds two pages of
/// one thing into one (items moved with their sources, the names kept) and makes no page; undone,
/// both pages come back; ids are never given twice; what the person staged in their own git stays
/// out of the steward's commits; a removed page lets go of what named it.
#[tokio::test]
async fn pages_fold_and_hold_what_the_person_wrote() {
    let (app, _d) = with_items("wiki-fold", &[("a.md", "和张三过了评审。老张说周五发布。")]).await;
    let item = item_id(&app, "张三");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": item })).await;
    let r = |quote: &str| json!([{ "item": item, "quote": quote }]);

    // Twenty dated items of the person's own: the steward still adds its own.
    let mut text = "# 张三\n\n## 往来\n".to_string();
    for d in 1..=20 {
        text.push_str(&format!("- 2026-11-{d:02} 见面\n"));
    }
    app.save_wiki_page(typed(json!({ "name": "张三", "kind": "person", "text": text }))).unwrap();
    let (out, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三",
        "add": [{ "section": "往来", "text": "2026-12-04 过了评审", "refs": r("和张三过了评审") }] }),
    )
    .await;
    assert!(!error, "the person's items do not count against its own: {out}");

    // A second page of the same man, wholly the steward's.
    let (out, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "老张", "kind": "person",
        "add": [{ "section": "往来", "text": "2026-12-05 说周五发布", "refs": r("老张说周五发布") }] }),
    )
    .await;
    assert!(!error, "{out}");
    let (out, error) =
        tool(&app, &mut w, Job::Revisit, "edit_page", json!({ "page": "李四", "kind": "person", "summary": "同事" }))
            .await;
    assert!(error && out.contains("不建新页"), "{out}");
    let (out, error) = tool(&app, &mut w, Job::Revisit, "edit_page", json!({ "page": "张三", "into": "老张" })).await;
    assert!(error && out.contains("用户写的"), "the person's page is not folded: {out}");
    let (out, error) = tool(&app, &mut w, Job::Revisit, "edit_page", json!({ "page": "老张", "into": "张三" })).await;
    assert!(error && out.contains("还有条目"), "{out}");
    let (out, error) = tool(
        &app,
        &mut w,
        Job::Revisit,
        "edit_page",
        json!({ "page": "老张",
        "move": [{ "id": "i1", "section": "往来", "to": "张三" }], "into": "张三" }),
    )
    .await;
    assert!(!error, "{out}");
    let store = app.wiki();
    assert!(store.read("人/老张").unwrap().is_none(), "folded away");
    let p = store.read("人/张三").unwrap().unwrap();
    assert_eq!(p.parsed.aliases, ["老张"], "its name is the other's now");
    let moved = p.parsed.items.iter().find(|it| it.text.contains("周五发布")).unwrap();
    assert!(p.parsed.footnote(&moved.refs[0]).is_some(), "with its source");
    assert_eq!(store.resolve("老张").as_deref(), Some("人/张三"), "links to it still find it");

    // Undone from the activity: both pages as they were.
    let rows: Vec<_> = wiki_log(&app).into_iter().filter(|e| change(e).page == "人/老张").collect();
    app.undo_steward(&rows[0].id).await.unwrap();
    assert!(store.read("人/老张").unwrap().is_some());
    assert!(store.read("人/张三").unwrap().unwrap().parsed.aliases.is_empty());
    assert!(
        wiki_log(&app).iter().filter(|e| change(e).commit == change(&rows[0]).commit).all(|e| e.undone_at.is_some())
    );

    // An id taken out is not given again.
    let p = store.read("人/张三").unwrap().unwrap();
    let last = p.parsed.items.iter().map(|it| it.id.clone()).max_by_key(|id| id[1..].parse::<u32>().unwrap()).unwrap();
    let base = p.text.clone();
    let text = base.lines().filter(|l| !l.ends_with(&format!("^{last}"))).collect::<Vec<_>>().join("\n") + "\n";
    app.save_wiki_page(typed(json!({ "name": "人/张三", "text": text, "base": base }))).unwrap();
    let (out, _) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三",
        "add": [{ "section": "关心什么", "text": "发布", "refs": r("周五发布") }] }),
    )
    .await;
    let p = store.read("人/张三").unwrap().unwrap();
    assert!(p.parsed.item(&last).is_none(), "{last} stays retired: {out}");

    // Staged by the person's own git, a file stays out of the steward's commit.
    std::fs::write(store.dir.join("草稿.md"), "# 草稿\n").unwrap();
    janus_base::git::write(&store.dir, &["add", "草稿.md"]).unwrap();
    tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三",
        "add": [{ "section": "关心什么", "text": "评审", "refs": r("过了评审") }] }),
    )
    .await;
    assert_eq!(store.history("草稿", 1).len(), 0, "not committed as the steward's");

    // A page removed: its suggestions void, the follow-ups naming it name none.
    let (_, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "张三",
        "update": [{ "id": "i1", "text": "2026-11-01 见面吃饭", "why": "更准确", "refs": r("和张三过了评审") }] }),
    )
    .await;
    assert!(!error);
    assert_eq!(app.k.db.open_suggestions().unwrap()[0].page, "人/张三");
    app.delete_wiki_page("人/老张").unwrap();
    app.delete_wiki_page("人/张三").unwrap();
    assert!(app.k.db.open_suggestions().unwrap().is_empty(), "void with the page");
}

/// A kind written after a name (`张三（人）`) is no part of it: the page list gives the kind as a
/// heading, a name with one finds the page without, and links to such a name are made links to
/// the page.
#[test]
fn a_kind_is_no_part_of_a_name() {
    assert_eq!(page::without_kind("张三（人）"), Some("张三"));
    assert_eq!(page::without_kind("Global Infra (Organizations)"), Some("Global Infra"));
    assert_eq!(page::without_kind("张三（人）（人）"), Some("张三（人）"));
    for name in ["张三", "（人）", "Janus（开源）", "方案(v2)"] {
        assert_eq!(page::without_kind(name), None, "{name}");
    }
    assert_eq!(
        page::relink("- 和 [[张三（人）]]、[[张三（人）#^i2|他]] 和 [[李四]] 聊 ^i3", "张三（人）", "张三"),
        "- 和 [[张三]]、[[张三#^i2|他]] 和 [[李四]] 聊 ^i3"
    );
    // The dated section runs newest first, whatever order items come in.
    let mut lines = Lines::of("# 张三\n\n## 往来\n- 2026-12-09 见面 ^i1\n- 2026-11 至 2026-12 合作 ^i2\n");
    lines.add_item(PageKind::Person, "往来", "- 2026-12-05 评审 ^i3".into());
    lines.add_item(PageKind::Person, "往来", "- 2026-12-10 发布 ^i4".into());
    lines.add_item(PageKind::Person, "往来", "- 2026-10-01 初识 ^i5".into());
    let order: Vec<String> = page::parse(&lines.text()).items.iter().map(|it| it.id.clone()).collect();
    assert_eq!(order, ["i4", "i1", "i3", "i2", "i5"]);
}

/// Write `files` (path, text) into the wiki as one commit of `author`'s.
fn commit_pages(app: &Steward, author: Author, files: &[(&str, &str)]) {
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    for (name, text) in files {
        store.write(name, text).unwrap();
    }
    let paths: Vec<String> = files.iter().map(|(n, _)| format!("{n}.md")).collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    store.commit(&paths, author, "setup").unwrap();
}

/// Copies named with their kind, made by an earlier page list: the list no longer writes the kind
/// after a name, the steward's edits of such a name go to the page and make none; the nightly
/// revisit folds the copies there is back, items by date with their sources and links made links
/// to the page; a copy holding what the person wrote stays.
#[tokio::test]
async fn copies_named_with_their_kind_fold_back() {
    let (app, _d) = with_items("wiki-kind-copies", &[("a.md", "和张三过了评审。")]).await;
    commit_pages(
        &app,
        Author::Steward,
        &[
            ("人/张三", "# 张三\n\n产品负责人。\n\n## 往来\n- 2026-12-09 见面 ^i1\n- 2026-12-01 初识 ^i2\n"),
            (
                "人/张三（人）",
                "# 张三（人）\n\n## 往来\n- 2026-12-05 过了评审 [^ea] ^i1\n\n[^ea]: 「和张三过了评审」——文件夹 · 2026-12-05\n",
            ),
            ("日记/2026-12-05", "# 2026-12-05\n\n## 发生了什么\n- 和 [[张三（人）]] 过了评审 ^i1\n"),
            ("人/李四", "# 李四\n\n同事。\n"),
        ],
    );
    commit_pages(&app, Author::Person, &[("人/李四（人）", "# 李四（人）\n\n## 往来\n- 2026-12-06 吃饭 ^i1\n")]);

    let list = app.wiki_pages_text(Lang::Zh);
    assert!(list.contains("人：\n"), "the kind is a heading: {list}");
    assert!(list.lines().any(|l| l.starts_with("- 张三 ·")), "{list}");

    let item = item_id(&app, "张三");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": item })).await;
    let r = json!([{ "item": item, "quote": "过了评审" }]);
    let (out, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "王五（人）", "kind": "person", "add": [{ "section": "往来", "text": "2026-12-05 评审", "refs": r }] }),
    )
    .await;
    assert!(error && out.contains("写「王五」"), "a new name carries no kind: {out}");
    let (out, error) = tool(
        &app,
        &mut w,
        Job::Organize,
        "edit_page",
        json!({ "page": "李四（人）（人）", "add": [{ "section": "关心什么", "text": "评审", "refs": r }] }),
    )
    .await;
    assert!(!error, "{out}");
    let store = app.wiki();
    assert!(store.read("人/李四（人）（人）").unwrap().is_none(), "no page made");
    assert!(store.read("人/李四（人）").unwrap().unwrap().text.contains("评审"), "the page it means changed");

    let mut w = Wake::new(Task::Revisit, None, None);
    app.fold_kind_copies(&mut w, Lang::Zh);
    assert!(store.read("人/张三（人）").unwrap().is_none(), "folded back");
    let p = store.read("人/张三").unwrap().unwrap();
    let order: Vec<&str> = p.parsed.items.iter().map(|it| it.text.as_str()).collect();
    assert_eq!(order, ["2026-12-09 见面", "2026-12-05 过了评审", "2026-12-01 初识"]);
    assert!(p.parsed.footnote(&p.parsed.items[1].refs[0]).is_some(), "with its source");
    assert!(p.parsed.aliases.is_empty(), "the copy's name is no name of the page");
    let journal = store.read("日记/2026-12-05").unwrap().unwrap().text;
    assert!(journal.contains("和 [[张三]] 过了评审"), "{journal}");
    assert_eq!(w.wiki_lines, ["「张三（人）」：并进了「张三」"], "for the revisit's log");
    assert!(store.read("人/李四（人）").unwrap().is_some(), "what the person wrote stays");
    let lint = app.wiki_lint(Lang::Zh);
    assert!(lint.contains("「李四」和「李四（人）」"), "left to the revisit's checks: {lint}");
}

/// The copies an earlier version made are folded back at the first minute's check after the
/// service starts, not left until night (and before each look over what came in); an item the steward already copied over by hand (the page
/// quotes all its sources) is taken out, not there twice. Once only.
#[tokio::test]
async fn the_first_check_folds_the_copies_back() {
    let (app, _d) = ready("wiki-kind-copies-start");
    commit_pages(
        &app,
        Author::Steward,
        &[
            (
                "人/张三",
                "# 张三\n\n产品负责人。\n\n## 往来\n- 2026-12-09 10:01 · 见面，说「下周评审」 [^ex] ^i1\n\n[^ex]: 「张三：下周评审」——微信 · 2026-12-09\n",
            ),
            (
                "人/张三（人）",
                "# 张三（人）\n\n## 往来\n- 2026-12-10 过了评审 [^ea] ^i1\n- 2026-12-09 见面 [^eb] ^i2\n\n[^ea]: 「过了评审」——文件夹 · 2026-12-10\n[^eb]: 「下周评审」——微信 · 2026-12-09\n",
            ),
        ],
    );
    app.steward_tick_done().await.unwrap();
    let store = app.wiki();
    assert!(store.read("人/张三（人）").unwrap().is_none(), "folded back at once");
    let p = store.read("人/张三").unwrap().unwrap();
    let order: Vec<&str> = p.parsed.items.iter().map(|it| it.text.as_str()).collect();
    assert_eq!(order, ["2026-12-10 过了评审", "2026-12-09 10:01 · 见面，说「下周评审」"], "the copied one once");
    // Asked to fold the copy now gone, its name finds the page itself: said so, nothing moved.
    let mut w = Wake::new(Task::Reply, None, None);
    let again =
        json!({ "page": "张三（人）", "move": [{ "id": "i1", "section": "往来", "to": "张三" }], "into": "张三" });
    let (out, error) = tool(&app, &mut w, Job::Reply, "edit_page", again).await;
    assert!(error && out.contains("已经是同一页") && !out.contains("还有条目"), "{out}");
    assert_eq!(store.read("人/张三").unwrap().unwrap().text, p.text, "nothing moved");

    commit_pages(&app, Author::Steward, &[("人/张三（人）", "# 张三（人）\n\n## 往来\n- 2026-12-11 又见面 ^i1\n")]);
    app.steward_tick_done().await.unwrap();
    assert!(store.read("人/张三（人）").unwrap().is_some(), "only once a start: the revisit does the rest");
}

/// Asked in the conversation, the steward moves its items to another page and folds the page in,
/// in a call of its own, as its own lines; looking over what came in, it folds no page.
#[tokio::test]
async fn asked_the_steward_folds_a_page_in_the_conversation() {
    let (app, _d) = with_items("wiki-fold-asked", &[("a.md", "和张三过了评审。")]).await;
    commit_pages(
        &app,
        Author::Steward,
        &[("人/张三", "# 张三\n\n产品负责人。\n"), ("人/老张", "# 老张\n\n## 往来\n- 2026-12-05 过了评审 ^i1\n")],
    );
    let mut w = Wake::new(Task::Reply, None, None);
    let fold = json!({ "page": "老张", "move": [{ "id": "i1", "section": "往来", "to": "张三" }], "into": "张三" });
    let (out, error) = tool(&app, &mut w, Job::Organize, "edit_page", fold.clone()).await;
    assert!(error && out.contains("回看"), "{out}");
    let mut mixed = fold.clone();
    mixed["summary"] = json!("同一个人");
    let (out, error) = tool(&app, &mut w, Job::Reply, "edit_page", mixed).await;
    assert!(error && out.contains("单独调用"), "{out}");
    let (out, error) = tool(&app, &mut w, Job::Reply, "edit_page", fold).await;
    assert!(!error, "{out}");
    let store = app.wiki();
    assert!(store.read("人/老张").unwrap().is_none());
    let p = store.read("人/张三").unwrap().unwrap();
    assert_eq!(p.parsed.aliases, ["老张"]);
    let line = p.parsed.items[0].line;
    assert_eq!(store.blame("人/张三")[line], Some(Author::Steward), "still the steward's");
}

/// A quote comes from the original. An account's item has its title from the agent that collected
/// it, so words found only there are refused, as its summary's are; what this Mac's own sources
/// title an item with is the original, and is cited.
#[tokio::test]
async fn a_quote_comes_from_the_original_not_from_the_collecting_agents_title() {
    use crate::connectors::{Connector, Preset};
    let (app, _d) = with_items("wiki-quote-original", &[]).await;
    let source = |reads: crate::Reads| {
        let id = janus_base::util::new_id("s");
        let s = crate::Source { id: id.clone(), name: String::new(), enabled: true, reads, created_at: 1 };
        app.k.db.put(&s, 0).unwrap();
        id
    };
    let github = source(crate::Reads::Connector(Connector::sample(Preset::Github)));
    let calendar = source(crate::Reads::Connector(Connector::sample(Preset::Calendar)));
    let notices = source(crate::Reads::Notifications { path: "/x".into(), apps: vec![] });
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    let mut cite = async |source: &str, title: &str, body: &str, quote: &str| {
        let item = crate::store::Item {
            id: janus_base::util::new_id("i"),
            source: source.to_string(),
            key: title.into(),
            title: title.into(),
            body: body.into(),
            summary: "负责人已经批准了上线".into(),
            at: janus_base::util::now_ms(),
            link: String::new(),
            place: crate::store::Place::Whole,
        };
        app.k.db.keep_items(source, &[item], &[]).unwrap();
        let id = item_id(&app, title);
        tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": id })).await;
        let add = json!({ "page": "上线", "kind": "project",
            "add": [{ "section": "现状", "text": title, "refs": [{ "item": id, "quote": quote }] }] });
        tool(&app, &mut w, Job::Organize, "edit_page", add).await
    };
    let (text, error) = cite(&github, "负责人同意周五上线", r#"{"title":"Release checklist"}"#, "同意周五上线").await;
    assert!(error && text.contains("标题"), "{text}");
    let (text, error) = cite(&github, "清单要改", r#"{"title":"Release checklist"}"#, "Release checklist").await;
    assert!(!error, "{text}");
    for (id, title) in [(&calendar, "周五下午的发布会"), (&notices, "王磊：周五一起吃饭")] {
        let (text, error) = cite(id, title, "14:00", title).await;
        assert!(!error, "{text}");
    }
}

/// The two sections of the person's page every session is given (「关于你」) hold only what the
/// person said: looking over what came in, the steward cites their words in the agent sessions
/// there, not a file; it moves nothing in; what the person tells it goes in as theirs.
#[tokio::test]
async fn about_you_holds_only_what_the_person_said() {
    let (app, _d) = with_items("wiki-about-you", &[("a.md", "周报先给结论再说原因。")]).await;
    let file = item_id(&app, "周报");
    let sessions =
        app.add_steward_source(typed(json!({ "kind": "sessions" }))).unwrap()["id"].as_str().unwrap().to_string();
    let said = crate::store::Item {
        id: String::new(),
        source: sessions.clone(),
        key: "s1".into(),
        title: "对话".into(),
        body: "以后回复都用中文，不要客套话。".into(),
        summary: String::new(),
        at: janus_base::util::now_ms(),
        link: String::new(),
        place: crate::store::Place::Whole,
    };
    app.k.db.keep_items(&sessions, &[said], &[]).unwrap();
    let said = item_id(&app, "客套话");
    let mut w = Wake::new(Task::Organize { first_look: false }, None, None);
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": file })).await;
    tool(&app, &mut w, Job::Organize, "read_item", json!({ "id": said })).await;
    let add = |section: &str, text: &str, item: &str, quote: &str| json!({ "page": "我", "kind": "me", "add": [{ "section": section, "text": text, "refs": [{ "item": item, "quote": quote }] }] });

    // A file is not the person speaking: refused in 偏好, fine under 习惯.
    let (text, error) =
        tool(&app, &mut w, Job::Organize, "edit_page", add("偏好", "先给结论", &file, "先给结论")).await;
    assert!(error && text.contains("只写用户自己说过的") && text.contains(&file), "{text}");
    let (text, error) =
        tool(&app, &mut w, Job::Organize, "edit_page", add("习惯", "先给结论", &file, "先给结论")).await;
    assert!(!error, "{text}");
    // What they said in a session: fine.
    let (text, error) =
        tool(&app, &mut w, Job::Organize, "edit_page", add("偏好", "回复用中文，不要客套话", &said, "不要客套话"))
            .await;
    assert!(!error, "{text}");
    // Moving the file's item from 习惯 into 做事的方式: refused.
    let page = app.wiki().read("我").unwrap().unwrap();
    let habit = page.parsed.items.iter().find(|it| it.section == "习惯").unwrap().id.clone();
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Revisit,
        "edit_page",
        json!({ "page": "我", "move": [{ "id": habit, "section": "做事的方式" }] }),
    )
    .await;
    assert!(error && text.contains("不从别处挪进来"), "{text}");
    // Answering the person, what they tell it goes in as theirs.
    let mut w = Wake::new(Task::Reply, None, None);
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "我", "add": [{ "section": "做事的方式", "text": "改动先写测试" }] }),
    )
    .await;
    assert!(!error, "{text}");
    let page = app.wiki().read("我").unwrap().unwrap();
    let sections: Vec<(&str, &str)> =
        page.parsed.items.iter().map(|it| (it.section.as_str(), it.text.as_str())).collect();
    assert_eq!(sections, [("做事的方式", "改动先写测试"), ("偏好", "回复用中文，不要客套话"), ("习惯", "先给结论")]);
}

/// 「关于你」 past its length is one of the revisit's checks, naming how many items Agents miss.
#[test]
fn about_you_past_its_length_is_checked() {
    let (app, _d) = ready("wiki-about-you-long");
    let items: String =
        (1..=80).map(|i| format!("- 第 {i} 条偏好：写周报时先列出本周完成的事情和下周的计划 ^i{i}\n")).collect();
    commit_pages(&app, Author::Steward, &[("我", &format!("# 我\n\n## 偏好\n{items}"))]);
    let left_out = app.about_you_snapshot(Lang::Zh).unwrap().left_out;
    assert!(left_out > 0);
    let lint = app.wiki_lint(Lang::Zh);
    assert!(lint.contains(&format!("「我」的「做事的方式」「偏好」有 {left_out} 条超出")), "{lint}");
}

/// The two sections every session is given hold a few principles: an item there carries no date
/// and is one sentence, and a section past `PRINCIPLES_MAX` takes a new one only once some are
/// merged; elsewhere on the page the details are fine.
#[tokio::test]
async fn about_you_holds_principles_only() {
    let (app, _d) = ready("wiki-about-you-principles");
    let items: String = (1..=about_you::PRINCIPLES_MAX).map(|i| format!("- 原则 {i} ^i{i}\n")).collect();
    commit_pages(&app, Author::Steward, &[("我", &format!("# 我\n\n## 偏好\n{items}"))]);
    let mut w = Wake::new(Task::Reply, None, None);
    let add = |section: &str, text: &str| json!({ "page": "我", "add": [{ "section": section, "text": text }] });

    let (text, error) =
        tool(&app, &mut w, Job::Reply, "edit_page", add("做事的方式", "2026-12-08 起只要账号 A，先收尾")).await;
    assert!(error && text.contains("原则不带日期"), "{text}");
    let (text, error) =
        tool(&app, &mut w, Job::Reply, "edit_page", add("做事的方式", &"改动先写测试，".repeat(20))).await;
    assert!(error && text.contains("一条原则一句话"), "{text}");
    let (text, error) = tool(&app, &mut w, Job::Reply, "edit_page", add("身份与工作", "2026-12-08 起换了新模型")).await;
    assert!(!error, "details are fine outside the two sections: {text}");

    // 偏好 is full: a new principle waits for a merge.
    let (text, error) = tool(&app, &mut w, Job::Reply, "edit_page", add("偏好", "不造轮子")).await;
    assert!(error && text.contains(&format!("最多 {} 条原则", about_you::PRINCIPLES_MAX)), "{text}");
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "我", "merge": [{ "ids": ["i1", "i2"], "text": "原则 1 和 2" }] }),
    )
    .await;
    assert!(!error, "{text}");
    let (text, error) = tool(&app, &mut w, Job::Reply, "edit_page", add("偏好", "不造轮子")).await;
    assert!(!error, "{text}");
    // Merging into a dated item is refused like adding one.
    let (text, error) = tool(
        &app,
        &mut w,
        Job::Reply,
        "edit_page",
        json!({ "page": "我", "merge": [{ "ids": ["i3", "i4"], "text": "2026-12 起原则 3 和 4" }] }),
    )
    .await;
    assert!(error && text.contains("原则不带日期"), "{text}");
}

/// Items of the two sections that are not principles, and a section holding too many, are among
/// the revisit's checks.
#[test]
fn about_you_principles_are_checked() {
    let (app, _d) = ready("wiki-about-you-principles-lint");
    let items: String = (1..=about_you::PRINCIPLES_MAX).map(|i| format!("- 原则 {i} ^i{i}\n")).collect();
    let text = format!(
        "# 我\n\n## 做事的方式\n- 2026-12-08 只要账号 A ^i20\n\n## 偏好\n{items}- 原则九 ^i9\n\n## 习惯\n- 2026-12 起早睡 ^i21\n"
    );
    commit_pages(&app, Author::Steward, &[("我", &text)]);
    let lint = app.wiki_lint(Lang::Zh);
    assert!(lint.contains("不像原则：^i20。"), "only the dated item of the two sections: {lint}");
    assert!(lint.contains(&format!("「偏好」有 9 条，最多 {} 条", about_you::PRINCIPLES_MAX)), "{lint}");
    assert!(!lint.contains("「做事的方式」有"), "{lint}");
}

/// What the app names a page by opens it: a change under the brief by its path, while the page is
/// there; a follow-up by its title.
#[tokio::test]
async fn what_names_a_page_opens_it() {
    let (app, _d) = ready("wiki-named-to-open");
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    for (name, text) in [("人/张三", "# 张三\n"), ("人/李四", "# 李四\n")] {
        store.write(name, text).unwrap();
        store.commit(&[&format!("{name}.md")], Author::Steward, name).unwrap();
    }
    app.delete_wiki_page("人/李四").unwrap();
    let (changes, _) = app.wiki_changes(0, janus_base::util::now_ms() + 60_000, &app.k.clock(), Lang::Zh);
    let page = |line: &str| changes.iter().find(|c| c["line"] == line).unwrap()["page"].clone();
    assert_eq!((page("人/张三"), page("人/李四")), ("人/张三".into(), Value::Null));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}/api/steward/wiki/page", listener.local_addr().unwrap());
    let router = crate::api::routes().with_state(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let ask = |name: &str| reqwest::Client::new().get(format!("{at}?name={name}")).send();
    for name in ["人/张三", "张三"] {
        let page: Value = ask(name).await.unwrap().json().await.unwrap();
        assert_eq!(page["name"], "人/张三", "{page}");
    }
    assert_eq!(ask("李四").await.unwrap().status(), 404);
}
