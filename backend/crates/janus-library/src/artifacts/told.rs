//! What the agent reads of an artifact's comments: the message a send comes as, and the threads
//! `read_artifact` lists. Each thread goes by its number, the one on its pin, which the agent answers it by.

use super::comments::{Author, Comments, Entry, Part, Said, Sent, Stage, Thread};
use janus_base::lang::Lang;
use janus_base::text::{clip, one_line};
use janus_base::tr;
use std::collections::HashMap;

/// How much of an artifact's threads `read_artifact` lists.
const LIST_CHARS: usize = 20_000;

/// Which thread it is, and where on the page.
fn head(t: &Thread, lang: Lang) -> String {
    let n = t.id;
    if let Some(Said::Form { label, .. }) = t.entries.first().map(|e| &e.said) {
        let label = one_line(label, 120);
        return match label.is_empty() {
            true => tr!(lang, "表单 #{n}", "Form #{n}"),
            false => tr!(lang, "表单 #{n}「{label}」", "Form #{n} \"{label}\""),
        };
    }
    let Some(a) = &t.anchor else {
        return tr!(lang, "评论 #{n} · 整个页面", "Comment #{n} · the whole page");
    };
    let at = one_line(&a.path, 300);
    let mut out = if a.w.is_some() {
        tr!(lang, "评论 #{n} · 在 `{at}` 里框出的一块", "Comment #{n} · on an area dragged out in `{at}`")
    } else {
        tr!(lang, "评论 #{n} · 在 `{at}` 上", "Comment #{n} · on `{at}`")
    };
    if !a.quote.is_empty() {
        let quote = one_line(&a.quote, 500);
        out.push_str(&tr!(lang, "，那里写着「{quote}」", ", which reads \"{quote}\""));
    }
    out
}

/// What one comment says: its words, or the form's data.
fn body(e: &Entry) -> String {
    match &e.said {
        Said::Text { text } => text.trim().to_string(),
        Said::Form { data, .. } => {
            format!("```json\n{}\n```", serde_json::to_string_pretty(data).unwrap_or_default())
        }
    }
}

/// The message `parts` are to the agent, sent from `whose` page: what came, then each thread with where it is and
/// what the person wrote in it, and how to answer.
pub fn message(whose: &str, parts: &[Part], lang: Lang) -> String {
    let entries = || parts.iter().flat_map(|p| &p.entries);
    let forms = entries().filter(|e| matches!(e.said, Said::Form { .. })).count();
    let written = entries().count() - forms;
    let what = match (written, forms) {
        (c, 0) => tr!(lang, "{c} 条评论", "{c} comment(s)"),
        (0, f) => tr!(lang, "{f} 份表单", "{f} form(s)"),
        (c, f) => tr!(lang, "{c} 条评论和 {f} 份表单", "{c} comment(s) and {f} form(s)"),
    };
    let mut out = tr!(lang, "用户在{whose}发来 {what}：", "The person sent {what} from {whose}:");
    for p in parts {
        out.push_str("\n\n");
        out.push_str(&head(&p.thread, lang));
        let begins = p.thread.entries.first().map(|e| e.id) == p.entries.first().map(|e| e.id);
        if !begins {
            out.push_str(lang.pick("，接着之前说的", ", going on from before"));
        } else if let Some(html) = p.thread.anchor.as_ref().map(|a| &a.html).filter(|h| !h.is_empty()) {
            let html = one_line(html, 400);
            out.push_str(&tr!(lang, "\n元素：`{html}`", "\nElement: `{html}`"));
        }
        for e in &p.entries {
            out.push('\n');
            out.push_str(&body(e));
        }
    }
    out.push_str(lang.pick(
        "\n\n处理完用 publish_artifact 的 replies 按编号逐条回答，可以和新版本一起发，不用改页面时只给 replies。",
        "\n\nWhen done, answer each by its number with replies in publish_artifact: along with a new version, or on their own when the page needs no change.",
    ));
    out
}

/// The threads of an artifact as `read_artifact` lists them: the open ones with all that was said in them, then a
/// line for each resolved one. Empty without any.
pub fn threads(comments: &Comments, heard: &HashMap<Sent, Stage>, agent: &str, lang: Lang) -> String {
    let (done, open): (Vec<&Thread>, Vec<&Thread>) = comments.threads.iter().partition(|t| t.resolved);
    let mut out = String::new();
    for t in open {
        let v = t.version;
        out.push_str(&format!("\n\n{}", head(t, lang)));
        out.push_str(&tr!(lang, "（写在 v{v}）", " (written on v{v})"));
        for e in &t.entries {
            let who = match e.by {
                Author::Person => lang.pick("用户", "The person"),
                Author::Agent => agent,
            };
            let unsent = e.by == Author::Person && t.unsent(heard).any(|u| u.id == e.id);
            let unsent = if unsent { lang.pick("（还没发给你）", " (not sent to you yet)") } else { "" };
            out.push_str(&tr!(lang, "\n{who}{unsent}：{}", "\n{who}{unsent}: {}", body(e)));
        }
    }
    if !done.is_empty() {
        out.push_str(lang.pick("\n\n已解决：", "\n\nResolved:"));
        for t in done {
            let first = t.entries.first().map(|e| one_line(&body(e), 80)).unwrap_or_default();
            out.push_str(&format!("\n#{} {first}", t.id));
        }
    }
    if out.is_empty() {
        return out;
    }
    let all = format!("{}{out}", lang.pick("页面上的评论：", "Comments on the page:"));
    clip(&all, LIST_CHARS)
}
