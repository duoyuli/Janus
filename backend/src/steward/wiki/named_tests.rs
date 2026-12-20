//! The pages the person's words name, given the conversation's agent with them: whole names and
//! other names, a person by one word of their name, several pages one word names given all or
//! none, what is never given; what goes with a page; what an answer lists under it; and the other
//! names the steward adds to a page there is once the person makes clear whom they mean.

use super::named::{NAMED_MAX, named};
use super::store::{Author, Page};
use crate::app::App;
use crate::steward::agent::work::{Task, Wake};
use crate::steward::store::StewardDb;
use crate::steward::tests::{ready, say, started};
use janus_base::lang::Lang;
use serde_json::json;
use std::sync::Arc;

/// Write `files` (path, text) into the wiki as one commit of the steward's.
fn pages(app: &App, files: &[(&str, &str)]) -> Vec<Page> {
    let store = app.wiki();
    store.ensure(Lang::Zh).unwrap();
    for (name, text) in files {
        store.write(name, text).unwrap();
    }
    let paths: Vec<String> = files.iter().map(|(n, _)| format!("{n}.md")).collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    store.commit(&paths, Author::Steward, "setup").unwrap();
    store.pages()
}

/// The titles `text` names, in order.
fn found(all: &[Page], text: &str) -> Vec<String> {
    named(all, text).iter().map(|n| super::store::title(&n.page.name).to_string()).collect()
}

const WIKI: [(&str, &str); 9] = [
    ("人/张三", "---\naliases: [老张, San Zhang]\n---\n# 张三\n\nACME 的对接人。\n"),
    ("人/张三丰", "# 张三丰\n\n太极。\n"),
    ("人/Alex 陈", "# Alex 陈\n\nACME 的产品经理。\n"),
    ("人/Alex Wang", "# Alex Wang\n\n一起写代码的朋友。\n"),
    ("组织/ACME", "# ACME\n\n对接的公司。\n"),
    ("项目/Janus", "# Janus\n\n在做的产品。\n"),
    ("人/李四", "---\nprivate: true\n---\n# 李四\n\n私事。\n"),
    ("日记/2026-12-15", "# 2026-12-15\n\n## 发生了什么\n- 张三来过 ^i1\n"),
    ("我", "# 我\n\n用户自己。\n"),
];

/// A page is named by its title or another name, as names are compared (case, width and spaces
/// aside), a name in Latin letters only as whole words; a shorter name said only inside a longer
/// one is not; private pages, the person's own and the journal never are.
#[test]
fn pages_are_named_by_their_names() {
    let (app, _d) = ready("named-names");
    let all = pages(&app, &WIKI);
    assert_eq!(found(&all, "老张说文档周五要"), ["张三"]);
    assert_eq!(found(&all, "san  zhang 来信了"), ["张三"], "case and spaces aside");
    assert_eq!(found(&all, "ＡＣＭＥ 和 janus 的对接"), ["ACME", "Janus"], "in the order said");
    assert!(found(&all, "acmecorp 的人").is_empty(), "a Latin name only as a whole word");
    assert_eq!(found(&all, "张三丰在练拳"), ["张三丰"], "张三 only inside 张三丰");
    assert_eq!(found(&all, "张三和张三丰"), ["张三", "张三丰"]);
    assert!(found(&all, "李四 我 2026-12-15").is_empty(), "private, the person's own, the journal");
}

/// One word of a person's name names them, and the others it names too: all are given, each
/// saying which else the word names, or none when they are more than `NAMED_MAX` or do not fit;
/// a name said whole names only its page.
#[test]
fn a_word_naming_several_gives_them_all_or_none() {
    let (app, _d) = ready("named-shared");
    let all = pages(&app, &WIKI);
    let n = named(&all, "Alex 明天来吗");
    let titles: Vec<&str> = n.iter().map(|n| super::store::title(&n.page.name)).collect();
    assert_eq!(titles, ["Alex Wang", "Alex 陈"], "as the wiki orders them");
    assert_eq!(n[0].by, "alex");
    assert_eq!(n[0].shared, ["Alex 陈"]);
    assert_eq!(n[1].shared, ["Alex Wang"]);
    assert_eq!(found(&all, "alex wang 明天来吗"), ["Alex Wang"], "said whole");
    assert_eq!(found(&all, "Alex 陈 明天来吗"), ["Alex 陈"]);
    // Two named whole leave no room for the two Alex: neither comes.
    assert_eq!(found(&all, "张三和 ACME，还有 Alex"), ["张三", "ACME"]);
    let mut more = WIKI.to_vec();
    more.extend([("人/Alex Li", "# Alex Li\n"), ("人/Alex Zhao", "# Alex Zhao\n")]);
    let (app, _d) = ready("named-too-many");
    let all = pages(&app, &more);
    assert!(named(&all, "Alex 来了").len() <= NAMED_MAX);
    assert!(found(&all, "Alex 来了").is_empty(), "four Alex: none");
}

/// What goes with a page: its summary, its newest dated items, the open follow-ups that name it
/// or are about it; where one word names several, what to do; the answer lists the pages under it,
/// opening each.
#[tokio::test]
async fn an_answer_is_given_the_pages_named_and_lists_them() {
    let (app, _d) = ready("named-answer");
    pages(
        &app,
        &[
            (
                "人/张三",
                "---\naliases: [老张]\n---\n# 张三\n\nACME 的对接人。\n\n## 往来\n- 2026-12-11 问 auth 用哪种 ^i3\n- 2026-12-10 提了缺 auth 的 issue ^i2\n- 2026-12-08 问 API 文档 ^i1\n",
            ),
            ("人/Alex 陈", "# Alex 陈\n\nACME 的产品经理。\n"),
            ("人/Alex Wang", "# Alex Wang\n\n一起写代码的朋友。\n"),
        ],
    );
    let note = |text: &str, page: Option<&str>| {
        let mut w = Wake::new(Task::Reply, None, None);
        let mut args = json!({ "text": text });
        if let Some(p) = page {
            args["page"] = json!(p);
        }
        let app = app.clone();
        async move { app.steward_tool(&mut w, "add_follow_up", &args, Lang::Zh).await }
    };
    assert!(!note("周五前把 API 文档发给他", Some("张三")).await.1);
    assert!(!note("回复老张 auth 的方案", None).await.1);
    assert!(!note("给李四打电话", None).await.1);
    say(&app, "老张的事到哪了？Alex 明天来吗").await;
    let system = started(&app)["system"].as_str().unwrap().to_string();
    assert!(system.contains("「张三」（人，按「老张」找到）"), "{system}");
    assert!(system.contains("摘要：ACME 的对接人。\n"), "{system}");
    assert!(system.contains("- 2026-12-11 问 auth 用哪种"), "the dated items, newest first: {system}");
    let about = system.lines().find(|l| l.starts_with("和它有关的开着的跟进")).unwrap();
    assert!(about.contains("周五前把 API 文档发给他") && about.contains("回复老张 auth 的方案"), "{about}");
    assert!(!about.contains("给李四打电话"), "{about}");
    assert!(system.contains("「alex」不只对上这一页，还有：Alex 陈"), "{system}");
    assert!(system.contains("「alex」不只对上这一页，还有：Alex Wang"), "{system}");
    let answer = app.k.db.messages(0).unwrap().into_iter().rev().find(|m| !m.pages.is_empty()).unwrap();
    assert_eq!(answer.pages, ["人/张三", "人/Alex Wang", "人/Alex 陈"]);
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let row = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == answer.id.as_str()).unwrap().clone();
    assert_eq!(row["pages"]["line"], "参考了");
    assert_eq!(row["pages"]["pages"][0], json!({ "page": "人/张三", "title": "张三" }));
    // A page gone is no longer listed; a message naming no page is given none.
    app.wiki().remove("人/Alex Wang").unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let row = view["messages"].as_array().unwrap().iter().find(|m| m["id"] == answer.id.as_str()).unwrap().clone();
    assert_eq!(row["pages"]["pages"].as_array().unwrap().len(), 2);
    say(&app, "今天天气怎样").await;
    assert!(!started(&app)["system"].as_str().unwrap().contains("Wiki 里有这几页"));
    assert!(app.k.db.messages(0).unwrap().last().unwrap().pages.is_empty());
}

/// Once the person makes clear whom they meant, the steward adds another name to a page there is:
/// only added, none another page (a private one too) goes by, no kind in it; the word then names
/// that page alone.
#[tokio::test]
async fn the_steward_names_a_page_there_is_once_told() {
    let (app, _d) = ready("named-alias");
    pages(
        &app,
        &[
            ("人/Alex 陈", "# Alex 陈\n\nACME 的产品经理。\n"),
            ("人/Alex Wang", "# Alex Wang\n\n一起写代码的朋友。\n"),
            ("人/李四", "---\nprivate: true\n---\n# 李四\n"),
        ],
    );
    let edit = |args: serde_json::Value| {
        let app: Arc<App> = app.clone();
        async move {
            let mut w = Wake::new(Task::Reply, None, None);
            app.steward_tool(&mut w, "edit_page", &args, Lang::Zh).await
        }
    };
    let (out, error) = edit(json!({ "page": "Alex 陈", "aliases": ["Alex Wang"] })).await;
    assert!(error && out.contains("一个名字只能指一页"), "{out}");
    let (out, error) = edit(json!({ "page": "Alex 陈", "aliases": ["李四"] })).await;
    assert!(error && out.contains("私有页"), "{out}");
    let (out, error) = edit(json!({ "page": "Alex 陈", "aliases": ["Alex（人）"] })).await;
    assert!(error && out.contains("不写种类"), "{out}");
    let (out, error) = edit(json!({ "page": "Alex 陈", "aliases": ["Alex", "alex", "Alex 陈"] })).await;
    assert!(!error && out.contains("加了别名「Alex」"), "{out}");
    let store = app.wiki();
    let p = store.read("人/Alex 陈").unwrap().unwrap();
    assert_eq!(p.parsed.aliases, ["Alex"]);
    assert_eq!(store.blame("人/Alex 陈")[1], Some(Author::Relayed), "what the person told it");
    let (out, error) = edit(json!({ "page": "Alex 陈", "aliases": ["Alex"] })).await;
    assert!(!error && out.contains("没有要改的"), "{out}");
    assert_eq!(found(&store.pages(), "Alex 明天来吗"), ["Alex 陈"], "the word names it alone now");
}
