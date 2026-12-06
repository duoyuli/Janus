//! The steward's data, called the assistant's (`assistant_*`, `data/assistant`) until version 53.

use anyhow::Result;
use rusqlite::Transaction;
use std::path::Path;

/// Version 44: each message of the conversation says where it was said (`via`, the app for every
/// one before).
pub fn messages_say_where(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "assistant_messages", &[("via", "TEXT NOT NULL DEFAULT 'app'")])
}

/// Version 47: each message of the conversation says which pictures came with it (none for every
/// one before).
pub fn messages_say_their_pictures(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "assistant_messages", &[("images", "TEXT NOT NULL DEFAULT '[]'")])
}

/// Version 52: each todo becomes a follow-up (no team, page or run), and the todos' table goes.
pub fn todos_become_follow_ups(tx: &Transaction) -> Result<usize> {
    let had: bool = tx.query_row(
        "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'assistant_todos'",
        [],
        |r| r.get(0),
    )?;
    if !had {
        return Ok(0);
    }
    let n = tx.execute(
        "INSERT OR IGNORE INTO assistant_follow_ups (id, text, due, done_at, created_at)
         SELECT id, text, due, done_at, created_at FROM assistant_todos",
        [],
    )?;
    tx.execute_batch("DROP TABLE assistant_todos;")?;
    Ok(n)
}

/// Version 53: the assistant is the steward. Its tables and their indexes, its settings and
/// sources, the runs it passed on and their events take the new name.
pub fn assistant_becomes_steward(tx: &Transaction) -> Result<usize> {
    let named = |kind: &str| -> Result<Vec<(String, Option<String>)>> {
        Ok(tx
            .prepare("SELECT name, sql FROM sqlite_master WHERE type = ?1 AND name LIKE 'assistant\\_%' ESCAPE '\\' ORDER BY name")?
            .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let tables = named("table")?;
    let indexes = named("index")?;
    for (name, _) in &indexes {
        tx.execute_batch(&format!("DROP INDEX \"{name}\";"))?;
    }
    for (name, _) in &tables {
        let new = name.replacen("assistant_", "steward_", 1);
        let there: bool =
            tx.query_row("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?1", [&new], |r| {
                r.get(0)
            })?;
        // Run again on a database that has both (its version set back), the rows join the new table,
        // column by column: a later version may have added columns to it.
        if there {
            let columns: Vec<String> = tx
                .prepare(&format!("SELECT name FROM pragma_table_info('{name}')"))?
                .query_map([], |r| r.get::<_, String>(0))?
                .map(|c| c.map(|c| format!("\"{c}\"")))
                .collect::<rusqlite::Result<_>>()?;
            let columns = columns.join(", ");
            tx.execute_batch(&format!(
                "INSERT OR IGNORE INTO \"{new}\" ({columns}) SELECT {columns} FROM \"{name}\"; DROP TABLE \"{name}\";"
            ))?;
        } else {
            tx.execute_batch(&format!("ALTER TABLE \"{name}\" RENAME TO \"{new}\";"))?;
        }
    }
    for (_, sql) in &indexes {
        if let Some(sql) = sql {
            let sql = sql.replace("assistant_", "steward_");
            let sql = sql.replacen("CREATE INDEX ", "CREATE INDEX IF NOT EXISTS ", 1);
            tx.execute_batch(&sql.replacen("CREATE UNIQUE INDEX ", "CREATE UNIQUE INDEX IF NOT EXISTS ", 1))?;
        }
    }
    let mut changed = tables.len();
    changed += tx.execute(
        "UPDATE OR REPLACE configs SET kind = 'steward', id = CASE id WHEN 'assistant' THEN 'steward' ELSE id END
         WHERE kind = 'assistant'",
        [],
    )?;
    changed +=
        tx.execute("UPDATE OR REPLACE configs SET kind = 'steward_source' WHERE kind = 'assistant_source'", [])?;
    changed += tx.execute(
        "UPDATE runs SET origin = 'steward',
             dispatch_key = CASE WHEN dispatch_key LIKE 'assistant:%' THEN 'steward:' || substr(dispatch_key, 11) ELSE dispatch_key END
         WHERE origin = 'assistant'",
        [],
    )?;
    changed += tx.execute("UPDATE events SET actor = 'steward' WHERE actor = 'assistant'", [])?;
    changed += tx.execute(
        "UPDATE events SET data = json_set(data, '$.origin.kind', 'steward')
         WHERE data IS NOT NULL AND json_valid(data) AND json_extract(data, '$.origin.kind') = 'assistant'",
        [],
    )?;
    Ok(changed)
}

/// Version 53: the steward's files leave `assistant` for `steward` (its wiki and pictures, its
/// key and WeChat token, its log); its sidecar is installed again under the new name.
pub fn assistant_files_become_steward(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    // The dry run looks at a copy of the database only; there is nothing to move.
    let Some(home) = home else { return Ok(0) };
    // The paths as they are at version 53.
    let at = |p: &str| home.join(p);
    let mut plan = super::super::relocate::Relocation::default();
    plan.mv(at("data/assistant"), at("data/steward"));
    plan.mv(at("data/secrets/assistant"), at("data/secrets/steward"));
    plan.mv(at("logs/assistant.log"), at("logs/steward.log"));
    plan.drop(at("cache/assistant"));
    plan.drop(at("tmp/assistant"));
    plan.apply(tx, home, &[], &[])
}

/// Version 54: the wiki's pages go into a folder for their kind (人, 组织, 项目, 主题; the person's
/// own page stays at the top as 「我」, a page of no kind stays at the top too), their `kind:`
/// line goes, and Janus writes `index.md`; one commit as the steward's, after the person's own
/// changes not committed yet are committed as theirs. The pages the steward changed and the
/// person has not opened are kept from now on (`steward_wiki_marks`, none before).
pub fn wiki_into_folders(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    use crate::lang::Lang;
    use crate::steward::wiki::page::{self, PageKind};
    use crate::steward::wiki::store::{Author, Store};
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS steward_wiki_marks (page TEXT PRIMARY KEY, changed_at INTEGER NOT NULL, seen_at INTEGER);",
    )?;
    let Some(home) = home else { return Ok(0) };
    let dir = home.join("data/steward/wiki");
    if !dir.join(".git").is_dir() {
        return Ok(0);
    }
    let lang = tx
        .query_row(
            "SELECT json_extract(data, '$.language') FROM configs WHERE kind = 'language' AND id = 'app'",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .and_then(|l| Lang::parse(&l))
        .unwrap_or_default();
    let store = Store::new(dir.clone(), lang);
    let pending: Vec<String> = store.pending().into_iter().map(|(n, _)| format!("{n}.md")).collect();
    if !pending.is_empty() {
        let paths: Vec<&str> = pending.iter().map(String::as_str).collect();
        store.commit(&paths, Author::Person, lang.pick("你改了这些页", "You changed these pages"))?;
    }
    let me = lang.pick("我", "Me");
    let mut changed = 0;
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    for file in files {
        let Some(stem) = file.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
        if page::RESERVED.contains(&stem.as_str()) {
            continue;
        }
        let was = std::fs::read_to_string(&file)?;
        let (kind, text) = without_kind(&was);
        let kind = match kind.as_str() {
            "me" => PageKind::Me,
            "person" => PageKind::Person,
            "org" => PageKind::Org,
            "project" => PageKind::Project,
            "topic" => PageKind::Topic,
            _ => PageKind::Other,
        };
        let name = match kind {
            PageKind::Me if !page::ME_NAMES.contains(&stem.as_str()) && !dir.join(format!("{me}.md")).exists() => {
                // The person's own page is 「我」 now: what named the old one names the new.
                for table in ["steward_suggestions", "steward_follow_ups"] {
                    tx.execute(&format!("UPDATE {table} SET page = ?1 WHERE page = ?2"), [me, stem.as_str()])?;
                }
                me.to_string()
            }
            PageKind::Me | PageKind::Other => stem.clone(),
            _ => store.place(kind, &stem),
        };
        let target = dir.join(format!("{name}.md"));
        if (target != file && target.exists()) || (target == file && text == was) {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, text)?;
        if target != file {
            std::fs::remove_file(&file)?;
        }
        changed += 1;
    }
    store.commit(
        &[],
        Author::Steward,
        lang.pick("把页按种类放进文件夹，写了索引", "Put the pages in a folder for their kind, and wrote the index"),
    )?;
    Ok(changed)
}

/// A page's `kind:` line taken out of its front matter (the front matter too when nothing else is
/// left in it): the kind, and the text without it.
fn without_kind(text: &str) -> (String, String) {
    let lines: Vec<&str> = text.lines().collect();
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return (String::new(), text.to_string());
    }
    let Some(end) = lines.iter().skip(1).position(|l| l.trim_end() == "---").map(|e| e + 1) else {
        return (String::new(), text.to_string());
    };
    let mut kind = String::new();
    let kept: Vec<&str> = lines[1..end]
        .iter()
        .filter(|l| match l.split_once(':') {
            Some((k, v)) if k.trim() == "kind" => {
                kind = v.trim().trim_matches(['"', '\'']).to_string();
                false
            }
            _ => true,
        })
        .copied()
        .collect();
    let mut out: Vec<&str> = vec![];
    if !kept.is_empty() {
        out.push("---");
        out.extend(kept);
        out.push("---");
    }
    out.extend(&lines[end + 1..]);
    let mut text = out.join("\n");
    text.push('\n');
    (kind, text)
}

/// Version 56: a suggestion names its page by its path (`人/张三`), not its title, so two pages of
/// one title (made in the person's editor) are told apart. A page no longer there keeps the title.
pub fn suggestions_name_pages_by_path(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    use crate::steward::wiki::store::Store;
    let Some(home) = home else { return Ok(0) };
    let dir = home.join("data/steward/wiki");
    if !dir.join(".git").is_dir() {
        return Ok(0);
    }
    let store = Store::new(dir, crate::lang::Lang::default());
    let pages: Vec<String> = tx
        .prepare("SELECT DISTINCT page FROM steward_suggestions")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for page in pages {
        if let Some(path) = store.resolve(&page).filter(|p| *p != page) {
            changed += tx.execute("UPDATE steward_suggestions SET page = ?2 WHERE page = ?1", [&page, &path])?;
        }
    }
    Ok(changed)
}

/// Version 56: a brief keeps how many items of each source came in for it (`collected` on its log
/// row), summed from the collections' rows since the brief before (a day back before the first);
/// those rows, one a collection, go.
pub fn briefs_keep_what_came_in(tx: &Transaction) -> Result<usize> {
    let briefs: Vec<(String, String, i64)> = tx
        .prepare("SELECT id, data, at FROM steward_log WHERE kind = 'brief' ORDER BY at")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    let mut before: Option<i64> = None;
    for (id, data, at) in briefs {
        let from = before.unwrap_or(at - 24 * 3600 * 1000);
        before = Some(at);
        let mut data: serde_json::Value = serde_json::from_str(&data).unwrap_or_else(|_| serde_json::json!({}));
        if data.get("collected").is_some() {
            continue;
        }
        let rows: Vec<(String, String, i64)> = tx
            .prepare(
                "SELECT COALESCE(json_extract(data, '$.source'), ''), COALESCE(json_extract(data, '$.name'), ''),
                        SUM(COALESCE(json_extract(data, '$.count'), 0))
                 FROM steward_log WHERE kind = 'collected' AND at >= ?1 AND at <= ?2
                 GROUP BY 1, 2 ORDER BY MIN(at)",
            )?
            .query_map([from, at], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let collected: Vec<serde_json::Value> = rows
            .into_iter()
            .map(|(source, name, count)| serde_json::json!({ "source": source, "name": name, "count": count }))
            .collect();
        data["collected"] = serde_json::json!(collected);
        tx.execute("UPDATE steward_log SET data = ?2 WHERE id = ?1", rusqlite::params![id, data.to_string()])?;
        changed += 1;
    }
    changed += tx.execute("DELETE FROM steward_log WHERE kind = 'collected'", [])?;
    Ok(changed)
}

/// Version 58: a follow-up keeps why the steward closed it (`closed_why`); the ones there are
/// open, or were ticked off by the person.
pub fn follow_ups_keep_why_closed(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "steward_follow_ups", &[("closed_why", "TEXT")])
}

/// Data version 59: an item keeps where it is read in its own place (`link`), and an answer which
/// connectors it looked into (`looked`); those before have neither.
pub fn items_keep_links_and_replies_what_they_looked_into(tx: &Transaction) -> Result<usize> {
    Ok(super::add_columns(tx, "steward_items", &[("link", "TEXT NOT NULL DEFAULT ''")])?
        + super::add_columns(tx, "steward_messages", &[("looked", "TEXT NOT NULL DEFAULT '[]'")])?)
}

/// Data version 60: Gmail is read over IMAP with an app password, and GitHub signs in through the
/// browser with Janus's own OAuth app. Connectors of the two take the new way of signing in, and
/// their old sign-in (a token, the person's own Google client and its tokens) is removed: they ask
/// to sign in again.
pub fn gmail_over_imap_and_github_in_the_browser(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let ids: Vec<String> = tx
        .prepare(
            "SELECT id FROM configs WHERE kind = 'steward_source'
             AND json_extract(data, '$.connector.preset') IN ('gmail', 'github')",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    tx.execute(
        "UPDATE configs SET data = json_set(data, '$.connector.url', 'imaps://imap.gmail.com:993',
           '$.connector.transport', 'imap', '$.connector.login', 'password')
         WHERE kind = 'steward_source' AND json_extract(data, '$.connector.preset') = 'gmail'",
        [],
    )?;
    tx.execute(
        "UPDATE configs SET data = json_set(data, '$.connector.login', 'oauth')
         WHERE kind = 'steward_source' AND json_extract(data, '$.connector.preset') = 'github'",
        [],
    )?;
    if let Some(home) = home {
        for id in &ids {
            crate::layout::remove(&home.join("data/secrets/steward/sources").join(format!("{id}.json")));
        }
    }
    Ok(ids.len())
}

/// Data version 61: the steward never reads Messages, Contacts or Photos (`notifications::RED_LINES`
/// as it stood then). What it collected from their notifications before goes: their items are
/// deleted, the words of their evidence cleared (the version keys stay, as when a source is
/// removed), and their tiers dropped from the notifications source. How many items went comes back.
pub fn red_line_notifications_forgotten(tx: &Transaction) -> Result<usize> {
    const APPS: &str = "('com.apple.MobileSMS', 'com.apple.iChat', 'com.apple.AddressBook',
        'com.apple.Photos', 'com.apple.photoanalysisd', 'com.apple.cloudphotod')";
    let items = tx.execute(
        &format!(
            "DELETE FROM steward_items WHERE key IN (
               SELECT e.record_by || ':' || e.record FROM steward_evidence e
               WHERE e.source = steward_items.source AND e.app IN {APPS})"
        ),
        [],
    )?;
    tx.execute(
        &format!("UPDATE steward_evidence SET title = NULL, subtitle = NULL, body = NULL WHERE app IN {APPS}"),
        [],
    )?;
    tx.execute(
        &format!(
            "UPDATE configs SET data = json_set(data, '$.apps', json((
               SELECT json_group_array(json(value)) FROM json_each(configs.data, '$.apps')
               WHERE json_extract(value, '$.app') NOT IN {APPS})))
             WHERE kind = 'steward_source' AND json_type(data, '$.apps') = 'array'"
        ),
        [],
    )?;
    Ok(items)
}
