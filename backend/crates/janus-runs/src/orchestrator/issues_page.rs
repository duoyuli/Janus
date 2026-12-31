//! The page Janus publishes with a delivery that leaves something unresolved or missing: each issue as
//! it was found, each subtask without a result and each known gap, for the person to answer one by one. The page is an
//! artifact like any other (its frame, its comments), but Janus writes it from the list, so nothing
//! is left out or reworded; the lead can only read it.

use super::*;
use janus_base::lang::Lang;
use janus_base::text::{html, one_line};
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::json::list;
use janus_model::run::issues::{Issue, IssueKind, Standing};
use janus_model::run::unfinished::{NotDone, Unfinished, words_for_gaps};
use serde::Deserialize;

/// One thing to answer.
struct Item {
    /// What names it in the answer the lead reads: 「I1 空输入崩溃」.
    name: String,
    /// What the person reads first.
    text: String,
    /// What there is to know of it, each with what it is.
    facts: Vec<(&'static str, String)>,
    /// The two answers offered beside a line of the person's own.
    answers: [&'static str; 2],
    /// Something to know, not something wrong: listed after the rest, under its own heading.
    gap: bool,
}

/// How much of an issue names it in an answer.
const NAME_CHARS: usize = 300;

impl Item {
    fn html(&self, lang: Lang, n: usize) -> String {
        let (name, text) = (html(&self.name), html(&self.text));
        let facts: String = self.facts.iter().map(|(k, v)| format!("<dt>{k}</dt><dd>{}</dd>", html(v))).collect();
        let answers: String = self
            .answers
            .iter()
            .map(|a| format!("<label><input type=\"radio\" name=\"{name}\" value=\"{a}\"> {a}</label>"))
            .collect();
        let say = lang.pick("说一句（可以不写）", "In your words (optional)");
        format!(
            "<fieldset aria-labelledby=\"i{n}\"><h2 id=\"i{n}\">{text}</h2><dl>{facts}</dl><div class=\"answer\">{answers}\
             <input type=\"text\" name=\"{name}\" aria-label=\"{say}\" placeholder=\"{say}\"></div></fieldset>\n"
        )
    }
}

impl Runs {
    /// Publish what the delivery `d` of `run`, about to be made, leaves unresolved. Nothing when it
    /// leaves nothing. The delivery is made whatever comes of it.
    // @project-doc docs/domains/20261209-artifacts.md#issues_page
    pub(super) fn publish_issues_page(&self, run: &Run, d: &Value) {
        let lang = run.hub.lang;
        let items = items(run, d);
        if items.is_empty() {
            return;
        }
        let before = self.k.db.events_of(&run.hub.id, EventKind::RunDelivered, 0);
        let n = janus_base::config::logged(before, "counting the deliveries").unwrap_or_default().len() + 1;
        let (gaps, wrong): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| i.gap);
        let known = lang.pick("已知缺口", "Known Gaps");
        let title = if wrong.is_empty() { known } else { lang.pick("没解决的问题", "Unresolved Problems") };
        let left = [Unfinished::of(d).words(lang), words_for_gaps(gaps.len(), lang)];
        let left = match left.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>() {
            left if left.is_empty() => String::new(),
            left => tr!(lang, "：{}", ": {}", left.join(lang.pick("，", " · "))),
        };
        let about = tr!(lang, "第 {n} 次交付{left}", "Delivery {n}{left}");
        let mut page = self.k.assets.issues_page.to_string();
        let mut listed: String = wrong.iter().enumerate().map(|(n, i)| i.html(lang, n + 1)).collect();
        if !gaps.is_empty() {
            let what = lang.pick(
                "做的人自己写明没做到、没查到或者估出来的地方。这些不算错，不影响合并；想补哪条就回哪条。",
                "What whoever did the work says is missing, was not found or is an estimate. None of it is wrong or holds the merge; answer the ones you want closed.",
            );
            let head = if wrong.is_empty() { String::new() } else { format!("<h1 class=\"part\">{known}</h1>\n") };
            listed.push_str(&format!("{head}<p class=\"muted\">{what}</p>\n"));
            listed.extend(gaps.iter().enumerate().map(|(n, i)| i.html(lang, wrong.len() + n + 1)));
        }
        // The list goes in last: what is written in it is never read as a place to fill.
        for (at, text) in [
            ("{{lang}}", lang.pick("zh-CN", "en")),
            ("{{title}}", title),
            ("{{form}}", title),
            ("{{about}}", &about),
            (
                "{{how}}",
                lang.pick(
                    "想说哪几条就回哪几条，也可以用右下角的「添加评论」点着写。点「加入评论」后，在右下角的「评论」里发给负责人。",
                    "Answer the ones you have something to say on, or pick a spot with Add comments at the bottom right. Once added, send them to the lead from Comments there.",
                ),
            ),
            ("{{add}}", lang.pick("加入评论", "Add to Comments")),
            ("{{clear}}", lang.pick("清空", "Clear")),
            ("{{items}}", &listed),
        ] {
            page = page.replace(at, text);
        }
        if let Err(why) = self.sessions.publish_issues_page(run, title, &about, page) {
            janus_base::config::log(format!("run {}: could not publish what is unresolved: {why}", run.hub.id));
        }
    }
}

/// What delivery `d` leaves unresolved or missing: its open issues, then the subtasks without a result.
fn items(run: &Run, d: &Value) -> Vec<Item> {
    let lang = run.hub.lang;
    let reason = lang.pick("负责人不改的理由", "Why the lead leaves it");
    let issues = list(&d["issues"]).iter().filter_map(|i| Issue::deserialize(i).ok()).map(|i| {
        let who = match i.kind {
            IssueKind::Fault => lang.pick("谁发现的", "Found by"),
            IssueKind::Gap => lang.pick("谁写明的", "Stated by"),
        };
        Item {
            gap: i.known_gap(),
            answers: match i.standing() {
                Standing::Known => [lang.pick("要补上", "Close it"), lang.pick("知道了", "Fine as it is")],
                Standing::Reworked => [lang.pick("还要改", "Fix it further"), lang.pick("可以了", "It is fine now")],
                Standing::Resolved | Standing::Accepted | Standing::Declined | Standing::Open => {
                    [lang.pick("要改", "Fix it"), lang.pick("可以不改", "Leave it")]
                }
            },
            name: format!("{} {}", i.id, one_line(&i.what, NAME_CHARS)),
            text: format!("{} {}", i.id, i.what),
            facts: [
                (i.standing() == Standing::Reworked)
                    .then(|| (lang.pick("现在", "Now"), Issue::reworked_words(lang).to_string())),
                Some((lang.pick("依据", "Basis"), i.basis)),
                Some((who, found_by(run, &i.by))),
                i.required.map(|r| (lang.pick("怎样算改好", "Fixed when"), r.how)),
                i.declined.map(|why| (reason, why)),
            ]
            .into_iter()
            .flatten()
            .collect(),
        }
    });
    let not_done = NotDone::of(d).into_iter().map(|n| Item {
        gap: false,
        name: n.words(lang),
        text: n.words(lang),
        facts: n.reason.into_iter().map(|why| (lang.pick("负责人的理由", "The lead's reason"), why)).collect(),
        answers: [lang.pick("要做", "Do it"), lang.pick("可以不做", "Leave it out")],
    });
    issues.chain(not_done).collect()
}

/// Whoever found an issue, as the person calls them.
fn found_by(run: &Run, id: &str) -> String {
    match Actor::of(id) {
        Actor::Janus => "Janus".into(),
        _ => run.hub.member_name(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was found is on the page as it was written, none of it read as HTML: not in the text, not in
    /// the name an answer goes under.
    #[test]
    fn what_was_found_is_text_on_the_page() {
        let what = "标题写成了 \"<script>alert(1)</script>\" & 没有转义";
        let item = Item {
            name: format!("I1 {what}"),
            text: format!("I1 {what}"),
            facts: vec![("依据", "<b>打开首页</b>".into())],
            answers: ["要改", "可以不改"],
            gap: false,
        };
        let page = item.html(Lang::Zh, 1);
        let safe = "I1 标题写成了 &quot;&lt;script&gt;alert(1)&lt;/script&gt;&quot; &amp; 没有转义";
        assert_eq!(page.matches(safe).count(), 4, "the heading, the two answers and the line: {page}");
        assert!(page.contains("<dd>&lt;b&gt;打开首页&lt;/b&gt;</dd>") && !page.contains("<script"), "{page}");
    }
}
