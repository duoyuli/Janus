//! The steward's data, called the assistant's (`assistant_*`, `data/assistant`) until version 53.

use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction};
use std::path::Path;

/// Data version 36.
pub const ASSISTANT_TABLES: &str = "CREATE TABLE IF NOT EXISTS assistant_items (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL,
                 body TEXT NOT NULL, at INTEGER NOT NULL, seen_at INTEGER NOT NULL, UNIQUE (source, key));
             CREATE INDEX IF NOT EXISTS assistant_items_at ON assistant_items (at);
             CREATE TABLE IF NOT EXISTS assistant_memory (
                 id TEXT PRIMARY KEY, topic TEXT NOT NULL, text TEXT NOT NULL, basis TEXT NOT NULL,
                 created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_proposals (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, title TEXT NOT NULL, why TEXT NOT NULL, ops TEXT NOT NULL,
                 status TEXT NOT NULL, created_at INTEGER NOT NULL, decided_at INTEGER);
             CREATE TABLE IF NOT EXISTS assistant_todos (
                 id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, done_at INTEGER, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_messages (
                 id TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS assistant_messages_at ON assistant_messages (at);
             CREATE TABLE IF NOT EXISTS assistant_log (
                 id TEXT PRIMARY KEY, kind TEXT NOT NULL, data TEXT NOT NULL, at INTEGER NOT NULL, undone_at INTEGER);
             CREATE INDEX IF NOT EXISTS assistant_log_at ON assistant_log (at);";
/// Data version 37.
pub const ASSISTANT_NAME: &str = "UPDATE configs SET data = json_set(data, '$.name', '') WHERE kind = 'assistant' AND json_extract(data, '$.name') IS NULL;";
/// Data version 39.
pub const BRIEFS_LOGGED: &str = "INSERT OR IGNORE INTO assistant_log (id, kind, data, at, undone_at)
             SELECT 'l' || id, 'brief', json_object('brief', id), at, NULL FROM assistant_messages WHERE kind = 'brief';";
/// Data version 41.
pub const ORGANIZE_IN_MINUTES: &str = "UPDATE configs SET data = json_remove(json_set(data, '$.organizeMinutes',
               CASE CAST(json_extract(data, '$.organizeEvery') AS INTEGER) WHEN 0 THEN 1440 WHEN 12 THEN 480
               ELSE CAST(json_extract(data, '$.organizeEvery') AS INTEGER) * 60 END), '$.organizeEvery')
             WHERE kind = 'assistant';";
/// Data version 42.
pub const SESSIONS_READ_JANUS: &str = "UPDATE configs SET data = json_set(data, '$.janus',
               CASE json_extract(data, '$.kind') WHEN 'sessions' THEN json('[\"chats\",\"teams\"]') ELSE json('[]') END)
             WHERE kind = 'assistant_source';";
/// Data version 43.
pub const NOTICE_EVIDENCE: &str = "CREATE TABLE IF NOT EXISTS assistant_evidence (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, app TEXT NOT NULL, record TEXT NOT NULL, record_by TEXT NOT NULL,
                 digest TEXT NOT NULL, title TEXT, subtitle TEXT, body TEXT, thread TEXT,
                 delivered_at INTEGER NOT NULL, observed_at INTEGER NOT NULL, UNIQUE (source, record_by, record, digest));
             CREATE INDEX IF NOT EXISTS assistant_evidence_delivered ON assistant_evidence (source, delivered_at);
             CREATE TABLE IF NOT EXISTS assistant_notice_cursors (
                 source TEXT PRIMARY KEY, delivered REAL NOT NULL, rec_id INTEGER NOT NULL, file INTEGER NOT NULL,
                 high_rec INTEGER, at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_gaps (
                 id TEXT PRIMARY KEY, source TEXT NOT NULL, kind TEXT NOT NULL, first INTEGER, last INTEGER, at INTEGER NOT NULL);
             UPDATE configs SET data = json_set(data, '$.apps', json((
                 SELECT json_group_array(json_object('app', value, 'tier', 'collect',
                     'since', CAST(strftime('%s', 'now') AS INTEGER) * 1000))
                 FROM json_each(configs.data, '$.apps'))))
             WHERE kind = 'assistant_source' AND json_type(data, '$.apps') = 'array';
             DELETE FROM assistant_items WHERE title LIKE 'io.github.duoyuli.janus · %' AND source IN (
                 SELECT id FROM configs WHERE kind = 'assistant_source' AND json_extract(data, '$.kind') = 'notifications');";
/// Data version 44.
pub const WEIXIN_TABLES: &str = "CREATE TABLE IF NOT EXISTS assistant_weixin (
                     id TEXT PRIMARY KEY, bot_id TEXT NOT NULL, user_id TEXT NOT NULL, base_url TEXT NOT NULL,
                     protocol TEXT NOT NULL, consented_at INTEGER NOT NULL, connected_at INTEGER NOT NULL,
                     cursor TEXT NOT NULL, last_in INTEGER, lapse TEXT, lapsed_at INTEGER);
                 CREATE TABLE IF NOT EXISTS assistant_weixin_seen (id TEXT PRIMARY KEY, at INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS assistant_weixin_replies (
                     said TEXT PRIMARY KEY, reply TEXT, outcome TEXT NOT NULL, at INTEGER NOT NULL);";
/// Data version 45.
pub const JUDGING_TABLES: &str =
    "CREATE TABLE IF NOT EXISTS assistant_grant (id INTEGER PRIMARY KEY CHECK (id = 1), n INTEGER NOT NULL);
                 INSERT OR IGNORE INTO assistant_grant (id, n) VALUES (1, 0);
                 CREATE TABLE IF NOT EXISTS assistant_events (
                     id TEXT PRIMARY KEY, source TEXT NOT NULL, app TEXT NOT NULL, evidence TEXT NOT NULL UNIQUE,
                     delivered_at INTEGER NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
                     held TEXT, dropped TEXT);
                 CREATE INDEX IF NOT EXISTS assistant_events_created ON assistant_events (created_at);
                 CREATE TABLE IF NOT EXISTS assistant_batches (
                     id TEXT PRIMARY KEY, state TEXT NOT NULL, created_at INTEGER NOT NULL, receipt TEXT);
                 CREATE TABLE IF NOT EXISTS assistant_batch_members (
                     batch TEXT NOT NULL, event TEXT NOT NULL, PRIMARY KEY (batch, event));
                 CREATE INDEX IF NOT EXISTS assistant_batch_members_event ON assistant_batch_members (event);
                 CREATE TABLE IF NOT EXISTS assistant_attempts (
                     id TEXT PRIMARY KEY, batch TEXT NOT NULL, grant_n INTEGER NOT NULL, api TEXT NOT NULL,
                     base_url TEXT NOT NULL, model TEXT NOT NULL, requests INTEGER NOT NULL,
                     started_at INTEGER NOT NULL, ended_at INTEGER, outcome TEXT, error TEXT);
                 CREATE INDEX IF NOT EXISTS assistant_attempts_batch ON assistant_attempts (batch);
                 CREATE TABLE IF NOT EXISTS assistant_decisions (
                     event TEXT PRIMARY KEY, batch TEXT NOT NULL, attempt TEXT NOT NULL, kind TEXT NOT NULL,
                     why TEXT, note TEXT, grp INTEGER, message TEXT, at INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS assistant_digests (
                     id TEXT PRIMARY KEY, at INTEGER NOT NULL, message TEXT, more INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS assistant_digest_members (digest TEXT NOT NULL, event TEXT NOT NULL UNIQUE);
                 CREATE TABLE IF NOT EXISTS assistant_tells (
                     message TEXT PRIMARY KEY, title TEXT NOT NULL, next TEXT, evidence TEXT NOT NULL);";
/// Data version 46.
pub const NO_JUDGE_ALWAYS: &str = "UPDATE configs SET data = json_set(data, '$.apps', json((
                 SELECT json_group_array(CASE WHEN json_extract(value, '$.tier') = 'judge_always'
                     THEN json_set(value, '$.tier', 'judge') ELSE json(value) END)
                 FROM json_each(configs.data, '$.apps'))))
             WHERE kind = 'assistant_source' AND json_type(data, '$.apps') = 'array'
               AND EXISTS (SELECT 1 FROM json_each(configs.data, '$.apps') WHERE json_extract(value, '$.tier') = 'judge_always');";
/// Data version 48.
pub const WEIXIN_BRIEFS: &str = "CREATE TABLE IF NOT EXISTS assistant_weixin_briefs (
                     brief TEXT PRIMARY KEY, outcome TEXT NOT NULL, at INTEGER NOT NULL);";
/// Data version 49.
pub const DELEGATION_TABLES: &str = "CREATE TABLE IF NOT EXISTS assistant_delegations (
                     id TEXT PRIMARY KEY, said TEXT NOT NULL, via TEXT NOT NULL, said_at INTEGER NOT NULL,
                     words TEXT NOT NULL, workspace TEXT NOT NULL, goal TEXT NOT NULL, context TEXT NOT NULL,
                     state TEXT NOT NULL, why TEXT, code INTEGER, run TEXT,
                     created_at INTEGER NOT NULL, decided_at INTEGER);
                 CREATE INDEX IF NOT EXISTS assistant_delegations_run ON assistant_delegations (run);
                 CREATE TABLE IF NOT EXISTS assistant_team_notes (
                     message TEXT PRIMARY KEY, run TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL,
                     n INTEGER NOT NULL, key TEXT, weixin TEXT, weixin_at INTEGER, UNIQUE (run, seq));";
/// Data version 52.
pub const WIKI_TABLES: &str = "DROP TABLE IF EXISTS assistant_memory;
             DELETE FROM assistant_log WHERE kind = 'memory';
             CREATE TABLE IF NOT EXISTS assistant_follow_ups (
                 id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, done_at INTEGER, created_at INTEGER NOT NULL,
                 team TEXT, page TEXT, run TEXT);
             UPDATE assistant_log SET kind = 'follow_up',
                 data = json_set(json_remove(data, '$.todo'), '$.followUp', json_extract(data, '$.todo'))
             WHERE kind = 'todo';
             CREATE TABLE IF NOT EXISTS assistant_citations (
                 id TEXT PRIMARY KEY, item TEXT NOT NULL, source TEXT NOT NULL, title TEXT NOT NULL, quote TEXT NOT NULL,
                 body TEXT NOT NULL, at INTEGER NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS assistant_suggestions (
                 id TEXT PRIMARY KEY, page TEXT NOT NULL, item TEXT, action TEXT NOT NULL, was TEXT NOT NULL,
                 text TEXT NOT NULL, why TEXT NOT NULL, refs TEXT NOT NULL, state TEXT NOT NULL,
                 created_at INTEGER NOT NULL, decided_at INTEGER);
             CREATE INDEX IF NOT EXISTS assistant_suggestions_open ON assistant_suggestions (state, created_at);";
/// Data version 55.
pub const ORGANIZE_TIERS: &str = "UPDATE configs SET data = json_set(data, '$.organizeMinutes',
               CASE WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 20 THEN 15
                    WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 45 THEN 30
                    WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 90 THEN 60
                    WHEN CAST(json_extract(data, '$.organizeMinutes') AS INTEGER) <= 180 THEN 120
                    ELSE 240 END)
             WHERE kind = 'steward' AND json_extract(data, '$.organizeMinutes') IS NOT NULL;";
/// Data version 56.
pub const ORGANIZED_FROM_THE_UPGRADE: &str = "INSERT INTO steward_log (id, kind, data, at)
                 SELECT 'l-organized-56', 'organized',
                        json_object('since', CAST(strftime('%s', 'now') AS INTEGER) * 1000,
                                    'until', CAST(strftime('%s', 'now') AS INTEGER) * 1000, 'count', 0),
                        CAST(strftime('%s', 'now') AS INTEGER) * 1000
                 WHERE EXISTS (SELECT 1 FROM steward_log WHERE kind = 'wiki')
                   AND NOT EXISTS (SELECT 1 FROM steward_log WHERE kind = 'organized');";
/// Data version 56.
pub const APPLIED_KEEP_THEIR_FOLDER: &str = "UPDATE steward_log SET data = json_set(data, '$.path',
                        (SELECT json_extract(c.data, '$.path') FROM configs c
                         WHERE c.kind = 'steward_source' AND c.id = json_extract(steward_log.data, '$.source')))
                 WHERE kind = 'applied' AND json_type(data, '$.path') IS NULL;";
/// Data version 57.
pub const NO_PROPOSALS: &str = "DROP TABLE IF EXISTS steward_proposals;
             DELETE FROM steward_log WHERE kind IN ('proposed', 'applied');
             UPDATE configs SET data = json_remove(data, '$.organize') WHERE kind = 'steward_source';";
/// Data version 59.
pub const SKIPPED_TABLE: &str = "CREATE TABLE IF NOT EXISTS steward_skipped (
                   source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, who TEXT NOT NULL,
                   why TEXT NOT NULL, at INTEGER NOT NULL, seen_at INTEGER NOT NULL, PRIMARY KEY (source, key));
                 CREATE INDEX IF NOT EXISTS steward_skipped_seen ON steward_skipped (seen_at);";
/// Data version 72.
pub const TIDY_PLANS_TABLE: &str = "CREATE TABLE IF NOT EXISTS steward_tidy_plans (
                   id TEXT PRIMARY KEY, source TEXT NOT NULL, path TEXT NOT NULL, title TEXT NOT NULL,
                   why TEXT NOT NULL, changes TEXT NOT NULL, state TEXT NOT NULL,
                   created_at INTEGER NOT NULL, decided_at INTEGER);
                 CREATE INDEX IF NOT EXISTS steward_tidy_plans_open ON steward_tidy_plans (state, created_at);";

/// Data version 158. A routine's number is its own for good (`AUTOINCREMENT`): the person answers a
/// proposal by it.
pub const ROUTINES_TABLES: &str = "CREATE TABLE IF NOT EXISTS steward_routines (
                   n INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, trigger TEXT NOT NULL,
                   look TEXT NOT NULL, deliver TEXT NOT NULL, state TEXT NOT NULL, replaces INTEGER,
                   said TEXT NOT NULL, via TEXT NOT NULL, created_at INTEGER NOT NULL, decided_at INTEGER,
                   since INTEGER NOT NULL);
                 CREATE TABLE IF NOT EXISTS steward_routine_runs (
                   id TEXT PRIMARY KEY, routine INTEGER NOT NULL, slot INTEGER, at INTEGER NOT NULL,
                   made_up INTEGER NOT NULL, ended_at INTEGER, outcome TEXT, words TEXT NOT NULL DEFAULT '',
                   until INTEGER);
                 CREATE INDEX IF NOT EXISTS steward_routine_runs_at ON steward_routine_runs (routine, at);";

/// Data version 74. The conversation began with its oldest message still there (a clear deletes
/// the ones before), or now when it has none: the briefs from before stay out of it.
pub const CONVERSATION_TABLE: &str = "CREATE TABLE IF NOT EXISTS steward_context (
                   id INTEGER PRIMARY KEY CHECK (id = 1), since INTEGER NOT NULL, summary TEXT,
                   upto_at INTEGER, upto_id TEXT, summarized_at INTEGER);
                 INSERT OR IGNORE INTO steward_context (id, since)
                 SELECT 1, COALESCE((SELECT MIN(at) FROM steward_messages WHERE kind IN ('user', 'reply', 'tell', 'digest', 'team')),
                                    CAST(strftime('%s', 'now') AS INTEGER) * 1000);";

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
        // column by column, the columns both have: a later version may have added columns to it, or
        // dropped some.
        if there {
            let columns: Vec<String> = tx
                .prepare(&format!(
                    "SELECT o.name FROM pragma_table_info('{name}') o JOIN pragma_table_info('{new}') n ON n.name = o.name"
                ))?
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
    plan.apply(tx, home, super::super::relocate::PATH_COLUMNS_14, &[], &[])
}

/// Version 54: the wiki's pages go into a folder for their kind (人, 组织, 项目, 主题; the person's
/// own page stays at the top as 「我」, a page of no kind stays at the top too) and their `kind:`
/// line goes; one commit as the steward's, after the person's own changes not committed yet are
/// committed as theirs. `index.md` is the live wiki's to write, at its next commit. The pages the
/// steward changed and the person has not opened are kept from now on (`steward_wiki_marks`,
/// none before). What it needs of the wiki is written out here as it was then (`OldWiki`), so a
/// later change to the wiki's code does not change what this step does.
pub fn wiki_into_folders(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS steward_wiki_marks (page TEXT PRIMARY KEY, changed_at INTEGER NOT NULL, seen_at INTEGER);",
    )?;
    let Some(home) = home else { return Ok(0) };
    let dir = home.join("data/steward/wiki");
    if !dir.join(".git").is_dir() {
        return Ok(0);
    }
    let zh = tx
        .query_row(
            "SELECT json_extract(data, '$.language') FROM configs WHERE kind = 'language' AND id = 'app'",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .is_none_or(|l| l != "en");
    let pick = |zh_text: &'static str, en: &'static str| if zh { zh_text } else { en };
    let wiki = OldWiki { dir: dir.clone() };
    let pending = wiki.pending();
    if !pending.is_empty() {
        let paths: Vec<&str> = pending.iter().map(String::as_str).collect();
        wiki.commit(&paths, OldWiki::PERSON, pick("你改了这些页", "You changed these pages"))?;
    }
    let me = pick("我", "Me");
    let mut changed = 0;
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    for file in files {
        let Some(stem) = file.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
        if OldWiki::RESERVED.contains(&stem.as_str()) {
            continue;
        }
        let was = std::fs::read_to_string(&file)?;
        let (kind, text) = without_kind(&was);
        let folders = match kind.as_str() {
            "person" => Some(["人", "People"]),
            "org" => Some(["组织", "Organizations"]),
            "project" => Some(["项目", "Projects"]),
            "topic" => Some(["主题", "Topics"]),
            _ => None,
        };
        let name = match (kind.as_str(), folders) {
            ("me", _) if !OldWiki::ME_NAMES.contains(&stem.as_str()) && !dir.join(format!("{me}.md")).exists() => {
                // The person's own page is 「我」 now: what named the old one names the new.
                for table in ["steward_suggestions", "steward_follow_ups"] {
                    tx.execute(&format!("UPDATE {table} SET page = ?1 WHERE page = ?2"), [me, stem.as_str()])?;
                }
                me.to_string()
            }
            // In its kind's folder there is, else the one in the wiki's language.
            (_, Some(f)) => {
                let folder = f.iter().find(|f| dir.join(f).is_dir()).copied().unwrap_or(pick(f[0], f[1]));
                format!("{folder}/{stem}")
            }
            _ => stem.clone(),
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
            janus_base::sys::remove_file(&file)?;
        }
        changed += 1;
    }
    wiki.commit(&[], OldWiki::STEWARD, pick("把页按种类放进文件夹", "Put the pages in a folder for their kind"))?;
    Ok(changed)
}

/// The wiki as versions 54 and 56 found it: a git repository of Markdown pages, what the steward
/// and the person commit told apart by the author's email.
struct OldWiki {
    dir: std::path::PathBuf,
}

impl OldWiki {
    /// Janus's own files, not pages.
    const RESERVED: [&str; 2] = ["index", "log"];
    /// What the person's own page was called.
    const ME_NAMES: [&str; 2] = ["我", "Me"];
    const STEWARD: (&str, &str) = ("Janus steward", "steward@janus.local");
    const PERSON: (&str, &str) = ("Person", "person@janus.local");

    /// Every page's name, sorted: the Markdown files of the folder and its folders, the hidden
    /// ones and Janus's own files left out.
    fn names(&self) -> Vec<String> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let path = e.path();
                if path.is_dir() {
                    walk(&path, &format!("{prefix}{name}/"), out);
                } else if let Some(stem) = name.strip_suffix(".md") {
                    out.push(format!("{prefix}{stem}"));
                }
            }
        }
        let mut out = vec![];
        walk(&self.dir, "", &mut out);
        out.retain(|n| !Self::RESERVED.contains(&n.as_str()));
        out.sort();
        out
    }

    /// The page files changed and not committed.
    fn pending(&self) -> Vec<String> {
        let out = janus_base::git::output(&self.dir, &["status", "--porcelain", "-z", "-uall"]);
        out.split('\0')
            .filter(|e| e.len() > 3)
            .filter(|e| e[3..].strip_suffix(".md").is_some_and(|n| !Self::RESERVED.contains(&n)))
            .map(|e| e[3..].to_string())
            .collect()
    }

    /// Commit `paths` (all, when none) as `author` (name and email), when anything changed.
    fn commit(&self, paths: &[&str], author: (&str, &str), message: &str) -> Result<()> {
        let mut only: Vec<&str> = vec!["--"];
        if paths.is_empty() {
            only.push(".");
        } else {
            only.extend(paths);
        }
        let mut add = vec!["add", "-A"];
        add.extend(&only);
        janus_base::git::write(&self.dir, &add)?;
        let staged = janus_base::git::files(
            &self.dir,
            &[&["diff", "--cached", "--no-renames", "--name-only"], &only[..]].concat(),
        )
        .unwrap_or_default();
        if staged.is_empty() {
            return Ok(());
        }
        let mut commit = vec!["commit", "-q", "-m", message, "--"];
        commit.extend(staged.iter().map(String::as_str));
        janus_base::git::write_as(&self.dir, &commit, author.0, author.1)?;
        Ok(())
    }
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
/// A suggestion named its page as the steward resolved it, so its title as it stands is enough
/// here: the first page of that path or title.
pub fn suggestions_name_pages_by_path(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let Some(home) = home else { return Ok(0) };
    let dir = home.join("data/steward/wiki");
    if !dir.join(".git").is_dir() {
        return Ok(0);
    }
    let names = OldWiki { dir }.names();
    let resolve = |page: &str| {
        let title = |n: &str| n.rsplit('/').next().unwrap_or(n).to_string();
        names.iter().find(|n| *n == page).or_else(|| names.iter().find(|n| title(n) == page)).cloned()
    };
    let pages: Vec<String> = tx
        .prepare("SELECT DISTINCT page FROM steward_suggestions")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for page in pages {
        if let Some(path) = resolve(&page).filter(|p| *p != page) {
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
            janus_base::layout::remove(&home.join("data/secrets/steward/sources").join(format!("{id}.json")));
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

/// Version 62: a notification data version 42 kept under its row id (a bare number) takes the key
/// it has had since version 43 (`uuid:<its id>`, or `row:<file>:<row>@<delivered>` without one)
/// once, keeping its item id: what versions 43 to 61 did each time they read its row again. Its
/// row is read from Notification Center's database (only read, as collecting reads it) and must
/// be the same: the same row id, delivered at the item's time, of the app its title starts with.
/// A row gone, a database that cannot be opened (no Full Disk Access), or another item under the
/// new key leave it as it is, gone with its 30 days. How many items took their key comes back.
/// What it needs of the notifications' format is written here as it stood then.
pub fn notices_kept_by_row_take_their_key(tx: &Transaction) -> Result<usize> {
    use rusqlite::{OpenFlags, OptionalExtension, params, types::Value as Sql};
    /// Notification Center's delivery times are seconds since 2001.
    const APPLE_EPOCH: f64 = 978_307_200.0;
    let sources: Vec<(String, String)> = tx
        .prepare(
            "SELECT id, COALESCE(json_extract(data, '$.path'), '') FROM configs
             WHERE kind = 'steward_source' AND json_extract(data, '$.kind') = 'notifications'",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (source, path) in sources {
        let items: Vec<(String, String, i64, String)> = tx
            .prepare(
                "SELECT id, key, at, title FROM steward_items
                 WHERE source = ?1 AND key != '' AND key NOT GLOB '*[^0-9]*'",
            )?
            .query_map(params![source], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if items.is_empty() {
            continue;
        }
        let Ok(file) = janus_base::sys::file_number(Path::new(&path)) else { continue };
        let Ok(nc) = rusqlite::Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY) else { continue };
        for (id, key, at, title) in items {
            let Ok(rec) = key.parse::<i64>() else { continue };
            let row = nc
                .query_row(
                    "SELECT COALESCE(a.identifier, ''), r.delivered_date, r.uuid FROM record r
                     JOIN app a ON a.app_id = r.app_id WHERE r.rec_id = ?1",
                    params![rec],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, Sql>(2)?)),
                )
                .optional();
            let Ok(Some((app, delivered, uuid))) = row else { continue };
            let delivered = ((delivered + APPLE_EPOCH) * 1000.0) as i64;
            if delivered != at || !title.starts_with(&format!("{app} · ")) {
                continue;
            }
            let new = match uuid {
                Sql::Blob(b) if !b.is_empty() => format!("uuid:{}", janus_base::util::hex(&b)),
                _ => format!("row:{file}:{rec}@{delivered}"),
            };
            changed += tx.execute(
                "UPDATE steward_items SET key = ?2 WHERE id = ?1
                 AND NOT EXISTS (SELECT 1 FROM steward_items WHERE source = ?3 AND key = ?2)",
                params![id, new, source],
            )?;
        }
    }
    Ok(changed)
}

/// Version 63: what was only ever written goes: why the steward let an event be, its note and
/// which group a told event was in (`steward_decisions`), and when Janus first read a version of
/// a notification (`steward_evidence`).
pub fn write_only_columns_go(tx: &Transaction) -> Result<usize> {
    Ok(super::drop_columns(tx, "steward_decisions", &["grp", "why", "note"])?
        + super::drop_columns(tx, "steward_evidence", &["observed_at"])?)
}

/// Version 64: the steward keeps a time of day as its minute (0 to 1439), not as `HH:MM` text:
/// `briefAt` (null for no brief, the empty text before), `quietFrom` and `quietTo`. A text that
/// names no minute takes the default (08:30, 22:00, 08:00); a number is left as it is.
pub fn times_of_day_in_minutes(tx: &Transaction) -> Result<usize> {
    fn minute(at: &str) -> Option<u16> {
        let (h, m) = at.trim().split_once(':')?;
        let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    }
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = 'steward'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, data) in rows {
        let mut v: serde_json::Value = serde_json::from_str(&data)?;
        let Some(o) = v.as_object_mut() else { continue };
        let mut touched = false;
        if let Some(at) = o.get("briefAt").and_then(|a| a.as_str()) {
            let m = match at.trim() {
                "" => serde_json::Value::Null,
                at => serde_json::json!(minute(at).unwrap_or(8 * 60 + 30)),
            };
            o.insert("briefAt".into(), m);
            touched = true;
        }
        for (field, default) in [("quietFrom", 22 * 60), ("quietTo", 8 * 60)] {
            if let Some(at) = o.get(field).and_then(|a| a.as_str()) {
                let m = minute(at).unwrap_or(default);
                o.insert(field.into(), serde_json::json!(m));
                touched = true;
            }
        }
        if touched {
            tx.execute("UPDATE configs SET data = ?2 WHERE kind = 'steward' AND id = ?1", [&id, &v.to_string()])?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Version 65: a model key saved before keys had versions gets one, in `key.json` and in the
/// settings, so the key is read only with the version the settings name. A key whose file has a
/// version the settings lack (a run of this step stopped after the file was written) gives the
/// settings its version. A key file it cannot read is left as it is: the steward asks for the key
/// again.
pub fn keys_saved_before_versions_get_one(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let Some(home) = home else { return Ok(0) };
    let file = home.join("data/secrets/steward/key.json");
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(0) };
    let Ok(mut key) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(0) };
    let Some(settings) = tx
        .query_row(
            "SELECT json_extract(data, '$.keyVersion') FROM configs WHERE kind = 'steward' AND id = 'steward'",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
    else {
        return Ok(0);
    };
    if settings.is_some_and(|v| !v.is_empty()) {
        return Ok(0);
    }
    let version = match key["version"].as_str().filter(|v| !v.is_empty()) {
        Some(v) => v.to_string(),
        None => {
            let v = janus_base::util::new_id("k");
            key["version"] = serde_json::json!(v);
            janus_base::util::write_private(&file, &serde_json::to_vec_pretty(&key)?)?;
            v
        }
    };
    tx.execute(
        "UPDATE configs SET data = json_set(data, '$.keyVersion', ?1) WHERE kind = 'steward' AND id = 'steward'",
        [&version],
    )?;
    Ok(1)
}

/// Version 66: a source keeps only the name the person gave it; the name of its kind (「Agent
/// 会话」, 「系统通知」, a folder's own name, a connected service's) is written by the view in the
/// person's language. Names stored as those defaults (in Chinese or English) are cleared.
pub fn default_source_names_go(tx: &Transaction) -> Result<usize> {
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = 'steward_source'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, data) in rows {
        let v: serde_json::Value = serde_json::from_str(&data)?;
        let name = v["name"].as_str().unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let defaults: Vec<String> = match v["kind"].as_str().unwrap_or_default() {
            "sessions" => vec!["Agent 会话".into(), "Agent sessions".into()],
            "notifications" => vec!["系统通知".into(), "Notifications".into()],
            "folder" => Path::new(v["path"].as_str().unwrap_or_default())
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .into_iter()
                .collect(),
            "connector" => match v["connector"]["preset"].as_str().unwrap_or_default() {
                "github" => vec!["GitHub".into()],
                "gmail" => vec!["Gmail".into()],
                "notion" => vec!["Notion".into()],
                "calendar" => vec!["日历".into(), "Calendar".into()],
                "reminders" => vec!["提醒事项".into(), "Reminders".into()],
                "notes" => vec!["备忘录".into(), "Notes".into()],
                _ => vec![],
            },
            _ => vec![],
        };
        if defaults.iter().any(|d| d == name) {
            tx.execute(
                "UPDATE configs SET data = json_set(data, '$.name', '') WHERE kind = 'steward_source' AND id = ?1",
                [&id],
            )?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Version 67: what is to go to WeChat is kept in one outbox (`steward_weixin_outbox`), each row
/// a message with what it goes back for (`kind`: `answer`, `brief`, `team`) and what became of
/// it, not in three places (the answers' and briefs' tables, the teams' notes' `weixin` columns).
/// The rows move over as they are; a note's time is its outcome's, else its message's.
pub fn weixin_outbox_in_one_table(tx: &Transaction) -> Result<usize> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS steward_weixin_outbox (
             message TEXT PRIMARY KEY, kind TEXT NOT NULL, reply TEXT, outcome TEXT NOT NULL, at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS steward_weixin_outbox_kind ON steward_weixin_outbox (kind, outcome);",
    )?;
    let table = |name: &str| -> Result<bool> {
        Ok(tx
            .query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |_| Ok(()))
            .optional()?
            .is_some())
    };
    let mut moved = 0;
    if table("steward_weixin_replies")? {
        moved += tx.execute(
            "INSERT OR IGNORE INTO steward_weixin_outbox (message, kind, reply, outcome, at)
             SELECT said, 'answer', reply, outcome, at FROM steward_weixin_replies",
            [],
        )?;
        tx.execute_batch("DROP TABLE steward_weixin_replies;")?;
    }
    if table("steward_weixin_briefs")? {
        moved += tx.execute(
            "INSERT OR IGNORE INTO steward_weixin_outbox (message, kind, outcome, at)
             SELECT brief, 'brief', outcome, at FROM steward_weixin_briefs",
            [],
        )?;
        tx.execute_batch("DROP TABLE steward_weixin_briefs;")?;
    }
    let notes: Vec<String> = tx
        .prepare("SELECT name FROM pragma_table_info('steward_team_notes')")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if notes.iter().any(|c| c == "weixin") {
        moved += tx.execute(
            "INSERT OR IGNORE INTO steward_weixin_outbox (message, kind, outcome, at)
             SELECT t.message, 'team', t.weixin, COALESCE(t.weixin_at, m.at, 0)
             FROM steward_team_notes t LEFT JOIN steward_messages m ON m.id = t.message WHERE t.weixin IS NOT NULL",
            [],
        )?;
        super::drop_columns(tx, "steward_team_notes", &["weixin", "weixin_at"])?;
    }
    Ok(moved)
}

/// The email the steward's wiki commits carried before version 53 named it the steward. Its
/// rows in the log count as the person's, as its commits in the wiki do since 53.
const ASSISTANT_AUTHOR: &str = "assistant@janus.local";

/// Version 69: the steward's log is read as each kind's own shape, and a row that does not fit
/// its kind is an error. A wiki row by the assistant's old email takes the person's; a row of
/// a kind no release reads any more, with data that is not JSON, or that lacks what its kind
/// has, goes (no release wrote one; nothing could show or undo it).
pub fn log_rows_fit_their_kind(tx: &Transaction) -> Result<usize> {
    let rows: Vec<(String, String, String)> = tx
        .prepare("SELECT id, kind, data FROM steward_log")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, kind, data) in rows {
        let mut data: Option<serde_json::Value> = serde_json::from_str(&data).ok();
        let author = data.as_mut().filter(|_| kind == "wiki").and_then(|d| d.get_mut("author"));
        let repaired = match author {
            Some(a) if a == ASSISTANT_AUTHOR => {
                *a = serde_json::json!("person@janus.local");
                true
            }
            _ => false,
        };
        match data.filter(|d| log_row_fits(&kind, d)) {
            None => changed += tx.execute("DELETE FROM steward_log WHERE id = ?1", [&id])?,
            Some(d) if repaired => {
                changed += tx.execute("UPDATE steward_log SET data = ?2 WHERE id = ?1", [&id, &d.to_string()])?
            }
            Some(_) => {}
        }
    }
    Ok(changed)
}

/// Whether a log row's data has what its kind has as of version 69, by the JSON type of each
/// field: the readers of the log as they were then, copied here so this version keeps doing
/// what it did.
fn log_row_fits(kind: &str, d: &serde_json::Value) -> bool {
    use serde_json::Value;
    let Some(o) = d.as_object() else { return false };
    let text = |k: &str| o.get(k).is_some_and(Value::is_string);
    let count = |k: &str| o.get(k).is_some_and(Value::is_u64);
    let int = |k: &str| o.get(k).is_some_and(Value::is_i64);
    let due = |v: Option<&Value>| v.is_some_and(|v| v.is_null() || v.is_i64());
    let by = o.get("by").is_none_or(|b| b.is_null() || b.is_string());
    let all = |keys: &[&str]| keys.iter().all(|k| text(k));
    let fits = match kind {
        "wiki" => {
            let authors = ["steward@janus.local", "person@janus.local", "relayed@janus.local"];
            all(&["page", "commit", "line"])
                && o.get("author").and_then(Value::as_str).is_some_and(|a| authors.contains(&a))
        }
        "suggested" => all(&["suggestion", "page", "text"]),
        "follow_up" => all(&["followUp", "text"]),
        "follow_up_changed" => {
            let was = o.get("was").and_then(Value::as_object);
            all(&["followUp", "text", "why"])
                && due(o.get("due"))
                && was.is_some_and(|w| w.get("text").is_some_and(Value::is_string) && due(w.get("due")))
        }
        "follow_up_closed" => all(&["followUp", "text", "why"]),
        "organized" => int("since") && int("until") && count("count"),
        "inspected" => count("changed"),
        "brief" => {
            let source = |c: &Value| {
                ["source", "name"].iter().all(|k| c.get(k).is_some_and(Value::is_string))
                    && c.get("count").is_some_and(Value::is_u64)
            };
            text("brief") && o.get("collected").and_then(Value::as_array).is_some_and(|c| c.iter().all(source))
        }
        "judged" => {
            text("batch")
                && count("count")
                && count("skipped")
                && o.get("told").and_then(Value::as_array).is_some_and(|t| t.iter().all(Value::is_string))
        }
        "digest" => text("message") && count("count"),
        // From the person's message or a follow-up: one of the two.
        "delegated" => all(&["run", "team", "goal"]) && (text("delegation") != text("followUp")),
        "drafted" => all(&["delegation", "team", "goal"]) && int("code"),
        "relayed" => all(&["run", "team", "text"]),
        "answered" => all(&["run", "team", "answer"]) && int("n"),
        "stopped" => all(&["run", "team"]),
        _ => false,
    };
    fits && by
}

/// Version 70: an answer to a WeChat message that is kept but not yet sent back has its own
/// outcome (`sending`), apart from a message still waiting for its answer (`pending`): such
/// answers, `pending` with their `reply` kept, take it.
pub fn weixin_answers_kept_are_sending(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE steward_weixin_outbox SET outcome = 'sending'
         WHERE kind = 'answer' AND outcome = 'pending' AND reply IS NOT NULL",
        [],
    )?)
}

/// Version 71: what is never read is gone; what its rules left aside (`why` of `never`) goes too,
/// since no reason of a connector reads it any more.
pub fn skipped_never_read_go(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute("DELETE FROM steward_skipped WHERE json_extract(why, '$.why') = 'never'", [])?)
}

/// Data version 75. The steward no longer judges what comes in: what it kept for judging goes,
/// with the messages it told and listed and their log rows; the nightly look at the wiki is
/// logged as a review. What a collection skipped is kept in a table of its own, with the
/// collection's reason; the rows the old rules left go with theirs.
pub const JUDGING_GOES: &str = "DROP TABLE IF EXISTS steward_attempts;
                 DROP TABLE IF EXISTS steward_batch_members;
                 DROP TABLE IF EXISTS steward_batches;
                 DROP TABLE IF EXISTS steward_decisions;
                 DROP TABLE IF EXISTS steward_digest_members;
                 DROP TABLE IF EXISTS steward_digests;
                 DROP TABLE IF EXISTS steward_tells;
                 DROP TABLE IF EXISTS steward_events;
                 DROP TABLE IF EXISTS steward_grant;
                 DROP TABLE IF EXISTS steward_evidence;
                 DROP TABLE IF EXISTS steward_gaps;
                 DELETE FROM steward_messages WHERE kind IN ('tell', 'digest');
                 DELETE FROM steward_log WHERE kind IN ('judged', 'digest');
                 UPDATE steward_log SET kind = 'reviewed' WHERE kind = 'inspected';
                 DROP TABLE IF EXISTS steward_skipped;
                 CREATE TABLE IF NOT EXISTS steward_skips (
                   source TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, reason TEXT NOT NULL,
                   at INTEGER NOT NULL, PRIMARY KEY (source, key));
                 CREATE INDEX IF NOT EXISTS steward_skips_at ON steward_skips (at);";

/// Version 75: the columns only judging and drafts' reasons used go; an item keeps what a
/// collection said of it (`summary`, empty for those before); a follow-up keeps the due time it
/// was last told the person of (`reminded_due`), those due already taken as told.
pub fn columns_follow_the_roles(tx: &Transaction) -> Result<usize> {
    let mut n = super::drop_columns(tx, "steward_notice_cursors", &["high_rec"])?
        + super::drop_columns(tx, "steward_delegations", &["why"])?
        + super::add_columns(tx, "steward_items", &[("summary", "TEXT NOT NULL DEFAULT ''")])?
        + super::add_columns(tx, "steward_follow_ups", &[("reminded_due", "INTEGER")])?;
    n += tx.execute(
        "UPDATE steward_follow_ups SET reminded_due = due
         WHERE due IS NOT NULL AND due <= CAST(strftime('%s', 'now') AS INTEGER) * 1000",
        [],
    )?;
    Ok(n)
}

/// Version 75: the steward only drafts for a team: one that passed goals on by itself
/// (`auto`) asks first (`ask`).
pub fn teams_ask_first(tx: &Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "steward", |_, o| {
        let Some(teams) = o.get_mut("teams").and_then(|t| t.as_object_mut()) else { return false };
        let mut changed = false;
        for access in teams.values_mut() {
            if access == "auto" {
                *access = serde_json::json!("ask");
                changed = true;
            }
        }
        changed
    })
}

/// Version 75: a notifications source collects an app or not: each app it collected or judged
/// is collected, by its name; one turned off goes.
pub fn notification_apps_by_name(tx: &Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "steward_source", |_, o| {
        let Some(apps) = o.get("apps").and_then(|a| a.as_array()) else { return false };
        if apps.iter().all(serde_json::Value::is_string) {
            return false;
        }
        let names: Vec<serde_json::Value> = apps
            .iter()
            .filter(|a| a["tier"] != "off")
            .filter_map(|a| a["app"].as_str().map(|s| serde_json::json!(s)))
            .collect();
        o.insert("apps".into(), serde_json::Value::Array(names));
        true
    })
}

/// Version 75: a connected account is collected by an agent, told what the person wants in their
/// words (`want`): each takes what its preset wanted at first, in the app's language, and the
/// kinds it read (`reads`), titles only (`titlesOnly`) and what it read twice (`both`) go. An app
/// on this Mac reads by fixed rules, and wants nothing.
pub fn connectors_say_what_they_want(tx: &Transaction) -> Result<usize> {
    let english: bool = tx
        .query_row("SELECT json_extract(data, '$.language') = 'en' FROM configs WHERE kind = 'language'", [], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or(false);
    super::super::edit_configs(tx, "steward_source", |_, o| {
        let Some(c) = o.get_mut("connector").and_then(|c| c.as_object_mut()) else { return false };
        if c.contains_key("want") {
            return false;
        }
        let want = match (c.get("preset").and_then(|p| p.as_str()).unwrap_or_default(), english) {
            ("github", false) => {
                "提到我的、请我审的 PR、指派给我的，以及我参与的讨论有新回复。机器人提的依赖更新和 CI 成功的通知不收，CI 失败的要收。"
            }
            ("github", true) => {
                "Mentions of me, pull requests I'm asked to review, what is assigned to me, and new replies in threads I take part in. Not dependency updates from bots, nor CI that passed; CI failures yes."
            }
            ("gmail", false) => {
                "收件箱「主要」里别人写给我的邮件，以及我发出的邮件。推广、社交和订阅的通讯不收；已经连上的 GitHub、Notion 发来的通知邮件不收。"
            }
            ("gmail", true) => {
                "Mail people wrote to me in the Primary inbox, and mail I sent. Not promotions, social or newsletters; not the notification mail of GitHub or Notion when they are connected."
            }
            ("notion", false) => "我最近看过或改过的页。空页和模板不收。",
            ("notion", true) => "Pages I recently viewed or edited. Not empty pages or templates.",
            ("custom", false) => "和我有关、需要我知道或跟进的新内容。",
            ("custom", true) => "What is new and concerns me: what I should know or follow up.",
            _ => "",
        };
        for gone in ["reads", "titlesOnly", "both"] {
            c.remove(gone);
        }
        c.insert("want".into(), serde_json::json!(want));
        true
    })
}

/// Version 83: where reading each notifications source got to is `steward_notification_cursors`,
/// as the source is called (`notifications`, 系统通知); it was `steward_notice_cursors`. A table
/// renamed already is left alone; a database that has both (its version set back) moves the old
/// rows into the new table, which keeps its own for a source both have.
pub fn notification_cursors_are_named_so(tx: &Transaction) -> Result<usize> {
    let has = |name: &str| -> Result<bool> {
        Ok(tx.query_row("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |r| {
            r.get(0)
        })?)
    };
    if !has("steward_notice_cursors")? {
        return Ok(0);
    }
    if has("steward_notification_cursors")? {
        let moved = tx.execute(
            "INSERT OR IGNORE INTO steward_notification_cursors (source, delivered, rec_id, file, at)
             SELECT source, delivered, rec_id, file, at FROM steward_notice_cursors",
            [],
        )?;
        tx.execute_batch("DROP TABLE steward_notice_cursors;")?;
        return Ok(moved + 1);
    }
    tx.execute_batch("ALTER TABLE steward_notice_cursors RENAME TO steward_notification_cursors;")?;
    Ok(1)
}

/// Version 93: the steward's tables, the values it keeps and its settings take the names its
/// screens use. WeChat is `wechat`, not `weixin`: its three tables, where a message or a dispatch
/// was said (`via`), the setting that sends the brief there (`briefWechat`). A goal the steward
/// writes for a team is a dispatch (派活): `steward_dispatches`, its activity rows `dispatched`
/// naming it as `dispatch`. The steward's log is its activity (操作记录, `steward_activity`); the
/// teams' messages in the conversation are `steward_team_messages` (团队消息); where the
/// conversation begins is `steward_conversation`. The nightly look over the wiki is a revisit
/// (回看, `revisited`); a suggestion the person took is `adopted` (采纳). The goal runs a sessions
/// source reads are `runs` (Janus 任务), in the source and in its items' keys, titles and words.
/// A column naming a run is `run_id`, as in the core tables.
pub fn names_follow_the_screens(tx: &Transaction) -> Result<usize> {
    let mut changed = 0;
    for (from, to) in [
        ("steward_weixin", "steward_wechat"),
        ("steward_weixin_outbox", "steward_wechat_outbox"),
        ("steward_weixin_seen", "steward_wechat_seen"),
        ("steward_delegations", "steward_dispatches"),
        ("steward_team_notes", "steward_team_messages"),
        ("steward_log", "steward_activity"),
        ("steward_context", "steward_conversation"),
    ] {
        changed += super::rename_table(tx, from, to)?;
    }
    for table in ["steward_dispatches", "steward_follow_ups", "steward_team_messages"] {
        changed += super::rename_column(tx, table, "run", "run_id")?;
    }
    tx.execute_batch(
        "DROP INDEX IF EXISTS steward_weixin_outbox_kind;
         CREATE INDEX IF NOT EXISTS steward_wechat_outbox_kind ON steward_wechat_outbox (kind, outcome);
         DROP INDEX IF EXISTS steward_delegations_run;
         CREATE INDEX IF NOT EXISTS steward_dispatches_run_id ON steward_dispatches (run_id);
         DROP INDEX IF EXISTS steward_log_at;
         CREATE INDEX IF NOT EXISTS steward_activity_at ON steward_activity (at);",
    )?;
    changed += tx.execute("UPDATE steward_messages SET via = 'wechat' WHERE via = 'weixin'", [])?;
    changed += tx.execute("UPDATE steward_dispatches SET via = 'wechat' WHERE via = 'weixin'", [])?;
    changed += tx.execute("UPDATE steward_activity SET kind = 'dispatched' WHERE kind = 'delegated'", [])?;
    changed += tx.execute("UPDATE steward_activity SET kind = 'revisited' WHERE kind = 'reviewed'", [])?;
    changed += tx.execute(
        "UPDATE steward_activity
         SET data = json_remove(json_set(data, '$.dispatch', json_extract(data, '$.delegation')), '$.delegation')
         WHERE kind IN ('dispatched', 'drafted') AND json_valid(data) AND json_type(data, '$.delegation') IS NOT NULL",
        [],
    )?;
    changed += tx.execute("UPDATE steward_suggestions SET state = 'adopted' WHERE state = 'accepted'", [])?;
    // A goal run's item as a sessions source wrote it until now: keyed `janus:teams:<run>`, its
    // title and words beginning with the label of then.
    changed += tx.execute(
        "UPDATE steward_items SET
           key = 'janus:runs:' || substr(key, length('janus:teams:') + 1),
           title = CASE
             WHEN title LIKE 'Janus 团队 · %' THEN 'Janus 任务' || substr(title, length('Janus 团队') + 1)
             WHEN title LIKE 'Janus teams · %' THEN 'Janus runs' || substr(title, length('Janus teams') + 1)
             ELSE title END,
           body = CASE
             WHEN body LIKE 'Janus 团队 · %' THEN 'Janus 任务' || substr(body, length('Janus 团队') + 1)
             WHEN body LIKE 'Janus teams · %' THEN 'Janus runs' || substr(body, length('Janus teams') + 1)
             ELSE body END
         WHERE key LIKE 'janus:teams:%'",
        [],
    )?;
    changed += super::super::edit_configs(tx, "steward_source", |_, o| {
        let Some(read) = o.get_mut("janus").and_then(|j| j.as_array_mut()) else { return false };
        let mut any = false;
        for r in read.iter_mut().filter(|r| r.as_str() == Some("teams")) {
            *r = serde_json::json!("runs");
            any = true;
        }
        any
    })?;
    changed += super::super::edit_configs(tx, "steward", |_, o| {
        if o.contains_key("briefWechat") {
            return false;
        }
        let Some(v) = o.remove("briefWeixin") else { return false };
        o.insert("briefWechat".into(), v);
        true
    })?;
    Ok(changed)
}

/// Version 93: the WeChat token's file is `wechat.json`, as the code names WeChat; it was
/// `weixin.json`.
pub fn wechat_token_file(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    // The dry run looks at a copy of the database only; there is nothing to move.
    let Some(home) = home else { return Ok(0) };
    let secrets = home.join("data/secrets/steward");
    let mut plan = super::super::relocate::Relocation::default();
    plan.mv(secrets.join("weixin.json"), secrets.join("wechat.json"));
    plan.apply(tx, home, &[], &[], &[])
}

/// Version 104: a follow-up has a state (`state`): open, done by the person, taken back by them
/// (not one to follow up), closed by the steward, or deleted by the person and kept so it is not
/// noted again. `done_at` is `closed_at`, when it left open. Those there were open, closed by the
/// steward (with `closed_why`) or ticked off by the person.
pub fn follow_ups_have_a_state(tx: &Transaction) -> Result<usize> {
    let mut changed = super::add_columns(tx, "steward_follow_ups", &[("state", "TEXT NOT NULL DEFAULT 'open'")])?;
    changed += super::rename_column(tx, "steward_follow_ups", "done_at", "closed_at")?;
    changed += tx.execute(
        "UPDATE steward_follow_ups SET state = CASE WHEN closed_why IS NULL THEN 'done' ELSE 'closed' END
         WHERE closed_at IS NOT NULL AND state = 'open'",
        [],
    )?;
    Ok(changed)
}

/// Version 105: the steward hands work off to a chat as well as to a team. A dispatch names who it
/// goes to (`target`: `team`, or `chat`), and for a chat the project folder (`project`, empty for
/// a directory of its own) and the digital employee or Agent it is with (`employee`, `agent`), and
/// how many messages the steward put into it (`chat_sends`); those there went to teams. The
/// activity rows of a dispatch say who it went to (`to`), all to teams so far. A Solo says who
/// started it (`origin`: the person, or the steward); those there were the person's.
pub fn dispatches_go_to_chats(tx: &Transaction) -> Result<usize> {
    let mut changed = super::add_columns(
        tx,
        "steward_dispatches",
        &[
            ("target", "TEXT NOT NULL DEFAULT 'team'"),
            ("project", "TEXT NOT NULL DEFAULT ''"),
            ("employee", "TEXT NOT NULL DEFAULT ''"),
            ("agent", "TEXT NOT NULL DEFAULT ''"),
            ("chat_sends", "INTEGER NOT NULL DEFAULT 0"),
        ],
    )?;
    changed += tx.execute(
        "UPDATE steward_activity SET data = json_set(data, '$.to', 'team')
         WHERE kind IN ('drafted', 'dispatched', 'relayed', 'answered', 'stopped')
           AND json_valid(data) AND json_type(data, '$.to') IS NULL",
        [],
    )?;
    changed += super::add_columns(tx, "solos", &[("origin", "TEXT NOT NULL DEFAULT 'user'")])?;
    Ok(changed)
}

/// Data version 123: a follow-up says who noted it (`source`: the steward, or Janus from a
/// consolidation of a team's memory), all the steward's so far, and where it went (`sent_to`: a
/// team's goal run, or a chat), all those sent so far to teams. A dispatch says what it is for
/// (`source`: a message of the person's, or a follow-up passed on to a chat, by id in
/// `follow_up`), all messages so far.
pub fn follow_ups_go_to_chats(tx: &Transaction) -> Result<usize> {
    let mut changed = super::add_columns(
        tx,
        "steward_follow_ups",
        &[("source", "TEXT NOT NULL DEFAULT 'steward'"), ("sent_to", "TEXT")],
    )?;
    changed +=
        tx.execute("UPDATE steward_follow_ups SET sent_to = 'team' WHERE run_id IS NOT NULL AND sent_to IS NULL", [])?;
    changed += super::add_columns(
        tx,
        "steward_dispatches",
        &[("source", "TEXT NOT NULL DEFAULT 'message'"), ("follow_up", "TEXT NOT NULL DEFAULT ''")],
    )?;
    Ok(changed)
}

/// Data version 124: a follow-up Janus notes from a consolidation keeps which (`consolidation`,
/// its Solo's id; one follow-up a consolidation at most) and what it wrote of it for the goal
/// (`detail`). None was noted that way before: every follow-up there is the steward's, with neither.
pub fn follow_ups_keep_their_consolidation(tx: &Transaction) -> Result<usize> {
    let changed = super::add_columns(
        tx,
        "steward_follow_ups",
        &[("consolidation", "TEXT"), ("detail", "TEXT NOT NULL DEFAULT ''")],
    )?;
    tx.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS steward_follow_ups_consolidation
           ON steward_follow_ups (consolidation) WHERE consolidation IS NOT NULL;",
    )?;
    Ok(changed)
}

/// Data version 106: an answer keeps the wiki pages Janus gave its run, found by the names the
/// person said (`pages`); the answers before were given none.
pub fn replies_keep_the_pages_given(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "steward_messages", &[("pages", "TEXT NOT NULL DEFAULT '[]'")])
}

/// Data version 153: every message of the conversation has a number of its own (`n`), which the agent
/// looks earlier ones up by (`search_conversation`): going up as they are kept, never given to
/// another once its message is gone, and the same when the database is written anew. Those there
/// are numbered in the order they came.
pub fn messages_have_a_number(tx: &Transaction) -> Result<usize> {
    if tx.prepare("SELECT n FROM steward_messages").is_ok() {
        return Ok(0);
    }
    tx.execute_batch(
        "CREATE TABLE steward_messages_numbered (
           n INTEGER PRIMARY KEY AUTOINCREMENT,
           id TEXT NOT NULL UNIQUE,
           kind TEXT NOT NULL,
           text TEXT NOT NULL,
           at INTEGER NOT NULL,
           via TEXT NOT NULL DEFAULT 'app',
           images TEXT NOT NULL DEFAULT '[]',
           looked TEXT NOT NULL DEFAULT '[]',
           pages TEXT NOT NULL DEFAULT '[]'
         );",
    )?;
    let changed = tx.execute(
        "INSERT INTO steward_messages_numbered (id, kind, text, at, via, images, looked, pages)
         SELECT id, kind, text, at, via, images, looked, pages FROM steward_messages ORDER BY at, id",
        [],
    )?;
    tx.execute_batch(
        "DROP TABLE steward_messages;
         ALTER TABLE steward_messages_numbered RENAME TO steward_messages;
         CREATE INDEX steward_messages_at ON steward_messages (at);",
    )?;
    Ok(changed)
}

/// Data version 112: each item says which of its source's places it came from
/// (`place_kind`, `place`): a sessions source's, a kind of Janus's own conversations (`janus`,
/// `chats` or `runs`, as its key `janus:<kind>:<run>` said) or a record directory (`records`, the
/// longest of the source's directories its key, a file's path, is under; none when it is under
/// none); every other item `whole`. What a sessions source stops reading goes by these, however
/// old the item.
pub fn items_say_where_they_came_from(tx: &Transaction) -> Result<usize> {
    let mut changed = super::add_columns(
        tx,
        "steward_items",
        &[("place_kind", "TEXT NOT NULL DEFAULT 'whole'"), ("place", "TEXT NOT NULL DEFAULT ''")],
    )?;
    let sources: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = 'steward_source'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (source, data) in sources {
        let v: serde_json::Value = serde_json::from_str(&data)?;
        if v["kind"] != "sessions" {
            continue;
        }
        let dirs: Vec<&str> =
            v["records"].as_array().into_iter().flatten().filter_map(|r| r["path"].as_str()).collect();
        let items: Vec<(String, String)> = tx
            .prepare("SELECT id, key FROM steward_items WHERE source = ?1")?
            .query_map([&source], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, key) in items {
            let (kind, place) = match key.strip_prefix("janus:").and_then(|rest| rest.split_once(':')) {
                Some((records, _)) => ("janus", records.to_string()),
                None => {
                    let dir = dirs.iter().filter(|d| Path::new(&key).starts_with(d)).max_by_key(|d| d.len());
                    ("records", dir.map(|d| d.to_string()).unwrap_or_default())
                }
            };
            changed += tx.execute(
                "UPDATE steward_items SET place_kind = ?2, place = ?3 WHERE id = ?1",
                rusqlite::params![id, kind, place],
            )?;
        }
    }
    Ok(changed)
}

/// Version 113: a connector keeps of how it is reached only what its preset does not say: the
/// transport of a server the person added, and an MCP server's sign-in (`login`, with a token's
/// `header`). A preset's transport, a mail server's or a Mac app's sign-in, and a header no token
/// goes in are dropped. How many sources changed.
pub fn connectors_keep_only_their_own_way(tx: &Transaction) -> Result<usize> {
    let sources: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = 'steward_source'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, data) in sources {
        let mut v: serde_json::Value = serde_json::from_str(&data)?;
        let Some(c) = v.get_mut("connector").and_then(|c| c.as_object_mut()) else { continue };
        let preset = c.get("preset").and_then(|p| p.as_str()).unwrap_or_default().to_string();
        let mcp = matches!(preset.as_str(), "github" | "notion" | "custom");
        let token = c.get("login").and_then(|l| l.as_str()) == Some("token");
        let mut drop = vec![];
        if preset != "custom" {
            drop.push("transport");
        }
        if !mcp {
            drop.push("login");
        }
        if !(mcp && token) {
            drop.push("header");
        }
        let before = c.len();
        for key in drop {
            c.remove(key);
        }
        if c.len() != before {
            changed += tx.execute(
                "UPDATE configs SET data = ?2 WHERE kind = 'steward_source' AND id = ?1",
                rusqlite::params![id, v.to_string()],
            )?;
        }
    }
    Ok(changed)
}

/// A connected account is collected as often as the person picks (`every`): each gets what its
/// preset was collected at until now, GitHub and Gmail every 5 minutes, Notion and a server the
/// person added every 15. An app on this Mac keeps its preset's, not stored.
pub fn accounts_pick_how_often(tx: &Transaction) -> Result<usize> {
    let sources: Vec<(String, String)> = tx
        .prepare("SELECT id, data FROM configs WHERE kind = 'steward_source'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, data) in sources {
        let mut v: serde_json::Value = serde_json::from_str(&data)?;
        let Some(c) = v.get_mut("connector").and_then(|c| c.as_object_mut()) else { continue };
        let every = match c.get("preset").and_then(|p| p.as_str()) {
            Some("github" | "gmail") => "5m",
            Some("notion" | "custom") => "15m",
            _ => continue,
        };
        if c.contains_key("every") {
            continue;
        }
        c.insert("every".into(), every.into());
        changed += tx.execute(
            "UPDATE configs SET data = ?2 WHERE kind = 'steward_source' AND id = ?1",
            rusqlite::params![id, v.to_string()],
        )?;
    }
    Ok(changed)
}

/// Data version 126: a message of the steward's conversation may tell of several of the runs'
/// events caught up at once (「期间有 N 件事」), so a team message is keyed by its run's event
/// (`run_id`, `seq`), not by its message. Where the runs' events were read up to is kept
/// (`steward_team_watch`), for Janus to go on from there when it starts again; an upgraded one
/// starts from the upgrade. A table already in this shape is left alone.
pub fn team_messages_catch_up_as_one(tx: &Transaction) -> Result<usize> {
    let keyed_by_message: bool = tx.query_row(
        "SELECT COUNT(*) > 0 FROM pragma_table_info('steward_team_messages') WHERE name = 'message' AND pk > 0",
        [],
        |r| r.get(0),
    )?;
    let mut changed = 0;
    if keyed_by_message {
        tx.execute_batch(
            "CREATE TABLE steward_team_messages_new (
               message TEXT NOT NULL, run_id TEXT NOT NULL, seq INTEGER NOT NULL, kind TEXT NOT NULL,
               n INTEGER NOT NULL, key TEXT, PRIMARY KEY (run_id, seq)
             );
             INSERT OR IGNORE INTO steward_team_messages_new (message, run_id, seq, kind, n, key)
               SELECT message, run_id, seq, kind, n, key FROM steward_team_messages;
             DROP TABLE steward_team_messages;
             ALTER TABLE steward_team_messages_new RENAME TO steward_team_messages;
             CREATE INDEX steward_team_messages_message ON steward_team_messages (message);",
        )?;
        changed += tx.query_row("SELECT COUNT(*) FROM steward_team_messages", [], |r| r.get::<_, i64>(0))? as usize;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS steward_team_watch (id INTEGER PRIMARY KEY CHECK (id = 1), read_to INTEGER NOT NULL);",
    )?;
    changed += tx.execute(
        "INSERT OR IGNORE INTO steward_team_watch (id, read_to) VALUES (1, ?1)",
        [janus_base::util::now_ms()],
    )?;
    Ok(changed)
}

/// Data version 156: what is wrong with Janus itself that the steward saw, until it is right again:
/// which kind of trouble, whose (`subject`: an Agent's or a source's id, empty where there is one)
/// and which window of a quota (`part`, else empty), since when, when the person was told and by which
/// message, and until when a quota's window runs (`until`), which is told of once.
pub const TROUBLES: &str = "CREATE TABLE IF NOT EXISTS steward_troubles (
                   kind TEXT NOT NULL, subject TEXT NOT NULL, part TEXT NOT NULL, since INTEGER NOT NULL,
                   told_at INTEGER, message TEXT, until INTEGER, PRIMARY KEY (kind, subject, part));";

/// Data version 157: whole sessions are kept, not only what the person said. Who agreed to the
/// steward before and has a sessions source, paused or not, is yet to be told (`sessionsUntold`).
pub fn who_agreed_is_told_sessions_are_kept(tx: &Transaction) -> Result<usize> {
    let reads: bool = tx.query_row(
        "SELECT COUNT(*) > 0 FROM configs WHERE kind = 'steward_source' AND data ->> '$.kind' = 'sessions'",
        [],
        |r| r.get(0),
    )?;
    super::super::edit_configs(tx, "steward", |_, o| {
        if o.contains_key("sessionsUntold") {
            return false;
        }
        let agreed = o.get("consentedAt").is_some_and(|at| !at.is_null());
        o.insert("sessionsUntold".into(), serde_json::json!(agreed && reads));
        true
    })
}

/// Data version 166: the steward reads what the person's chats and goal runs hold, not only where they
/// stand. Who agreed to it before is yet to be told (`chatsUntold`).
pub fn who_agreed_is_told_chats_are_read(tx: &Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "steward", |_, o| {
        if o.contains_key("chatsUntold") {
            return false;
        }
        let agreed = o.get("consentedAt").is_some_and(|at| !at.is_null());
        o.insert("chatsUntold".into(), serde_json::json!(agreed));
        true
    })
}

/// The steward hands work in a project only to 接口人, and in none only to an Agent: what it wrote
/// before and has not gone goes by that. A draft for a project is for 接口人, whoever it was for; one
/// for a temporary chat with a digital employee is for the Agent that one runs on (`Agents::of`). So
/// is one Janus stopped while sending, unless its run or chat is there. What went, or was dropped, is
/// as it was.
pub fn drafts_go_to_the_liaison(tx: &Transaction) -> Result<usize> {
    let employees = super::projects::configs(tx, "employee")?;
    let desk = employees.iter().find(|(_, e)| e["seed"]["id"] == "liaison").map_or("liaison", |(id, _)| id.as_str());
    let agents = super::projects::Agents::read(tx)?;
    let waiting: Vec<(String, String, String)> = tx
        .prepare(
            "SELECT id, project, who FROM steward_dispatches WHERE state = 'draft' OR (state = 'sending'
             AND NOT EXISTS (SELECT 1 FROM runs WHERE id = run_id) AND NOT EXISTS (SELECT 1 FROM solos WHERE id = run_id))",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, project, was) in waiting {
        let who: serde_json::Value = serde_json::from_str(&was).unwrap_or_default();
        let to = match project.as_str() {
            "" => serde_json::json!({ "agent": agents.of(&who) }),
            _ => serde_json::json!({ "employee": desk }),
        };
        if to != who {
            changed += tx.execute("UPDATE steward_dispatches SET who = ?2 WHERE id = ?1", [&id, &to.to_string()])?;
        }
    }
    Ok(changed)
}

/// Data version 169: what the steward found of the background is part of the goal it writes, said to be
/// a guess, and no longer kept apart (`context`).
pub fn background_goes_in_the_goal(tx: &Transaction) -> Result<usize> {
    let apart: bool = tx.query_row(
        "SELECT COUNT(*) > 0 FROM pragma_table_info('steward_dispatches') WHERE name = 'context'",
        [],
        |r| r.get(0),
    )?;
    if !apart {
        return Ok(0);
    }
    let changed = tx.execute(
        "UPDATE steward_dispatches SET goal = goal || char(10) || char(10) || '背景（推测）：' || char(10) || trim(context)
         WHERE trim(context) != ''",
        [],
    )?;
    super::drop_columns(tx, "steward_dispatches", &["context"])?;
    Ok(changed)
}

/// Data version 169: the activity rows that name who a piece of work is with tell 接口人 of a project
/// (`liaison`), a team in one (`team`, by name; empty where nothing says) and a chat, with the project it
/// is in (`project`, null for a temporary one) apart; and one stopped keeps why, which none was,
/// and whether it was rework, which could not be stopped then. By what
/// the steward dispatched as that run or chat, or as the chat that dispatched it.
pub fn activity_says_who_does_it(tx: &Transaction) -> Result<usize> {
    let employees = super::projects::configs(tx, "employee")?;
    let desk = employees.iter().find(|(_, e)| e["seed"]["id"] == "liaison").map_or("liaison", |(id, _)| id.as_str());
    let desk = serde_json::json!({ "employee": desk });
    let projects = super::projects::configs(tx, "project")?;
    let rows: Vec<(String, String, String)> = tx
        .prepare(
            "SELECT id, kind, data FROM steward_activity
             WHERE kind IN ('drafted', 'dispatched', 'relayed', 'answered', 'stopped', 'retried') AND json_valid(data)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, kind, was) in rows {
        let mut data: serde_json::Value = serde_json::from_str(&was)?;
        let run = data["run"].as_str().unwrap_or_default().to_string();
        let dispatch = data["dispatch"].as_str().unwrap_or_default().to_string();
        let Some(o) = data.as_object_mut() else { continue };
        match o.get("to").and_then(|to| to.as_str()) {
            Some("team") if !o.contains_key("team") => {
                let team: Option<String> = tx
                    .query_row(
                        "SELECT CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.team.name') END
                         FROM runs WHERE id = ?1",
                        [&run],
                        |r| r.get(0),
                    )
                    .optional()?
                    .flatten();
                o.insert("team".into(), team.unwrap_or_default().into());
            }
            Some("chat") if !o.contains_key("project") => {
                let sent: Option<(String, String)> = tx
                    .query_row(
                        "SELECT project, who FROM steward_dispatches
                         WHERE id = ?1 OR (?2 != '' AND run_id IN (?2, (SELECT chat_id FROM solos WHERE id = ?2)))
                         ORDER BY id = ?1 DESC, run_id = ?2 DESC LIMIT 1",
                        [&dispatch, &run],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let (project, who) = sent.unwrap_or_default();
                let named = projects.iter().find(|(id, _)| *id == project).and_then(|(_, p)| p["name"].as_str());
                let project = Some(named.unwrap_or(&project)).filter(|p| !p.is_empty());
                o.insert("project".into(), project.into());
                if project.is_some() && serde_json::from_str::<serde_json::Value>(&who).is_ok_and(|w| w == desk) {
                    o.insert("to".into(), "liaison".into());
                    o.remove("with");
                }
            }
            _ => {}
        }
        if kind == "stopped" && !o.contains_key("reason") {
            o.insert("reason".into(), serde_json::Value::Null);
            o.insert("rework".into(), false.into());
        }
        let now = data.to_string();
        if serde_json::from_str::<serde_json::Value>(&was)? != data {
            changed += tx.execute("UPDATE steward_activity SET data = ?2 WHERE id = ?1", [&id, &now])?;
        }
    }
    Ok(changed)
}

/// Data version 170: a reply keeps the collaboration tools its run called (`calls`); of those before,
/// nobody noted them.
pub fn replies_keep_their_calls(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "steward_messages", &[("calls", "TEXT NOT NULL DEFAULT '[]'")])?;
    Ok(0)
}
