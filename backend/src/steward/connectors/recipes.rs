//! The presets' recipes: which read-only tools each calls on its own, and how what they answer
//! becomes items. Each reads narrowly by default and says why it left something aside (`Why`);
//! then the rules of what is never read decide (`privacy`), and only what they let through is
//! kept. The first collection goes a week back, at most 200; each later one from 30 minutes
//! before the newest item it has, the same thing kept once by its key.
//!
//! - GitHub: notifications (`list_notifications`), by why they came: mentions, reviews asked,
//!   assignments, threads taken part in; dependency updates from bots and CI that passed left
//!   aside.
//! - Gmail: conversations in the inbox's Primary category and those sent, over IMAP (`mail`).
//! - Notion: the pages recently viewed or edited (`notion-list-recent-pages`) and favorites,
//!   each read (`notion-fetch`); empty pages and templates left aside.
//! - Calendar, Reminders and Notes on this Mac, through `janus-apple` (`apple`).
// @project-doc docs/domains/20261202-steward.md#connectors

use super::{Connector, Preset, Read, apple, call, mail};
use crate::db::Item;
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::orchestrator::mcp_client::Backend;
use crate::steward::Source;
use crate::steward::privacy::{self, Never, Seen, Verdict};
use crate::util::now_ms;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

const DAY_MS: i64 = 24 * 3600 * 1000;
/// How far back the first collection and a preview go, and how much they take.
const FIRST_MS: i64 = 7 * DAY_MS;
const MOST: usize = 200;
/// How far before its newest item a later collection looks again: what changed meanwhile.
const AGAIN_MS: i64 = 30 * 60 * 1000;
/// How much of a text is kept.
pub(super) const TEXT: usize = 1500;
/// At most this many texts are read in one collection (Gmail's conversations, Notion's pages).
pub(super) const TEXTS_MAX: usize = 50;
/// How many of the recent Notion pages are read again each time, besides new ones.
const NOTION_AGAIN: usize = 10;
/// How long what was skipped is kept to show.
pub(super) const SKIPPED_MS: i64 = 7 * DAY_MS;

/// What a recipe runs for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    /// Collecting into items.
    Collect,
    /// Showing what collecting would bring in: a week back, no texts read but a few.
    Preview,
}

/// Why something a recipe found is left aside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "camelCase")]
pub enum Why {
    /// A kind the person did not turn on.
    Off { read: Read },
    /// A kind the person chose to skip.
    Rule { read: Read },
    /// It comes from another connector already.
    Duplicate { of: Preset },
    /// A rule of what is never read.
    Never { never: Never },
}

impl Why {
    /// The reason in a word or two, as the card counts them.
    pub fn label(&self, l: Lang) -> String {
        match self {
            Why::Off { read: Read::Watching } => tr!(l, "只是关注", "Only watching"),
            Why::Off { read } => read.label(l),
            Why::Rule { read: Read::SkipBots } => tr!(l, "机器人", "Bots"),
            Why::Rule { read: Read::SkipCi } => tr!(l, "CI 成功", "CI passed"),
            Why::Rule { read } => read.label(l),
            Why::Duplicate { of } => tr!(l, "和 {} 重复", "Also in {}", of.name(l)),
            Why::Never { never } => tr!(l, "永远不读 · {}", "Never read · {}", never.line(l)),
        }
    }

    /// What collecting this kind from now on is called; none once `c` collects it already, and
    /// none for a rule of what is never read, which is changed in the settings.
    pub fn allow_line(&self, c: &Connector, l: Lang) -> Option<String> {
        if self.allowed(c) {
            return None;
        }
        match self {
            Why::Off { read } => Some(tr!(l, "以后收「{}」", "Collect “{}” from now on", read.label(l))),
            Why::Rule { .. } => Some(tr!(l, "以后收这类", "Collect these from now on")),
            Why::Duplicate { .. } => Some(tr!(l, "两边都收", "Collect from both")),
            Why::Never { .. } => None,
        }
    }

    /// Whether `c` collects this kind from now on.
    fn allowed(&self, c: &Connector) -> bool {
        match self {
            Why::Off { read } => c.reads.contains(read),
            Why::Rule { read } => !c.reads.contains(read),
            Why::Duplicate { of } => c.both.contains(of),
            Why::Never { .. } => false,
        }
    }

    /// `c` changed so that this kind is collected from now on.
    pub fn allow(&self, c: &mut Connector) {
        match self {
            Why::Off { read } if !c.reads.contains(read) => c.reads.push(*read),
            Why::Rule { read } => c.reads.retain(|r| r != read),
            Why::Duplicate { of } if !c.both.contains(of) => c.both.push(*of),
            _ => {}
        }
    }
}

/// One thing a recipe found.
pub(crate) struct Found {
    pub key: String,
    pub title: String,
    pub body: String,
    pub at: i64,
    pub link: String,
    /// Its sender or author, for the rules.
    pub from: String,
    /// Who and where, in a few words, for the card (`王磊 · 主要`).
    pub meta: String,
    pub why: Option<Why>,
}

/// What a recipe reads through: an MCP server, a mail server, or `janus-apple`.
pub(crate) enum Via<'a> {
    Mcp(&'a Backend),
    Mail(mail::Account<'a>),
    Apple,
}

/// What the rules decided of what a recipe found.
pub(crate) enum Outcome {
    Keep(Item),
    Skip(Why),
}

/// Run `c`'s recipe for `source` through `via`.
pub(crate) async fn gather(app: &App, via: &Via<'_>, source: &Source, c: &Connector, span: Span) -> Result<Vec<Found>> {
    let now = now_ms();
    let known = if source.id.is_empty() { HashMap::new() } else { app.db.item_keys(&source.id)? };
    let since = match span {
        Span::Preview => now - FIRST_MS,
        Span::Collect => {
            app.db.latest_item_at(&source.id)?.map_or(now - FIRST_MS, |t| (t - AGAIN_MS).max(now - FIRST_MS))
        }
    };
    let others: Vec<Preset> = app
        .connector_sources()?
        .into_iter()
        .filter(|(s, _)| s.id != source.id && s.enabled)
        .map(|(_, c)| c.preset)
        .collect();
    let mut found = match (c.preset, via) {
        (Preset::Github, Via::Mcp(b)) => github(b, c, since).await?,
        (Preset::Gmail, Via::Mail(a)) => mail::gmail(app, a, c, since, &others, &known, span).await?,
        (Preset::Notion, Via::Mcp(b)) => notion(b, c, &known, span).await?,
        (Preset::Calendar | Preset::Reminders | Preset::Notes, Via::Apple) => {
            apple::gather(app, c, since, span).await?
        }
        (Preset::Custom, _) => vec![],
        _ => bail!("{} 的连接方式不对，重新登录一次", c.preset.name(app.language())),
    };
    found.sort_by_key(|f| std::cmp::Reverse(f.at));
    found.truncate(MOST);
    Ok(found)
}

/// The list in what a tool answered: the answer itself, or the first list of objects in it.
fn listed(v: &Value) -> Vec<Value> {
    if let Some(a) = v.as_array() {
        return a.clone();
    }
    for k in ["notifications", "threads", "results", "pages", "items", "data"] {
        if let Some(a) = v[k].as_array() {
            return a.clone();
        }
    }
    v.as_object()
        .and_then(|o| o.values().find_map(|x| x.as_array().filter(|a| a.iter().all(Value::is_object))))
        .cloned()
        .unwrap_or_default()
}

/// A time as a service writes it: milliseconds or seconds since 1970 (a number or digits),
/// RFC 3339, or an email's date (RFC 2822).
pub(crate) fn time_of(v: &Value) -> Option<i64> {
    let ms = |n: i64| if n > 100_000_000_000 { n } else { n * 1000 };
    if let Some(n) = v.as_i64() {
        return Some(ms(n));
    }
    let s = v.as_str()?.trim();
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse().ok().map(ms);
    }
    if let Ok(t) = s.parse::<jiff::Timestamp>() {
        return Some(t.as_millisecond());
    }
    jiff::fmt::rfc2822::parse(s).ok().map(|z| z.timestamp().as_millisecond())
}

fn iso(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).map(|t| t.to_string()).unwrap_or_default()
}

/// A dependency update a bot opened, by how they title them.
fn from_a_bot(title: &str) -> bool {
    let t = title.to_lowercase();
    ["bump ", "chore(deps", "build(deps", "update dependency", "update rust crate", "[snyk]", "lock file maintenance"]
        .iter()
        .any(|p| t.starts_with(p) || t.contains(&format!(" {p}")))
}

/// The page a notification's API address is about, on github.com.
fn github_link(api: &str, repo: &str) -> String {
    let path = api.trim_start_matches("https://api.github.com/repos/");
    if path != api && !path.is_empty() {
        return format!("https://github.com/{}", path.replace("/pulls/", "/pull/"));
    }
    if repo.is_empty() { "https://github.com/notifications".into() } else { format!("https://github.com/{repo}") }
}

async fn github(b: &Backend, c: &Connector, since: i64) -> Result<Vec<Found>> {
    let mut out = vec![];
    for page in 1..=4 {
        let args = json!({ "filter": "include_read_notifications", "since": iso(since), "perPage": 50, "page": page });
        let list = listed(&call(b, "list_notifications", args).await?);
        for n in &list {
            let reason = n["reason"].as_str().unwrap_or_default();
            let title = n["subject"]["title"].as_str().unwrap_or_default().to_string();
            let repo = n["repository"]["full_name"].as_str().unwrap_or_default().to_string();
            let read = match reason {
                "mention" | "team_mention" => Read::Mentions,
                "review_requested" => Read::Reviews,
                "assign" => Read::Assigned,
                "subscribed" => Read::Watching,
                _ => Read::Participating,
            };
            let why = if reason == "ci_activity" {
                (c.reads.contains(&Read::SkipCi) && !title.to_lowercase().contains("fail"))
                    .then_some(Why::Rule { read: Read::SkipCi })
            } else if !c.reads.contains(&read) {
                Some(Why::Off { read })
            } else if c.reads.contains(&Read::SkipBots) && from_a_bot(&title) {
                Some(Why::Rule { read: Read::SkipBots })
            } else {
                None
            };
            let kind = n["subject"]["type"].as_str().unwrap_or_default();
            out.push(Found {
                key: n["id"].as_str().map(str::to_string).unwrap_or_else(|| n["id"].to_string()),
                body: format!("{repo} · {reason} · {kind}"),
                at: time_of(&n["updated_at"]).unwrap_or_else(now_ms),
                link: github_link(n["subject"]["url"].as_str().unwrap_or_default(), &repo),
                from: repo.clone(),
                meta: repo,
                title,
                why,
            });
        }
        if list.len() < 50 {
            break;
        }
    }
    Ok(out)
}

async fn notion(b: &Backend, c: &Connector, known: &HashMap<String, i64>, span: Span) -> Result<Vec<Found>> {
    let mut pages: Vec<Value> = vec![];
    if c.reads.contains(&Read::Recent) {
        pages.extend(listed(&call(b, "notion-list-recent-pages", json!({ "limit": 50 })).await?));
    }
    if c.reads.contains(&Read::Favorites) {
        pages.extend(listed(&call(b, "notion-list-favorite-pages", json!({})).await?));
    }
    let mut seen = std::collections::HashSet::new();
    pages.retain(|p| {
        p["type"].as_str().is_none_or(|t| t == "page")
            && p["url"].as_str().or(p["id"].as_str()).is_some_and(|u| seen.insert(u.to_string()))
    });
    // A page known is read again only among the most recent; one not yet known, always.
    let first = known.is_empty();
    let budget = match span {
        Span::Preview => NOTION_AGAIN,
        Span::Collect => TEXTS_MAX,
    };
    let mut out = vec![];
    for (i, p) in pages.iter().enumerate() {
        if out.len() >= budget {
            break;
        }
        let url = p["url"].as_str().or(p["id"].as_str()).unwrap_or_default().to_string();
        if !first && i >= NOTION_AGAIN && known.contains_key(&url) {
            continue;
        }
        let Ok(page) = call(b, "notion-fetch", json!({ "id": url })).await else { continue };
        let text = match &page {
            Value::String(s) => s.clone(),
            v => ["text", "content", "markdown"]
                .iter()
                .find_map(|k| v[*k].as_str().map(str::to_string))
                .unwrap_or_default(),
        };
        let title = page["title"].as_str().or(p["title"].as_str()).unwrap_or_default().to_string();
        let at = ["page_last_edited_at", "last_edited_time"]
            .iter()
            .find_map(|k| time_of(&page[*k]))
            .or_else(|| known.get(&url).copied())
            .unwrap_or_else(now_ms);
        let empty =
            text.trim().chars().count() < 20 || title.to_lowercase().contains("template") || title.contains("模板");
        out.push(Found {
            why: (c.reads.contains(&Read::SkipEmpty) && empty).then_some(Why::Rule { read: Read::SkipEmpty }),
            body: crate::text::clip(&text, TEXT),
            meta: page["path"].as_str().map(|s| crate::text::one_line(s, 60)).unwrap_or_default(),
            from: String::new(),
            link: url.clone(),
            key: url,
            title,
            at,
        });
    }
    Ok(out)
}

impl App {
    /// What the rules make of what `c`'s recipe found for `source`: each kept as an item (only its
    /// title, numbers masked, when it holds a card or ID number; only who and the title when the
    /// person asked for titles only), or left aside and why.
    pub(crate) fn sort_out(&self, source: &str, c: &Connector, found: Vec<Found>) -> Result<Vec<(Found, Outcome)>> {
        let s = self.steward_settings()?;
        Ok(found
            .into_iter()
            .map(|f| {
                let outcome = match &f.why {
                    Some(w) => Outcome::Skip(w.clone()),
                    None => match privacy::judge(
                        &s.never_off,
                        &s.never,
                        &Seen { title: &f.title, body: &f.body, from: &f.from },
                    ) {
                        Verdict::Never(n) => Outcome::Skip(Why::Never { never: n }),
                        v => {
                            let (title, whole) = match v {
                                Verdict::TitleOnly(t) => (t, false),
                                _ => (f.title.clone(), !c.titles_only),
                            };
                            let body = if whole { f.body.clone() } else { f.meta.clone() };
                            Outcome::Keep(Item {
                                id: crate::util::new_id("i"),
                                source: source.to_string(),
                                key: f.key.clone(),
                                title,
                                body,
                                at: f.at,
                                link: f.link.clone(),
                            })
                        }
                    },
                };
                (f, outcome)
            })
            .collect())
    }

    /// Keep what the rules let through as `source`'s items and note what they left aside; what was
    /// left aside more than a week ago goes. How many items are new or changed.
    pub(crate) fn keep_found(&self, source: &Source, c: &Connector, found: Vec<Found>) -> Result<usize> {
        let sorted = self.sort_out(&source.id, c, found)?;
        let mut items = vec![];
        let mut skipped = vec![];
        for (f, o) in sorted {
            match o {
                Outcome::Keep(item) => items.push(item),
                Outcome::Skip(why) => skipped.push(crate::db::Skipped {
                    key: f.key,
                    title: privacy::mask_numbers(&f.title),
                    who: f.meta,
                    why: serde_json::to_value(&why)?,
                    at: f.at,
                }),
            }
        }
        let new = self.db.put_items(&source.id, items.iter())?;
        self.db.put_skipped(&source.id, &skipped)?;
        self.db.expire_skipped(now_ms() - SKIPPED_MS)?;
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_as_services_write_them() {
        assert_eq!(time_of(&json!(1765000000000i64)), Some(1765000000000));
        assert_eq!(time_of(&json!("1765000000")), Some(1765000000000));
        assert_eq!(time_of(&json!("2026-12-06T09:12:00Z")), Some(1796548320000));
        assert_eq!(time_of(&json!("Sun, 6 Dec 2026 09:12:00 +0000")), Some(1796548320000));
        assert_eq!(time_of(&json!("yesterday")), None);
    }

    #[test]
    fn a_notifications_page_is_its_github_page() {
        let pr = github_link("https://api.github.com/repos/acme/shop/pulls/482", "acme/shop");
        assert_eq!(pr, "https://github.com/acme/shop/pull/482");
        assert_eq!(github_link("", "acme/shop"), "https://github.com/acme/shop");
    }

    #[test]
    fn bots_are_told_apart() {
        assert!(from_a_bot("Bump serde from 1.0.1 to 1.0.2"));
        assert!(from_a_bot("chore(deps): update rust crate tokio"));
        assert!(!from_a_bot("Fix race in session pool"));
    }

    #[test]
    fn allowing_a_kind_changes_the_connector() {
        let mut c: Connector = serde_json::from_value(json!({
            "preset": "gmail", "url": "", "transport": "imap", "login": "password", "header": "",
            "uses": "collect", "tools": [], "known": [], "readOnly": [], "account": "", "me": [],
            "reads": ["primary", "sent"], "titlesOnly": false, "both": [], "signedAt": 0
        }))
        .unwrap();
        Why::Off { read: Read::Promotions }.allow(&mut c);
        Why::Duplicate { of: Preset::Github }.allow(&mut c);
        assert!(c.reads.contains(&Read::Promotions));
        assert_eq!(c.both, vec![Preset::Github]);
        let mut n = c.clone();
        n.reads = vec![Read::Recent, Read::SkipEmpty];
        Why::Rule { read: Read::SkipEmpty }.allow(&mut n);
        assert_eq!(n.reads, vec![Read::Recent]);
        // The reason round-trips as stored.
        let w = Why::Never { never: Never::Builtin { builtin: crate::steward::Builtin::Codes } };
        assert_eq!(serde_json::from_value::<Why>(serde_json::to_value(&w).unwrap()).unwrap(), w);
    }
}
