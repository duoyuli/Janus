//! The sessions kept, as the app shows them on the sessions source's card: how many there are, how far
//! a read is, and the list the person searches and deletes from.

use super::db::{self, Session};
use super::lookup::folder_name;
use crate::Steward;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::search;
use janus_base::text::one_line;
use janus_base::{here, tr};
use serde_json::{Value, json};

/// How many sessions a page of the list has.
const PAGE: usize = 30;

impl Steward {
    /// How the sessions source's card tells of what is kept: how many sessions, and how many the
    /// read under way has left.
    pub(crate) fn sessions_card(&self, l: Lang) -> Result<Value> {
        let kept = self.sessions_db(|conn| db::count(conn));
        let left = self.sessions_left();
        let count = kept.as_ref().ok().copied().flatten().unwrap_or(0);
        let line = match (count, left) {
            // Said here alone: the rest of the steward does not need them.
            _ if kept.is_err() => tr!(
                l,
                "存下的会话打不开，查不到以前的会话：{:#}",
                "The sessions kept cannot be opened, so earlier ones cannot be looked up: {:#}",
                kept.unwrap_err()
            ),
            (0, 0) => tr!(l, "还没有存下会话", "No sessions kept yet"),
            (_, 0) => tr!(l, "存了 {count} 个会话", "{count} sessions kept"),
            _ => tr!(l, "存了 {count} 个会话，还有 {left} 个在读", "{count} sessions kept, {left} still being read"),
        };
        Ok(json!({
            "count": count,
            "line": line,
            "note": here!(
                l,
                "整个会话都存在这台 Mac 上，包括 Agent 的回答和工具记录；你问起以前的事时，管家从里面查，查到的内容发给你选的模型。",
                "Whole sessions are kept on this Mac, agents' answers and tool records included. When you ask about earlier work, the steward looks it up there, and what it finds goes to your model."
            ),
        }))
    }

    /// The first `most` of the sessions kept (`GET /api/steward/sessions`), a page of them when it is 0, the latest
    /// first: of all, or of those whose words, title, project or agent match `words`.
    pub fn sessions_page(&self, words: &str, most: usize, l: Lang) -> Result<Value> {
        let range = (0, i64::MAX);
        let words = words.trim();
        let most = if most == 0 { PAGE } else { most };
        let all = self
            .sessions_db(|conn| {
                if words.is_empty() {
                    return db::latest(conn, range, most.saturating_add(1));
                }
                let mut all = db::latest(conn, range, usize::MAX >> 1)?;
                let said: std::collections::HashSet<i64> =
                    db::find(conn, words, None, range, 2000)?.into_iter().map(|h| h.0).collect();
                let docs: Vec<Vec<(f64, &str)>> = all
                    .iter()
                    .map(|s| vec![(search::TITLE, &*s.title), (search::HOOK, &*s.project), (search::BODY, &*s.agent)])
                    .collect();
                let named: std::collections::HashSet<usize> =
                    search::rank(words, &docs).into_iter().map(|r| r.0).collect();
                let mut i = 0;
                all.retain(|s| {
                    i += 1;
                    named.contains(&(i - 1)) || said.contains(&s.n)
                });
                Ok(all)
            })?
            .unwrap_or_default();
        let clock = self.k.clock();
        let row = |s: &Session| {
            let title = one_line(&s.title, 120);
            let of = [s.agent.as_str(), folder_name(&s.project), &clock.date_time(s.last, l)]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            json!({
                "n": s.n,
                "title": if title.is_empty() { tr!(l, "没有标题", "Untitled") } else { title },
                "sub": of,
            })
        };
        let rows: Vec<Value> = all.iter().take(most).map(row).collect();
        let empty = rows.is_empty().then(|| match words {
            "" => tr!(l, "还没有存下会话", "No sessions kept yet"),
            _ => tr!(l, "没有找到", "Nothing found"),
        });
        Ok(json!({ "rows": rows, "next": (all.len() > most).then(|| most + PAGE), "empty": empty }))
    }
}
