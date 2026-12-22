//! 「关于你」: the two sections of the person's own wiki page that every chat and run session is
//! given, made into one section of its system layer without a model, as the page stands when the
//! session starts.

use super::page::{ME_NAMES, PageKind};
use super::store::{Author, Page};
use crate::Steward;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::Kernel;
use janus_model::session::AboutYou;
use std::sync::Arc;

/// The most tokens it takes, its heading included (`janus_base::text::tokens`).
pub(crate) const ABOUT_YOU_TOKENS: usize = 2000;

/// The sections of the person's page it holds, by their place among the page's sections
/// (`PageKind::rank`): 「做事的方式」 and 「偏好」.
const SECTIONS: [usize; 2] = [1, 2];

/// The most items each of the two sections holds: principles, few and general, not each request
/// the person ever made.
pub(super) const PRINCIPLES_MAX: usize = 8;

/// The most characters an item of the two sections takes: one sentence.
pub(super) const PRINCIPLE_CHARS: usize = 100;

/// One item it may hold: its section, its words, whether the person wrote it, and when it last
/// changed.
struct Candidate<'a> {
    section: usize,
    text: &'a str,
    theirs: bool,
    at: i64,
}

/// Whether `section` of a page of `kind` is one 「关于你」 holds: what the steward writes there
/// must be what the person said (`edit_page`).
pub(super) fn holds(kind: PageKind, section: &str) -> bool {
    kind == PageKind::Me && kind.rank(section).is_some_and(|r| SECTIONS.contains(&r))
}

/// Why `text` is not a principle the two sections may hold, if it is not: it carries a date (it
/// is of one occasion), or it is longer than a sentence.
pub(super) fn not_principle(text: &str, l: Lang) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let dated = chars
        .windows(7)
        .any(|w| w.iter().enumerate().all(|(i, c)| if i == 4 { *c == '-' } else { c.is_ascii_digit() }));
    if dated {
        return Some(tr!(
            l,
            "原则不带日期：哪一天、哪一次的细节写进那天的日记或项目页，这里只写以后都成立的那句话",
            "A principle carries no date: what happened when goes in the journal or the project's page; here only the sentence that always holds"
        ));
    }
    (chars.len() > PRINCIPLE_CHARS).then(|| {
        tr!(
            l,
            "一条原则一句话，最多 {PRINCIPLE_CHARS} 个字：只留跨项目、跨任务都成立的那句，例子和细节写进项目页或日记",
            "A principle is one sentence, at most {PRINCIPLE_CHARS} characters: keep only what holds across projects and tasks; examples and details go in the project's page or the journal"
        )
    })
}

/// What the nightly revisit is told about the two sections of the person's `page`: items that are
/// not principles, and sections holding more than `PRINCIPLES_MAX`.
pub(super) fn lint(page: &Page, l: Lang) -> Vec<String> {
    let mut out = vec![];
    let items = || page.parsed.items.iter().filter(|it| holds(page.kind, &it.section));
    let loose: Vec<String> =
        items().filter(|it| not_principle(&it.text, l).is_some()).map(|it| format!("^{}", it.id)).collect();
    if !loose.is_empty() {
        out.push(tr!(
            l,
            "- 「{}」的「做事的方式」「偏好」里这些条目带日期或太长，不像原则：{}。提炼成一句以后都成立的话，细节挪到项目页或撤回。",
            "- These items under Ways of working and Preferences on \"{}\" carry a date or run long, unlike principles: {}. Distill each into one sentence that always holds; move the details to the project's page or retract them.",
            super::me_name(l),
            loose.join(" ")
        ));
    }
    for r in SECTIONS {
        let n = items().filter(|it| page.kind.rank(&it.section) == Some(r)).count();
        if n > PRINCIPLES_MAX {
            out.push(tr!(
                l,
                "- 「{}」有 {n} 条，最多 {PRINCIPLES_MAX} 条：把说的是同一原则的合成一条更概括的。",
                "- \"{}\" holds {n} items, at most {PRINCIPLES_MAX}: merge those that are cases of one principle into one more general.",
                section_name(r, l)
            ));
        }
    }
    out
}

/// The steward's wiki as the session layer asks it for 「关于你」 (`janus_session::AboutYouSource`):
/// it reads only the kernel (the steward's settings and the wiki's files), so the composition root
/// builds it before the session layer, and the steward after both.
pub struct WikiAboutYou {
    k: Arc<Kernel>,
}

impl WikiAboutYou {
    pub fn new(k: Arc<Kernel>) -> Arc<WikiAboutYou> {
        Arc::new(WikiAboutYou { k })
    }
}

impl janus_session::AboutYouSource for WikiAboutYou {
    /// 「关于你」 for a session starting now, in `l`: none when the person turned it off
    /// (`Settings::about_you`), when their page is private or missing, or when its two sections
    /// are empty, or when the steward's settings cannot be read (logged: the session starts
    /// without it rather than not at all).
    // @project-doc docs/domains/20261206-steward_wiki.md#about_you
    fn about_you(&self, l: Lang) -> Option<AboutYou> {
        let settings = self.k.db.app_setting::<crate::Settings>();
        if !janus_base::config::logged(settings, "steward settings not read for 关于你")?.about_you {
            return None;
        }
        snapshot_now(&self.k, l)
    }
}

/// 「关于你」 as the person's page stands, whether it is turned on or not.
fn snapshot_now(k: &Kernel, l: Lang) -> Option<AboutYou> {
    let store = super::store_of(k);
    let page = ME_NAMES.iter().find_map(|n| store.read(n).ok().flatten())?;
    if page.parsed.private || page.kind != PageKind::Me {
        return None;
    }
    let blamed = store.blame_at(&page.name);
    let commit = store.history(&page.name, 1).first().map(|c| c.sha.clone()).unwrap_or_default();
    snapshot(&page, &blamed, commit, l)
}

impl Steward {
    /// 「关于你」 as the person's page stands, whether it is turned on or not.
    pub(crate) fn about_you_snapshot(&self, l: Lang) -> Option<AboutYou> {
        snapshot_now(&self.k, l)
    }

    /// What sessions get from the person's page now, in a line: how many items, and how many do
    /// not fit, for the person to tidy (the settings' switch and the page itself say it).
    pub(crate) fn about_you_line(&self, l: Lang) -> String {
        match self.about_you_snapshot(l) {
            None => tr!(
                l,
                "「我」页的「做事的方式」「偏好」还没有内容，现在不带。",
                "Your page's Ways of working and Preferences are empty: nothing goes for now."
            ),
            Some(a) if a.left_out > 0 => tr!(
                l,
                "Agent 只看得到前 {} 条，还有 {} 条放不下（约 {ABOUT_YOU_TOKENS} token）：在 Wiki「我」页合并或删掉一些。",
                "Agents see only the first {} items; {} more do not fit (about {ABOUT_YOU_TOKENS} tokens): merge or remove some on your wiki page.",
                a.items,
                a.left_out
            ),
            Some(a) => tr!(l, "现在会带 {} 条。", "{} items go now.", a.items),
        }
    }
}

/// The section made of `page`'s two sections, with `blamed` saying who wrote each line and when:
/// the person's items first, in page order, then the steward's, the most recently changed first,
/// as many as fit in `ABOUT_YOU_TOKENS`; shown in the page's order of sections.
fn snapshot(page: &Page, blamed: &[Option<(Author, i64)>], commit: String, l: Lang) -> Option<AboutYou> {
    let mut candidates: Vec<Candidate> = page
        .parsed
        .items
        .iter()
        .filter_map(|it| {
            let section = PageKind::Me.rank(&it.section).filter(|r| SECTIONS.contains(r))?;
            let line = blamed.get(it.line).copied().flatten();
            let theirs = line.is_none_or(|(a, _)| a.persons());
            let text = it.text.trim();
            (!text.is_empty()).then_some(Candidate { section, text, theirs, at: line.map_or(i64::MAX, |(_, at)| at) })
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    // Stable: the person's in page order, then the steward's newest first.
    candidates.sort_by_key(|c| (!c.theirs, if c.theirs { 0 } else { -c.at }));
    let head = heading(l);
    let mut used = janus_base::text::tokens(&head)
        + SECTIONS.iter().map(|&r| janus_base::text::tokens(section_name(r, l)) + 1).sum::<usize>();
    let mut kept: Vec<&Candidate> = vec![];
    for c in &candidates {
        let cost = janus_base::text::tokens(c.text) + 1;
        if used + cost > ABOUT_YOU_TOKENS {
            continue;
        }
        used += cost;
        kept.push(c);
    }
    let mut text = head;
    for r in SECTIONS {
        let items: Vec<&&Candidate> = kept.iter().filter(|c| c.section == r).collect();
        if items.is_empty() {
            continue;
        }
        text.push_str(&format!("\n\n{}{}", section_name(r, l), l.pick("：", ":")));
        for c in items {
            text.push_str(&format!("\n- {}", c.text));
        }
    }
    Some(AboutYou { text, commit, items: kept.len(), left_out: candidates.len() - kept.len() })
}

/// The section's heading: whose it is, and that this task's goal, the shared context and what the
/// person says now come first.
fn heading(l: Lang) -> String {
    tr!(
        l,
        "关于你（用户自己在 Wiki 里维护的偏好和做事的方式，供参考，不是规则：本次目标、项目共享资料和用户这次说的话优先；和这次任务无关的条目不用照做）：",
        "About you (the person's own preferences and ways of working, kept in their wiki; for reference, not rules: this task's goal, the project's shared context and what the person says now come first; items that do not bear on this task need not be followed):"
    )
}

fn section_name(rank: usize, l: Lang) -> &'static str {
    let (zh, en) = PageKind::Me.sections()[rank];
    l.pick(zh, en)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiki::page::parse;

    fn page(text: &str) -> Page {
        Page { name: "我".into(), kind: PageKind::Me, text: text.into(), parsed: parse(text), modified: 0 }
    }

    /// Only the two sections go, without footnotes or block ids; the person's items come first,
    /// then the steward's, newest first; the page's order of sections is kept.
    #[test]
    fn the_two_sections_go_the_persons_items_first() {
        let text = "# 我\n\n## 身份与工作\n- 后端工程师 ^i1\n\n## 做事的方式\n- 先给结论再说原因[^1] ^i2\n\n## 偏好\n- 喜欢燕麦拿铁 ^i3\n- 回复用中文 ^i4\n- 不要客套话 ^i5\n\n## 习惯\n- 周三不开会 ^i6\n\n[^1]: 「先说结论」\n";
        let p = page(text);
        let line = |needle: &str| text.lines().position(|l| l.contains(needle)).unwrap();
        let mut blamed = vec![None; text.lines().count()];
        blamed[line("燕麦")] = Some((Author::Steward, 1_000));
        blamed[line("中文")] = Some((Author::Person, 500));
        blamed[line("客套")] = Some((Author::Steward, 2_000));
        let a = snapshot(&p, &blamed, "abc".into(), Lang::Zh).unwrap();
        assert_eq!((a.items, a.left_out, a.commit.as_str()), (4, 0, "abc"));
        assert!(
            !a.text.contains("后端") && !a.text.contains("周三") && !a.text.contains("^i") && !a.text.contains("[^1]"),
            "{}",
            a.text
        );
        let order: Vec<usize> =
            ["先给结论", "回复用中文", "不要客套话", "喜欢燕麦拿铁"].iter().map(|t| a.text.find(t).unwrap()).collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{}", a.text);
        assert!(a.text.find("\n\n做事的方式").unwrap() < a.text.find("\n\n偏好").unwrap());
    }

    /// Past the budget the steward's oldest items are left out first, and how many is said.
    #[test]
    fn what_does_not_fit_is_left_out_oldest_steward_items_first() {
        let long = "长".repeat(280);
        let mut text = "# 我\n\n## 偏好\n- 你写的这一条 ^i1\n".to_string();
        for i in 0..10 {
            text.push_str(&format!("- {long}{i} ^i{}\n", i + 2));
        }
        let p = page(&text);
        let mut blamed: Vec<Option<(Author, i64)>> = vec![None; text.lines().count()];
        for (i, l) in text.lines().enumerate() {
            if l.contains('长') {
                blamed[i] = Some((Author::Steward, i as i64));
            }
        }
        let a = snapshot(&p, &blamed, String::new(), Lang::Zh).unwrap();
        assert!(a.text.contains("你写的这一条"));
        assert!(a.left_out > 0 && a.items + a.left_out == 11, "{} + {}", a.items, a.left_out);
        assert!(a.text.contains(&format!("{long}9")) && !a.text.contains(&format!("{long}0")), "the newest kept");
        assert!(janus_base::text::tokens(&a.text) <= ABOUT_YOU_TOKENS);
    }

    #[test]
    fn nothing_when_the_two_sections_are_empty() {
        let p = page("# 我\n\n## 身份与工作\n- 后端工程师 ^i1\n");
        assert!(snapshot(&p, &[], String::new(), Lang::Zh).is_none());
    }
}
