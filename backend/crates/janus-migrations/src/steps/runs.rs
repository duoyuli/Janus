//! Runs' data versions: the branch a worktree run goes back to (10), who a goal run is for (19),
//! what an attempt leaves called its outputs (77), the task of each piece of a delivery's evidence
//! (79), the verdict of each finished independent verification (80), its members snapshot named
//! `members` (81), a consolidation's kind, folders and inbox entries named `consolidation` (84),
//! the working directory an attempt records named `workdir`, without the lines written about
//! it (87), its members named `member` where they were `agent` (89), its subtasks named
//! `subtask` where they were `task` (91), the Agent its members and attempts ran on named as
//! the screens name it (92), its events, states and the values they hold named as the
//! screens name them (94), its record, outputs and folders named as the screens name them
//! (95), chats, Loops' sessions and consolidations moved out to `solos` (97), and the logs and
//! commands that are a run's or a Solo's naming the record they belong to (98), and the start of
//! an MCP call naming its server (142), and each run's start saying where it changes files (160), and which chat dispatched a record (161), and
//! that it was the lead a request came back to the person from (171).

use anyhow::{Context, Result};
use rusqlite::{Transaction, params};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Data version 3.
pub const COMMANDS_KEEP_STATE: &str = "ALTER TABLE commands ADD COLUMN state TEXT NOT NULL DEFAULT 'done';";
/// Data version 4.
pub const NO_LEASES: &str = "DROP TABLE IF EXISTS leases;";
/// Data version 12.
pub const RUNS_HAVE_A_KIND: &str = "ALTER TABLE runs ADD COLUMN kind TEXT NOT NULL DEFAULT 'goal';";
/// Data version 18.
pub const NO_TIME_OR_COST_LIMITS: &str = "INSERT INTO events (run_id, seq, ts, type, actor, text)
               SELECT id, (SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE run_id = runs.id),
                      CAST(strftime('%s', 'now') AS INTEGER) * 1000, 'run.interrupted', 'janus',
                      '任务不再有时间和费用上限：等你追加预算的任务改为已中断，可以从中断处继续'
               FROM runs WHERE status = 'waiting_input';
             UPDATE runs SET status = 'interrupted' WHERE status = 'waiting_input';
             UPDATE runs SET config = json_remove(config, '$.costLimitUsd') WHERE json_type(config, '$.costLimitUsd') IS NOT NULL;";
/// Data version 30.
pub const LOOP_SESSIONS_ARE_NOT_DISPATCHED: &str = "UPDATE runs SET loop_id = NULL WHERE kind = 'loop';";
/// Data version 110: a dispatch key is unique among the runs one kind of origin (the Loops, the
/// steward) dispatched to a team, so a Loop's key and the steward's never take each other's place.
pub const DISPATCH_KEYS_BY_ORIGIN: &str = "DROP INDEX IF EXISTS runs_dispatch_key;
             CREATE UNIQUE INDEX runs_dispatch_key ON runs (json_extract(snapshot, '$.team.id'), origin, dispatch_key)
               WHERE dispatch_key IS NOT NULL;";
/// Data version 119: the person's message to the lead carries the questions it handed them that are
/// still open (`data.questions`, their keys), and the lead withdraws those it answers; it no
/// longer withdraws them all when sent. The questions such a message withdrew (`data.withdrew`)
/// are no longer read and go.
pub const MESSAGES_WITHDRAW_NO_QUESTIONS: &str = "UPDATE events SET data = json_remove(data, '$.withdrew')
             WHERE type = 'user.message' AND json_valid(data) AND json_type(data, '$.withdrew') IS NOT NULL;";
/// Data version 130: `read_artifact` without an artifact lists them, so the calls recorded of the
/// tool that did (`janus.list_artifacts`) are its calls, and a turn's summary counts them as it did.
/// The calls of `janus.edit_artifact` stay: `publish_artifact` does its work now, but a turn counts
/// what it published apart, and those turns did not count these.
pub const LISTING_ARTIFACTS_IS_READING: &str =
    "UPDATE events SET data = json_set(data, '$.tool', 'janus.read_artifact')
             WHERE type IN ('tool.started', 'tool.completed') AND data LIKE '%janus.list_artifacts%'
               AND json_valid(data) AND json_extract(data, '$.tool') = 'janus.list_artifacts';";
/// Data version 160: each goal run's start says where it changes files and why (`data.place`). A run in
/// a copy got one because every team did (`team`); one in the folder itself had no Git (`no_git`) or
/// no commit (`no_commit`) to make a copy from, or is from before there were copies (`clean`).
pub const WHERE_RUNS_WORK: &str = "UPDATE events SET data = json_set(data, '$.place', json_object('why', CASE
                 WHEN json_extract(data, '$.worktree.repo') IS NOT NULL THEN 'team'
                 WHEN COALESCE(json_extract(data, '$.git'), 0) = 0 THEN 'no_git'
                 WHEN COALESCE(json_extract(data, '$.baseRef'), '') = '' THEN 'no_commit'
                 ELSE 'clean' END))
             WHERE owner = 'run' AND type = 'run.created' AND json_valid(data)
               AND COALESCE(json_extract(data, '$.kind'), 'goal') = 'goal'
               AND json_type(data, '$.place') IS NULL;";
/// Data version 31.
pub const INBOX_MARKS: &str = "CREATE TABLE IF NOT EXISTS inbox_marks (key TEXT PRIMARY KEY, snoozed_until INTEGER, ignored INTEGER NOT NULL DEFAULT 0);";
/// Data version 35.
pub const RUN_INDEXES: &str = "CREATE INDEX IF NOT EXISTS runs_listed ON runs (kind, created_at, id);
             CREATE INDEX IF NOT EXISTS runs_queue ON runs (status, created_at, id);";

/// Data version 136: the sidebar sorts every goal run and chat by project from these alone
/// (`RecordsDb::record_heads`). A snapshot that is no JSON names no project: read as it is, one
/// such row stopped the upgrade.
pub const RECORD_HEADS: &str = "CREATE INDEX IF NOT EXISTS runs_heads
               ON runs (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, created_at, id, status);
             CREATE INDEX IF NOT EXISTS solos_heads
               ON solos (kind, CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, created_at, id, status);";

/// Data version 142: the indexes that read a record's project (versions 132, 134 and 136) as a
/// release candidate made them, before they minded a snapshot that is no JSON. Dropped, and made
/// again by `RECORD_HEADS` and `DISPATCH_KEYS_BY_PROJECT`.
pub const NO_PROJECT_INDEXES: &str = "DROP INDEX IF EXISTS runs_heads; DROP INDEX IF EXISTS solos_heads;
             DROP INDEX IF EXISTS runs_dispatch_key; DROP INDEX IF EXISTS solos_dispatch_key;";
pub const DISPATCH_KEYS_BY_PROJECT: &str = "CREATE UNIQUE INDEX runs_dispatch_key
               ON runs (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, origin, dispatch_key) WHERE dispatch_key IS NOT NULL;
             CREATE UNIQUE INDEX solos_dispatch_key
               ON solos (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, origin, dispatch_key) WHERE dispatch_key IS NOT NULL;";

/// Data version 161: a record says which chat dispatched it (`chat_id`), and the indexes the sidebar
/// sorts by carry it.
pub fn chats_dispatch(tx: &Transaction) -> Result<usize> {
    for table in ["runs", "solos"] {
        super::add_columns(tx, table, &[("chat_id", "TEXT")])?;
    }
    tx.execute_batch(
        "DROP INDEX IF EXISTS runs_heads; DROP INDEX IF EXISTS solos_heads;
         CREATE INDEX runs_heads
           ON runs (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, created_at, id, status, chat_id);
         CREATE INDEX solos_heads
           ON solos (kind, CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, created_at, id, status, chat_id);
         CREATE INDEX IF NOT EXISTS runs_chat ON runs (chat_id) WHERE chat_id IS NOT NULL;
         CREATE INDEX IF NOT EXISTS solos_chat ON solos (chat_id) WHERE chat_id IS NOT NULL;",
    )?;
    Ok(0)
}

/// Data version 142: an agent's call of an MCP tool says whose it is from its start (`data.mcp`), as
/// it says once it is over: the server of the call that ended under the same id.
pub fn started_calls_name_their_server(tx: &Transaction) -> Result<usize> {
    let of = |kind: &str, more: &str| -> Result<Vec<(i64, String, String)>> {
        Ok(tx
            .prepare(&format!(
                "SELECT rowid, record_id, data FROM events WHERE type = ?1 AND CASE WHEN json_valid(data) THEN {more} ELSE 0 END"
            ))?
            .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let mut servers = std::collections::HashMap::new();
    for (_, record, data) in of("tool.call", "json_type(data, '$.mcp') = 'object'")? {
        let mut d: Value = serde_json::from_str(&data)?;
        if let Some(id) = d["callId"].as_str().map(str::to_owned) {
            servers.insert((record, id), d["mcp"].take());
        }
    }
    let mut changed = 0;
    for (rowid, record, data) in
        of("tool.started", "json_extract(data, '$.live') = 1 AND json_type(data, '$.mcp') IS NULL")?
    {
        let mut d: Value = serde_json::from_str(&data)?;
        let Some(id) = d["callId"].as_str().map(str::to_owned) else { continue };
        let Some(mcp) = servers.get(&(record, id)) else { continue };
        d["mcp"] = mcp.clone();
        changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
    }
    Ok(changed)
}

/// Data version 78: a collaborator's `board_post` is progress or a note; what it has to wait on the
/// lead for is a question. Blockers from before read as notes.
pub const BOARD_POSTS_HAVE_NO_BLOCKER: &str = "UPDATE events SET data = json_set(data, '$.kind', 'note')
             WHERE type = 'board.posted' AND json_extract(data, '$.kind') = 'blocker';";
/// Data version 76: `run.failed` keeps its reason apart (`data.reason`, see `status::RecordFailure`)
/// so each reader words it in their language. Events from before take the reason their text was
/// written with, and an error taken from that text when they kept none.
pub const RUN_FAILURES_HAVE_A_REASON: &str = "UPDATE events SET data = json_set(
                 CASE WHEN json_extract(COALESCE(data, '{}'), '$.error') IS NULL
                      THEN json_set(COALESCE(data, '{}'), '$.error',
                                    replace(substr(text, instr(text, '：') + 1), '。再发一条消息会重新打开会话', ''))
                      ELSE data END,
                 '$.reason',
                 CASE WHEN text LIKE '对话的会话结束了%' THEN 'session_ended'
                      WHEN text LIKE '任务没能开始%' THEN 'not_started'
                      ELSE 'failed' END)
             WHERE type = 'run.failed' AND json_extract(COALESCE(data, '{}'), '$.reason') IS NULL;";
/// Data version 50.
pub const CHATS_SAY_WITH_WHOM_AND_WHERE: &str =
    "UPDATE runs SET config = json_set(config, '$.chat', json('{\"with\":\"role\",\"dir\":\"own\"}'))
             WHERE kind = 'chat' AND json_type(config, '$.chat') IS NULL;";

/// Data version 10: a run in a worktree records the branch accepting brings its result back to
/// (`runs.config.worktree.branch`, `null` for a detached `HEAD`). Runs from before take the branch
/// the checkout is on now when the run's start is in its history, so replaying the run's commits
/// there replays only them; otherwise `null`, and accepting such a run leaves merging its commit
/// to the person unless the checkout is detached where the run can fast-forward it.
pub fn record_source_branch(tx: &rusqlite::Transaction) -> Result<usize> {
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs WHERE json_extract(config, '$.worktree.repo') IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<serde_json::Value>(&config) else { continue };
        if config["worktree"].get("branch").is_some() {
            continue;
        }
        let repo = PathBuf::from(config["worktree"]["repo"].as_str().unwrap_or_default());
        let base = config["baseRef"].as_str().unwrap_or_default();
        // The branch checked out in the repository; none on a detached `HEAD`.
        let head = janus_base::git::read(&repo, &["symbolic-ref", "-q", "HEAD"]);
        let branch = head.and_then(|h| h.trim().strip_prefix("refs/heads/").map(str::to_owned)).filter(|b| {
            let tip = janus_base::git::read(
                &repo,
                &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{b}^{{commit}}")],
            );
            tip.is_some_and(|tip| {
                !base.is_empty()
                    && janus_base::git::read(&repo, &["merge-base", "--is-ancestor", base, tip.trim()]).is_some()
            })
        });
        config["worktree"]["branch"] = serde_json::json!(branch);
        tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", rusqlite::params![config.to_string(), id])?;
        changed += 1;
    }
    Ok(changed)
}

/// Data version 19: `runs` records who a goal run is for (`origin`, `loop_id`) and a Loop's
/// dispatch key and source, the key unique in its workspace. Columns already there are left alone,
/// so it can run again.
pub fn add_run_origin(tx: &Transaction) -> Result<usize> {
    let added = super::add_columns(
        tx,
        "runs",
        &[
            ("origin", "TEXT NOT NULL DEFAULT 'user'"),
            ("loop_id", "TEXT"),
            ("dispatch_key", "TEXT"),
            ("source_url", "TEXT"),
        ],
    )?;
    tx.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS runs_dispatch_key ON runs (json_extract(config, '$.workspace.id'), dispatch_key)
           WHERE dispatch_key IS NOT NULL;
         CREATE INDEX IF NOT EXISTS runs_loop ON runs (loop_id) WHERE loop_id IS NOT NULL;",
    )?;
    Ok(added)
}

/// Data version 23: a run member names its agent connection `connection` (it said `runtime`) and
/// its name `connection_name` (`runtime_name`); `runtime` is what the connection runs, Codex or
/// Claude Code (it said `kind`).
pub fn rename_member_connection(tx: &Transaction) -> Result<usize> {
    super::super::edit(tx, super::super::Target::RunMember, |m| {
        if m.contains_key("connection") {
            return false;
        }
        let connection = m.remove("runtime").unwrap_or_default();
        let name = m.remove("runtime_name").unwrap_or_default();
        let runtime = m.remove("kind").unwrap_or_default();
        m.insert("connection".into(), connection);
        m.insert("connection_name".into(), name);
        m.insert("runtime".into(), runtime);
        true
    })
}

/// Data version 24: a run records the language its sessions are told things in (`lang`); runs from
/// before were told them in Chinese and English mixed, and go on in Chinese.
pub fn add_run_lang(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE runs SET config = json_set(config, '$.lang', 'zh') WHERE json_extract(config, '$.lang') IS NULL",
        [],
    )?)
}

/// Data version 77: what an attempt leaves (its report and diffs) is its outputs, no longer its
/// artifacts, which now name the pages agents publish. The table is renamed, the events that
/// announced each one take the new kind (`output.created`), and each run's `artifacts/` folder
/// moves to `outputs/`, with the paths the table and the run's events recorded under it. The
/// folders of then: `data/<runs|chats|loops|dreams>/<run>/`. Without a home (the dry run) no file
/// moves; one already moved, or with something at its new place, is left alone, so it can run
/// again.
pub fn artifacts_become_outputs(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let table: bool =
        tx.query_row("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'artifacts'", [], |r| {
            r.get(0)
        })?;
    if table {
        tx.execute_batch("ALTER TABLE artifacts RENAME TO outputs;")?;
    }
    let mut changed = tx.execute("UPDATE events SET type = 'output.created' WHERE type = 'artifact.created'", [])?;
    let runs: Vec<(String, String)> = tx
        .prepare("SELECT id, kind FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut moves = vec![];
    for (id, kind) in runs {
        let dir = match kind.as_str() {
            "goal" => "runs",
            "chat" => "chats",
            "loop" => "loops",
            "dream" => "dreams",
            _ => continue,
        };
        let (from, to) = (format!("/data/{dir}/{id}/artifacts/"), format!("/data/{dir}/{id}/outputs/"));
        changed += tx.execute(
            "UPDATE outputs SET path = replace(path, ?1, ?2) WHERE run_id = ?3 AND instr(path, ?1) > 0",
            params![from, to, id],
        )?;
        changed += tx.execute(
            "UPDATE events SET data = replace(data, ?1, ?2), text = replace(text, ?1, ?2)
             WHERE run_id = ?3 AND (instr(data, ?1) > 0 OR instr(text, ?1) > 0)",
            params![from, to, id],
        )?;
        if let Some(home) = home {
            let data = home.join("data").join(dir).join(&id);
            moves.push((data.join("artifacts"), data.join("outputs")));
        }
    }
    // The files last: a failure above leaves every folder where the database still says it is.
    for (old, new) in moves {
        if old.is_dir() && !new.exists() {
            janus_base::sys::rename(&old, &new).with_context(|| format!("没能把 {} 改名为 outputs", old.display()))?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Data version 79: each piece of a delivery's evidence names its task in a field (`task`), as its
/// risks do. Deliveries from before wrote the task in front of the text (「T1：…」, in any
/// language); the id is moved out of the text, and a piece with no id in front stays as it was.
pub fn delivery_evidence_names_its_task(tx: &Transaction) -> Result<usize> {
    let rows: Vec<(i64, String)> = tx
        .prepare("SELECT rowid, data FROM events WHERE type = 'run.delivered' AND data IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (rowid, data) in rows {
        let Ok(mut d) = serde_json::from_str::<serde_json::Value>(&data) else { continue };
        let mut moved = false;
        for e in d["evidence"].as_array_mut().into_iter().flatten().filter(|e| e.get("task").is_none()) {
            let piece = e["text"].as_str().unwrap_or_default().to_string();
            let Some((task, rest)) = piece.split_once('：') else { continue };
            let mut chars = task.chars();
            let is_id = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
                && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-');
            if is_id {
                e["task"] = serde_json::json!(task);
                e["text"] = serde_json::json!(rest);
                moved = true;
            }
        }
        if moved {
            changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
        }
    }
    Ok(changed)
}

/// Data version 80: every finished independent verification records its verdict with its
/// conclusion (`task.succeeded`'s `verdict`), so the app reads it and no reader judges it again.
/// Conclusions from before 2026-11-18 kept none; they take the verdict as it was judged then: any
/// unmet check among the task's criteria, or fewer checks than criteria, rejects the work, and
/// otherwise it is approved. A task's criteria are its last ones on the board before the
/// conclusion: from `orchestration.accepted`, revised by a rework's `task.reopened`.
pub fn verifications_record_their_verdict(tx: &Transaction) -> Result<usize> {
    use serde_json::Value;
    /// One event this step reads; `step` is what it is to the step: 0 a board's tasks, 1 a
    /// rework, 2 a conclusion.
    struct Row {
        rowid: i64,
        run: String,
        step: i64,
        task: Option<String>,
        data: Option<String>,
    }
    let rows: Vec<Row> = tx
        .prepare(
            "SELECT rowid, run_id, CASE type WHEN 'orchestration.accepted' THEN 0 WHEN 'task.reopened' THEN 1 ELSE 2 END,
                    task, data FROM events
             WHERE type IN ('orchestration.accepted', 'task.reopened', 'task.succeeded') ORDER BY run_id, seq",
        )?
        .query_map([], |r| Ok(Row { rowid: r.get(0)?, run: r.get(1)?, step: r.get(2)?, task: r.get(3)?, data: r.get(4)? }))?
        .collect::<rusqlite::Result<_>>()?;
    // Per run: each verification task's number of criteria.
    let mut criteria: std::collections::HashMap<(String, String), usize> = Default::default();
    let mut changed = 0;
    for Row { rowid, run, step, task, data } in rows {
        let Some(mut d) = data.and_then(|d| serde_json::from_str::<Value>(&d).ok()) else { continue };
        match step {
            0 => {
                for t in d["tasks"].as_array().into_iter().flatten() {
                    let id = t["id"].as_str().unwrap_or_default().to_string();
                    let n = t["accept"].as_array().map_or(0, Vec::len);
                    if t["verifies"].as_str().is_some_and(|v| !v.is_empty()) {
                        criteria.insert((run.clone(), id), n);
                    } else {
                        criteria.remove(&(run.clone(), id));
                    }
                }
            }
            1 => {
                let key = (run.clone(), task.unwrap_or_default());
                let n = d["accept"].as_array().map_or(0, Vec::len);
                if n > 0
                    && let Some(c) = criteria.get_mut(&key)
                {
                    *c = n;
                }
            }
            _ => {
                let Some(&n) = criteria.get(&(run.clone(), task.unwrap_or_default())) else { continue };
                if d["verdict"].is_string() {
                    continue;
                }
                let checks = d["checks"].as_array().cloned().unwrap_or_default();
                let unmet = checks.len() < n || checks.iter().take(n).any(|c| c["passed"] != Value::Bool(true));
                d["verdict"] = serde_json::json!(if unmet { "rejected" } else { "approved" });
                changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
            }
        }
    }
    Ok(changed)
}

/// Data version 81: a run's snapshot of its members is `members`, as the glossary and the code
/// call them (成员); it was `team`, a word the screens use for a workspace. A config that has
/// `members` already is left as it is.
pub fn snapshot_members_are_members(tx: &Transaction) -> Result<usize> {
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, config) in rows {
        let Ok(serde_json::Value::Object(mut c)) = serde_json::from_str::<serde_json::Value>(&config) else { continue };
        if c.contains_key("members") {
            continue;
        }
        let Some(members) = c.remove("team") else { continue };
        c.insert("members".into(), members);
        changed += tx.execute(
            "UPDATE runs SET config = ?1 WHERE id = ?2",
            params![serde_json::Value::Object(c).to_string(), id],
        )?;
    }
    Ok(changed)
}

/// Data version 84: a consolidation of a workspace's team memory is a run of kind `consolidation`,
/// as the screens (整理, Consolidate), the routes and the events call it; it was `dream`. Its runs
/// and the `run.created` that announced each take the new kind; the inbox entries the person put
/// off or ignored, keyed `<run>/dream` and `<run>/dream_failed`, are `<run>/consolidated` and
/// `<run>/consolidation_failed`; its folders in `data/`, `work/` and `logs/` move from `dreams/` to
/// `consolidations/`, its session's log from `dream.log` to `consolidation.log`, and the paths the
/// run recorded under them follow. Without a home (the dry run) no file moves; a folder already
/// moved, or with something at its new place, is left alone, so it can run again.
pub fn dreams_become_consolidations(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let ids: Vec<String> = tx
        .prepare("SELECT id FROM runs WHERE kind = 'dream'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for id in &ids {
        let map = [(format!("/dreams/{id}"), format!("/consolidations/{id}"))];
        for (table, owner, columns) in [
            ("runs", "id", &["cwd", "config"][..]),
            ("events", "run_id", &["text", "data"][..]),
            ("outputs", "run_id", &["path"][..]),
        ] {
            let rows: Vec<(i64, Vec<Option<String>>)> = tx
                .prepare(&format!("SELECT rowid, {} FROM {table} WHERE {owner} = ?1", columns.join(", ")))?
                .query_map([id], |r| {
                    Ok((r.get(0)?, (1..=columns.len()).map(|i| r.get(i)).collect::<rusqlite::Result<_>>()?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            for (rowid, values) in rows {
                for (column, value) in columns.iter().zip(values) {
                    let Some(new) = value.as_deref().and_then(|v| super::super::relocate::replace_paths(v, &map))
                    else {
                        continue;
                    };
                    changed +=
                        tx.execute(&format!("UPDATE {table} SET {column} = ?1 WHERE rowid = ?2"), params![new, rowid])?;
                }
            }
        }
    }
    changed += tx.execute("UPDATE runs SET kind = 'consolidation' WHERE kind = 'dream'", [])?;
    changed += tx.execute(
        "UPDATE events SET data = json_set(data, '$.kind', 'consolidation')
         WHERE type = 'run.created' AND json_valid(data) AND json_extract(data, '$.kind') = 'dream'",
        [],
    )?;
    changed += tx.execute(
        "UPDATE inbox_marks SET key = substr(key, 1, length(key) - length('/dream')) || '/consolidated'
         WHERE substr(key, -length('/dream')) = '/dream'",
        [],
    )?;
    changed += tx.execute(
        "UPDATE inbox_marks SET key = substr(key, 1, length(key) - length('/dream_failed')) || '/consolidation_failed'
         WHERE substr(key, -length('/dream_failed')) = '/dream_failed'",
        [],
    )?;
    let Some(home) = home else { return Ok(changed) };
    // The files last: a failure above leaves every folder where the database still says it is.
    for category in ["data", "work", "logs"] {
        changed += move_folder(&home.join(category).join("dreams"), &home.join(category).join("consolidations"))?;
    }
    let all: Vec<String> = tx
        .prepare("SELECT id FROM runs WHERE kind = 'consolidation'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in all {
        let logs = home.join("logs/consolidations").join(id);
        let (old, new) = (logs.join("dream.log"), logs.join("consolidation.log"));
        if old.is_file() && !new.exists() {
            janus_base::sys::rename(&old, &new)
                .with_context(|| format!("没能把 {} 改名为 consolidation.log", old.display()))?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Move folder `old` to `new`: whole when `new` is not there, otherwise each entry that `new` does
/// not have yet; `old` goes once it is empty. Returns how many moved.
pub(super) fn move_folder(old: &Path, new: &Path) -> Result<usize> {
    if !old.is_dir() {
        return Ok(0);
    }
    if !new.exists() {
        janus_base::sys::rename(old, new)
            .with_context(|| format!("没能把 {} 移到 {}", old.display(), new.display()))?;
        return Ok(1);
    }
    let mut moved = 0;
    for entry in std::fs::read_dir(old)?.flatten() {
        let to = new.join(entry.file_name());
        if !to.exists() {
            janus_base::sys::rename(entry.path(), &to)
                .with_context(|| format!("没能把 {} 移到 {}", entry.path().display(), to.display()))?;
            moved += 1;
        }
    }
    let _ = janus_base::sys::remove_file(old.join(".DS_Store"));
    let _ = std::fs::remove_dir(old);
    Ok(moved)
}

/// Data version 87: the working directory an attempt ran in is its `workdir`, as the glossary
/// calls it (工作目录); the column `attempts.workspace` was named by the word the screens' teams
/// were called by, and is renamed. The Chinese lines written about a working directory
/// (`data.workspace`, a text) go: `attempt.started`'s 「工作目录 …」 is its `path` in other words,
/// a goal run's `run.created` note is its `worktree` and `baseRef` in other words, and the view
/// writes both in the reader's language. The team a queued run is for (`run.queued`'s) stays.
pub fn workdirs_are_workdirs(tx: &Transaction) -> Result<usize> {
    let mut changed = super::rename_column(tx, "attempts", "workspace", "workdir")?;
    changed += tx.execute(
        "UPDATE events SET data = json_remove(data, '$.workspace')
         WHERE type IN ('attempt.started', 'run.created') AND json_valid(data)
           AND json_type(data, '$.workspace') = 'text'",
        [],
    )?;
    Ok(changed)
}

/// Data version 89: a run's member is `member` where it was `agent`, freeing that word for an
/// Agent (what the screens call 「Agent」, stored as a connection until version 90). The column of
/// the member an attempt ran as (`attempts.agent`) and of the member an event is for
/// (`events.to_agent`) are renamed; a member session's phase is `member.status` (it was
/// `agent.status`); the member an orchestration gave each task (`orchestration.accepted`'s
/// `tasks[].agent`), a task went to (`task.assigned`'s `agent`) and an approval or a form came
/// from (`approval.requested`'s and `input.requested`'s `agent`) are `member`; and the upstream
/// member a handoff came from (`context.handoff`'s `fromAgent`) is `fromMember`. A key already
/// renamed is left as it is.
pub fn agents_become_members(tx: &Transaction) -> Result<usize> {
    let mut changed = super::rename_column(tx, "attempts", "agent", "member")?;
    changed += super::rename_column(tx, "events", "to_agent", "to_member")?;
    changed += tx.execute("UPDATE events SET type = 'member.status' WHERE type = 'agent.status'", [])?;
    for (kinds, from, to) in [
        ("'task.assigned', 'approval.requested', 'input.requested'", "agent", "member"),
        ("'context.handoff'", "fromAgent", "fromMember"),
    ] {
        changed += tx.execute(
            &format!(
                "UPDATE events SET data = json_remove(json_set(data, '$.{to}', json_extract(data, '$.{from}')), '$.{from}')
                 WHERE type IN ({kinds}) AND json_valid(data)
                   AND json_type(data, '$.{from}') IS NOT NULL AND json_type(data, '$.{to}') IS NULL"
            ),
            [],
        )?;
    }
    let accepted: Vec<(String, i64, String)> = tx
        .prepare("SELECT run_id, seq, data FROM events WHERE type = 'orchestration.accepted' AND json_valid(data)")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (run, seq, data) in accepted {
        let Ok(mut d) = serde_json::from_str::<serde_json::Value>(&data) else { continue };
        let mut renamed = false;
        for t in d["tasks"].as_array_mut().into_iter().flatten() {
            let Some(t) = t.as_object_mut() else { continue };
            if t.contains_key("member") {
                continue;
            }
            if let Some(member) = t.remove("agent") {
                t.insert("member".into(), member);
                renamed = true;
            }
        }
        if renamed {
            changed += tx.execute(
                "UPDATE events SET data = ?1 WHERE run_id = ?2 AND seq = ?3",
                params![d.to_string(), run, seq],
            )?;
        }
    }
    Ok(changed)
}

/// Data version 91: a subtask is `subtask` where it was `task`, as the screens call it (「子任务」,
/// Subtask), leaving 「任务」 to a run. The column naming the subtask of an attempt, an event, an
/// output and a verification (`task`) is renamed; the subtask events `task.*` are `subtask.*`;
/// the subtasks an orchestration accepted, a subtask made ready and a resumed run restored
/// (`orchestration.accepted`'s, `task.ready`'s and `run.recovered`'s `tasks`) are `subtasks`; the
/// subtask of each risk, piece of evidence and acceptance record of a delivery, and of each
/// verification in that record (`run.delivered`), is `subtask`; and the arguments the lead and the
/// collaborators gave the board's tools, as their calls recorded them (`tool.started`'s and
/// `tool.completed`'s `args`), name a subtask `subtask`, a list of them `subtasks`, and the member
/// of each subtask orchestrated `member` (it was `assignee`). A key already renamed stays.
pub fn tasks_become_subtasks(tx: &Transaction) -> Result<usize> {
    use serde_json::Value;
    /// Rename key `from` of `v` to `to`, when it has `from` and not `to`.
    fn rename(v: &mut Value, from: &str, to: &str) -> bool {
        let Some(o) = v.as_object_mut() else { return false };
        if o.contains_key(to) {
            return false;
        }
        let Some(x) = o.remove(from) else { return false };
        o.insert(to.into(), x);
        true
    }
    let mut changed = 0;
    for table in ["attempts", "events", "outputs", "verifications"] {
        changed += super::rename_column(tx, table, "task", "subtask")?;
    }
    changed += tx.execute("UPDATE events SET type = 'subtask.' || substr(type, 6) WHERE type LIKE 'task.%'", [])?;
    // What each event is to the step: 0 a list of subtasks under `tasks`, 1 a delivery, 2 a tool call.
    let rows: Vec<(i64, i64, Option<String>, String)> = tx
        .prepare(
            "SELECT rowid,
                    CASE WHEN type IN ('orchestration.accepted', 'subtask.ready', 'run.recovered') THEN 0
                         WHEN type = 'run.delivered' THEN 1 ELSE 2 END,
                    json_extract(data, '$.tool'), data FROM events
             WHERE type IN ('orchestration.accepted', 'subtask.ready', 'run.recovered', 'run.delivered', 'tool.started', 'tool.completed')
               AND json_valid(data)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rowid, step, tool, data) in rows {
        let Ok(mut d) = serde_json::from_str::<Value>(&data) else { continue };
        let renamed = match (step, tool.as_deref()) {
            (0, _) => rename(&mut d, "tasks", "subtasks"),
            (1, _) => {
                let mut any = false;
                for list in ["risks", "evidence", "acceptance"] {
                    for x in d.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
                        any |= rename(x, "task", "subtask");
                        for v in x.get_mut("verifications").and_then(Value::as_array_mut).into_iter().flatten() {
                            any |= rename(v, "task", "subtask");
                        }
                    }
                }
                any
            }
            (_, Some(tool)) => match (tool, d.get_mut("args")) {
                ("janus.board" | "janus.reply" | "janus.retry" | "janus.amend", Some(args)) => {
                    rename(args, "task", "subtask")
                }
                ("janus.cancel", Some(args)) => rename(args, "tasks", "subtasks"),
                ("janus.orchestrate", Some(args)) => {
                    let mut any = rename(args, "tasks", "subtasks");
                    for t in args.get_mut("subtasks").and_then(Value::as_array_mut).into_iter().flatten() {
                        any |= rename(t, "assignee", "member");
                    }
                    any
                }
                _ => false,
            },
            _ => false,
        };
        if renamed {
            changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
        }
    }
    Ok(changed)
}

/// Data version 92: a run says which Agent ran its work as the screens do. Each member of its
/// snapshot (`runs.config.members[]`) writes its keys in camelCase like the rest of the snapshot,
/// its Agent's kind (Agent 类型) under `kind` and its digital employee under `employee`, as a
/// team's members do: `runtime`, `agent_name`, `employee_prompt` and `employee_id` become `kind`,
/// `agentName`, `employeePrompt` and `employee`. The column of the Agent an attempt ran on,
/// `attempts.runtime`, is `agent`; `attempt.started` names that Agent `agentName` and the working
/// directory `workdir`, where they were `runtime` and `path`. What has the new names already is
/// left alone, so it can run again.
pub fn members_and_attempts_name_their_agent(tx: &Transaction) -> Result<usize> {
    use serde_json::Value;
    let mut changed = super::rename_column(tx, "attempts", "runtime", "agent")?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        let mut any = false;
        for m in config.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(m) = m.as_object_mut() else { continue };
            for (from, to) in [
                ("runtime", "kind"),
                ("agent_name", "agentName"),
                ("employee_prompt", "employeePrompt"),
                ("employee_id", "employee"),
            ] {
                if let Some(v) = m.remove(from) {
                    m.insert(to.into(), v);
                    any = true;
                }
            }
        }
        if any {
            changed += tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", params![config.to_string(), id])?;
        }
    }
    for (from, to) in [("runtime", "agentName"), ("path", "workdir")] {
        changed += tx.execute(
            &format!(
                "UPDATE events SET data = json_remove(json_set(data, '$.{to}', json_extract(data, '$.{from}')), '$.{from}')
                 WHERE type = 'attempt.started' AND json_valid(data) AND json_type(data, '$.{from}') IS NOT NULL"
            ),
            [],
        )?;
    }
    Ok(changed)
}

/// Data version 94: a run's events, states and the values they hold are named as the screens name
/// them. The person accepting a run is `run.accepted` (it was `risk.accepted`); what a member says,
/// thinks and plans is `member.message`, `member.thought` and `member.plan` (they were `agent.*`),
/// like `member.status`; taking a session over and handing it back are `session.taken_over` and
/// `session.handed_back` (they were `control.taken` and `control.released`), and the commands
/// recorded for those actions are `takeOver` and `handBack` (they were `takeover` and `release`). A
/// run starting is `starting` where it was `planning`, in `runs.status` and in what a resumed run
/// restored (`run.recovered`'s `phase`); a session waiting for the person's approval is
/// `waiting_for_approval` (`member.status`'s `phase`, it was `waiting_approval`); both events then
/// name the key by what it holds, a run's or a member's status: `status` (it was `phase`); a
/// delivery that changed the person's folder directly is `in_place` (`run.delivered`'s
/// `merge.state`, it was `inPlace`); Janus's collaboration text recorded for a session is the channel `collaboration`
/// (`session.prompt`'s `channel`, it was `system`). What the lead wrote for each subtask is its
/// `description`: in the subtasks an orchestration accepted (it was `desc`), in a subtask sent back
/// with new words (`subtask.reopened`), in an orchestration refused (`orchestration.rejected`'s
/// `submitted`) and in the arguments `orchestrate` and `retry` were called with (`tool.started`'s
/// and `tool.completed`'s `args`), where it was `instructions`. A key already renamed stays.
pub fn events_follow_the_screens(tx: &Transaction) -> Result<usize> {
    use serde_json::Value;
    /// Rename key `from` of `v` to `to`, when it has `from` and not `to`.
    fn rename(v: &mut Value, from: &str, to: &str) -> bool {
        let Some(o) = v.as_object_mut() else { return false };
        if o.contains_key(to) {
            return false;
        }
        let Some(x) = o.remove(from) else { return false };
        o.insert(to.into(), x);
        true
    }
    /// Rename key `from` to `to` in each subtask of the list `v[list]`.
    fn each(v: &mut Value, list: &str, from: &str, to: &str) -> bool {
        let mut any = false;
        for t in v.get_mut(list).and_then(Value::as_array_mut).into_iter().flatten() {
            any |= rename(t, from, to);
        }
        any
    }
    let mut changed = 0;
    for (from, to) in [
        ("risk.accepted", "run.accepted"),
        ("agent.message", "member.message"),
        ("agent.thought", "member.thought"),
        ("agent.plan", "member.plan"),
        ("control.taken", "session.taken_over"),
        ("control.released", "session.handed_back"),
    ] {
        changed += tx.execute("UPDATE events SET type = ?2 WHERE type = ?1", params![from, to])?;
    }
    changed += tx.execute("UPDATE runs SET status = 'starting' WHERE status = 'planning'", [])?;
    for (from, to) in [("takeover", "takeOver"), ("release", "handBack")] {
        changed += tx.execute(
            "UPDATE commands SET result = json_set(result, '$.type', ?2)
             WHERE json_valid(result) AND json_extract(result, '$.type') = ?1",
            params![from, to],
        )?;
    }
    for (kind, path, from, to) in [
        ("member.status", "$.phase", "waiting_approval", "waiting_for_approval"),
        ("run.recovered", "$.phase", "planning", "starting"),
        ("run.delivered", "$.merge.state", "inPlace", "in_place"),
        ("session.prompt", "$.channel", "system", "collaboration"),
    ] {
        changed += tx.execute(
            &format!(
                "UPDATE events SET data = json_set(data, '{path}', ?2)
                 WHERE type = ?1 AND json_valid(data) AND json_extract(data, '{path}') = ?3"
            ),
            params![kind, to, from],
        )?;
    }
    // With their values renamed, the keys follow.
    for kind in ["member.status", "run.recovered"] {
        changed += tx.execute(
            "UPDATE events SET data = json_remove(json_set(data, '$.status', json_extract(data, '$.phase')), '$.phase')
             WHERE type = ?1 AND json_valid(data) AND json_type(data, '$.phase') IS NOT NULL
               AND json_type(data, '$.status') IS NULL",
            [kind],
        )?;
    }
    // What each event is to the step: 0 an orchestration accepted, 1 a subtask reopened, 2 an
    // orchestration refused, 3 a tool call.
    let rows: Vec<(i64, i64, Option<String>, String)> = tx
        .prepare(
            "SELECT rowid,
                    CASE type WHEN 'orchestration.accepted' THEN 0 WHEN 'subtask.reopened' THEN 1
                              WHEN 'orchestration.rejected' THEN 2 ELSE 3 END,
                    json_extract(data, '$.tool'), data FROM events
             WHERE type IN ('orchestration.accepted', 'subtask.reopened', 'orchestration.rejected', 'tool.started', 'tool.completed')
               AND json_valid(data)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rowid, step, tool, data) in rows {
        let Ok(mut d) = serde_json::from_str::<Value>(&data) else { continue };
        let renamed = match (step, tool.as_deref()) {
            (0, _) => each(&mut d, "subtasks", "desc", "description"),
            (1, _) => rename(&mut d, "instructions", "description"),
            (2, _) => d.get_mut("submitted").is_some_and(|s| each(s, "subtasks", "instructions", "description")),
            (_, Some("janus.orchestrate")) => {
                d.get_mut("args").is_some_and(|a| each(a, "subtasks", "instructions", "description"))
            }
            (_, Some("janus.retry")) => d.get_mut("args").is_some_and(|a| rename(a, "instructions", "description")),
            _ => false,
        };
        if renamed {
            changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
        }
    }
    Ok(changed)
}

/// Data version 95: a run's record and files are named as the screens and the glossary name them.
/// The columns `runs.cwd` and `runs.config` are `workdir` (工作目录, where its sessions work) and
/// `snapshot` (快照), and the dispatch key's index reads the new column; the working directory
/// `run.created` recorded is `workdir` too (it was `cwd`); in the snapshot, the
/// language its sessions are told things in is `language` (it was `lang`) and the token usage
/// reference is `tokenReference` (it was `tokenLimit`). What a subtask's attempt and the whole run
/// changed are outputs of kind `subtask_changes` and `run_changes` (they were `git_diff` and
/// `run_diff`), in the table, in the `output.created` that announced each and in the deliverables
/// of `run.delivered`. A goal run's folders in `data/`, `work/` and `logs/` move from `runs/`, the
/// word for every kind of run, to `goals/`, and its lead's conversation log from `lead-chat.log`
/// (a chat is a kind of run) to `lead-conversation.log`; the paths recorded under them follow, git
/// learns where each worktree went, and Claude Code's projects follow their folders. A setting
/// `run_token_budget` in `config.toml` is `run_token_reference`. A key already renamed is left
/// alone; without a home (the dry run) no file moves and no path is rewritten.
pub fn run_records_named_as_shown(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    use serde_json::Value;
    let mut changed = super::rename_column(tx, "runs", "cwd", "workdir")?;
    changed += super::rename_column(tx, "runs", "config", "snapshot")?;
    changed += tx.execute(
        "UPDATE events SET data = json_remove(json_set(data, '$.workdir', json_extract(data, '$.cwd')), '$.cwd')
         WHERE type = 'run.created' AND json_valid(data) AND json_type(data, '$.cwd') IS NOT NULL
           AND json_type(data, '$.workdir') IS NULL",
        [],
    )?;
    tx.execute_batch(
        "DROP INDEX IF EXISTS runs_dispatch_key;
         CREATE UNIQUE INDEX IF NOT EXISTS runs_dispatch_key ON runs (json_extract(snapshot, '$.team.id'), dispatch_key)
           WHERE dispatch_key IS NOT NULL;",
    )?;
    let runs: Vec<(String, String, String)> = tx
        .prepare("SELECT id, kind, snapshot FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, _, snapshot) in &runs {
        let Ok(Value::Object(mut s)) = serde_json::from_str::<Value>(snapshot) else { continue };
        let mut renamed = false;
        for (from, to) in [("lang", "language"), ("tokenLimit", "tokenReference")] {
            if !s.contains_key(to)
                && let Some(v) = s.remove(from)
            {
                s.insert(to.into(), v);
                renamed = true;
            }
        }
        if renamed {
            changed +=
                tx.execute("UPDATE runs SET snapshot = ?1 WHERE id = ?2", params![Value::Object(s).to_string(), id])?;
        }
    }
    for (from, to) in [("git_diff", "subtask_changes"), ("run_diff", "run_changes")] {
        changed += tx.execute("UPDATE outputs SET kind = ?2 WHERE kind = ?1", params![from, to])?;
        changed += tx.execute(
            "UPDATE events SET data = json_set(data, '$.kind', ?2)
             WHERE type = 'output.created' AND json_valid(data) AND json_extract(data, '$.kind') = ?1",
            params![from, to],
        )?;
    }
    let deliveries: Vec<(i64, String)> = tx
        .prepare("SELECT rowid, data FROM events WHERE type = 'run.delivered' AND json_valid(data)")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rowid, data) in deliveries {
        let Ok(mut d) = serde_json::from_str::<Value>(&data) else { continue };
        let mut renamed = false;
        for x in d.get_mut("deliverables").and_then(Value::as_array_mut).into_iter().flatten() {
            let to = match x["kind"].as_str() {
                Some("git_diff") => "subtask_changes",
                Some("run_diff") => "run_changes",
                _ => continue,
            };
            x["kind"] = Value::from(to);
            renamed = true;
        }
        if renamed {
            changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
        }
    }
    let Some(home) = home else { return Ok(changed) };
    changed += config_file_names_the_reference(&home.join("config.toml"))?;
    // The folders as they are at version 95. The lead's log is renamed in its old folder first, so
    // its recorded path takes both changes.
    let at = |p: &str| home.join(p);
    let mut plan = super::super::relocate::Relocation::default();
    for run in names(&at("logs/runs")) {
        let logs = at("logs/runs").join(run);
        plan.mv(logs.join("lead-chat.log"), logs.join("lead-conversation.log"));
    }
    for category in ["data", "work", "logs"] {
        plan.mv(at(category).join("runs"), at(category).join("goals"));
    }
    for (id, kind, snapshot) in &runs {
        if kind != "goal" {
            continue;
        }
        let repo =
            serde_json::from_str::<Value>(snapshot).unwrap_or_default()["worktree"]["repo"].as_str().map(PathBuf::from);
        plan.workdir(at("work/runs").join(id), at("work/goals").join(id), repo);
    }
    let projects: Vec<PathBuf> =
        names(&at("data/agents")).iter().map(|a| at("data/agents").join(a).join("config/projects")).collect();
    let columns: super::super::relocate::PathColumns = &[
        ("runs", &["workdir", "snapshot"]),
        ("attempts", &["workdir"]),
        ("outputs", &["path"]),
        ("events", &["text", "data"]),
    ];
    changed += plan.apply(tx, home, columns, &[at("data/agents"), at("data/library/servers")], &projects)?;
    Ok(changed)
}

/// Version 95's change to `config.toml`, a file the person may have written: the line that sets
/// `run_token_budget` sets `run_token_reference`, the rest of the file as it was. A file that sets
/// the new name already, or neither, is left alone.
fn config_file_names_the_reference(file: &Path) -> Result<usize> {
    let Ok(text) = std::fs::read_to_string(file) else { return Ok(0) };
    let sets = |line: &str, key: &str| {
        line.trim_start().strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    if !text.lines().any(|l| sets(l, "run_token_budget")) || text.lines().any(|l| sets(l, "run_token_reference")) {
        return Ok(0);
    }
    let renamed: String = text
        .split_inclusive('\n')
        .map(|l| match l.find("run_token_budget") {
            Some(at) if sets(l, "run_token_budget") => {
                format!("{}run_token_reference{}", &l[..at], &l[at + "run_token_budget".len()..])
            }
            _ => l.to_string(),
        })
        .collect();
    std::fs::write(file, renamed).with_context(|| format!("没能改写 {}", file.display()))?;
    Ok(1)
}

/// The names in a directory, Finder's `.DS_Store` aside; none when it is not there.
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != ".DS_Store").collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Data version 97: a chat, a Loop's session and a consolidation are Solos, kept in their own
/// table `solos` (`id`, `kind`, `title`, `workdir`, `snapshot`, `status`, `created_at`); `runs`
/// keeps the goals alone and loses its `kind`. The two share `events`, which says whose log each
/// event is in (`owner`: `run` or `solo`) and no longer points into `runs`; so does `commands`.
/// A Loop names its session's Solo (`solo`, which was `run`). How many rows moved.
pub fn solos_leave_runs(tx: &Transaction) -> Result<usize> {
    let loops = super::super::edit_configs(tx, "loop", |_, o| match o.remove("run") {
        Some(id) => {
            o.insert("solo".into(), id);
            true
        }
        None => false,
    })?;
    let has_kind: bool =
        tx.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('runs') WHERE name = 'kind'", [], |r| r.get(0))?;
    if !has_kind {
        return Ok(loops);
    }
    tx.execute_batch(
        "CREATE TABLE solos (
           id TEXT PRIMARY KEY,
           kind TEXT NOT NULL,
           title TEXT NOT NULL,
           workdir TEXT NOT NULL,
           snapshot TEXT NOT NULL,
           status TEXT NOT NULL,
           created_at INTEGER NOT NULL
         );
         CREATE INDEX solos_listed ON solos (kind, created_at, id);
         INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at)
           SELECT id, kind, goal, workdir, snapshot, status, created_at FROM runs WHERE kind != 'goal';

         CREATE TABLE events_owned (
           run_id TEXT NOT NULL,
           seq INTEGER NOT NULL,
           ts INTEGER NOT NULL,
           type TEXT NOT NULL,
           actor TEXT NOT NULL,
           to_member TEXT,
           subtask TEXT,
           attempt INTEGER,
           text TEXT NOT NULL,
           data TEXT,
           owner TEXT NOT NULL,
           PRIMARY KEY (run_id, seq)
         );
         INSERT INTO events_owned (run_id, seq, ts, type, actor, to_member, subtask, attempt, text, data, owner)
           SELECT run_id, seq, ts, type, actor, to_member, subtask, attempt, text, data,
                  CASE WHEN run_id IN (SELECT id FROM solos) THEN 'solo' ELSE 'run' END
           FROM events;
         DROP TABLE events;
         ALTER TABLE events_owned RENAME TO events;
         CREATE INDEX events_type_ts ON events (type, ts);

         CREATE TABLE commands_owned (
           run_id TEXT NOT NULL,
           command_id TEXT NOT NULL,
           result TEXT NOT NULL,
           created_at INTEGER NOT NULL,
           state TEXT NOT NULL DEFAULT 'done',
           PRIMARY KEY (run_id, command_id)
         );
         INSERT INTO commands_owned SELECT run_id, command_id, result, created_at, state FROM commands;
         DROP TABLE commands;
         ALTER TABLE commands_owned RENAME TO commands;

         DELETE FROM runs WHERE kind != 'goal';
         DROP INDEX runs_listed;
         ALTER TABLE runs DROP COLUMN kind;
         CREATE INDEX runs_listed ON runs (created_at, id);",
    )?;
    let moved: i64 = tx.query_row("SELECT COUNT(*) FROM solos", [], |r| r.get(0))?;
    Ok(loops + moved as usize)
}

/// Data version 98: `events` and `commands` belong to a run or a Solo, so the column naming it is
/// `record_id`, where it was `run_id`; the keys and indexes follow the column. How many columns
/// were renamed; none when they already were.
pub fn logs_name_their_record(tx: &Transaction) -> Result<usize> {
    Ok(super::rename_column(tx, "events", "run_id", "record_id")?
        + super::rename_column(tx, "commands", "run_id", "record_id")?)
}

/// Data version 107: a mark of the inbox is one of two, put off or ignored (`state`), and names the
/// run its entry belongs to (`run`, the part of the key before its `/`, as keys were made then). A
/// row that was both is ignored; one that was neither is no mark. A table already in this shape is
/// left alone.
pub fn inbox_marks_name_their_run(tx: &Transaction) -> Result<usize> {
    let done: bool =
        tx.query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('inbox_marks') WHERE name = 'run'", [], |r| r.get(0))?;
    if done {
        return Ok(0);
    }
    tx.execute_batch(
        "CREATE TABLE inbox_marks_new (
           key TEXT PRIMARY KEY,
           run TEXT NOT NULL,
           state TEXT NOT NULL,
           snoozed_until INTEGER
         );
         INSERT INTO inbox_marks_new (key, run, state, snoozed_until)
           SELECT key, substr(key, 1, instr(key, '/') - 1),
                  CASE WHEN ignored != 0 THEN 'ignored' ELSE 'snoozed' END,
                  CASE WHEN ignored != 0 THEN NULL ELSE snoozed_until END
           FROM inbox_marks WHERE (ignored != 0 OR snoozed_until IS NOT NULL) AND instr(key, '/') > 1;",
    )?;
    let kept: i64 = tx.query_row("SELECT COUNT(*) FROM inbox_marks_new", [], |r| r.get(0))?;
    tx.execute_batch(
        "DROP TABLE inbox_marks;
         ALTER TABLE inbox_marks_new RENAME TO inbox_marks;
         CREATE INDEX inbox_marks_run ON inbox_marks (run);",
    )?;
    Ok(kept as usize)
}

/// Data version 118: each merge-back that recorded a result (`run.merged`, `run.accepted`) records
/// where the run's commits on the branch start (`onto`), so a consolidation leaves Janus's runs'
/// commits out of the repository's commits it is told. Merge-backs from before did not record the
/// branch's tip they were brought onto; they take where that merge-back started from instead:
/// the run's last result on the same branch, or the run's start (`snapshot.baseRef`). A result
/// replayed onto commits the person made meanwhile counts those commits as the run's.
pub fn merges_say_where_the_runs_commits_start(tx: &Transaction) -> Result<usize> {
    use std::collections::HashMap;
    let rows: Vec<(i64, String, String, Option<String>)> = tx
        .prepare(
            "SELECT e.rowid, e.record_id, e.data, json_extract(r.snapshot, '$.baseRef')
             FROM events e JOIN runs r ON r.id = e.record_id
             WHERE e.owner = 'run' AND e.type IN ('run.merged', 'run.accepted') AND json_valid(e.data)
             ORDER BY e.record_id, e.seq",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut last: HashMap<(String, String), String> = HashMap::new();
    let mut changed = 0;
    for (rowid, run, data, base) in rows {
        let Ok(mut d) = serde_json::from_str::<serde_json::Value>(&data) else { continue };
        let (Some(result), Some(branch)) = (d["result"].as_str(), d["branch"].as_str()) else { continue };
        let (result, key) = (result.to_string(), (run, branch.to_string()));
        if d.get("onto").is_none() {
            let onto = last.get(&key).cloned().or(base.clone()).unwrap_or_default();
            d["onto"] = serde_json::json!(onto);
            changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
        }
        last.insert(key, result);
    }
    Ok(changed)
}

/// Data version 125: what a subtask's traces show that is no mismatch has its own field
/// (`traceNotes`), apart from where its result disagrees with the working directory
/// (`traceGaps`), in its conclusion (`subtask.succeeded`) and in a delivery's acceptance records.
/// Since data version 124 the files a subtask changed outside the working directory were one more
/// line of `traceGaps`; that line moves. Every record that has `traceGaps` gets `traceNotes`.
pub fn trace_notes_leave_trace_gaps(tx: &Transaction) -> Result<usize> {
    const OUTSIDE: [&str; 2] = ["改了工作目录之外的文件：", "Changed files outside the working directory: "];
    let split = |r: &mut serde_json::Value| {
        let Some(gaps) = r["traceGaps"].as_array().cloned() else { return };
        let (notes, gaps): (Vec<_>, Vec<_>) =
            gaps.into_iter().partition(|g| g.as_str().is_some_and(|g| OUTSIDE.iter().any(|p| g.starts_with(p))));
        r["traceGaps"] = serde_json::json!(gaps);
        r["traceNotes"] = serde_json::json!(notes);
    };
    let rows: Vec<(i64, String)> = tx
        .prepare(
            "SELECT rowid, data FROM events
             WHERE type IN ('subtask.succeeded', 'run.delivered') AND json_valid(data)",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (rowid, data) in rows {
        let Ok(mut d) = serde_json::from_str::<serde_json::Value>(&data) else { continue };
        let before = d.clone();
        split(&mut d);
        for a in d.get_mut("acceptance").and_then(|a| a.as_array_mut()).into_iter().flatten() {
            split(a);
        }
        if d != before {
            changed += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), rowid])?;
        }
    }
    Ok(changed)
}

/// Version 127: each `run.merge_handed_back` says where bringing the result back stopped
/// (`data.at`); the ones before it are taken as stopped at a delivery, which holds as before.
pub fn merge_handbacks_say_where(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE events SET data = json_set(data, '$.at', 'delivery')
         WHERE type = 'run.merge_handed_back' AND json_valid(data) AND json_extract(data, '$.at') IS NULL",
        [],
    )?)
}

/// Data version 128: where the lead last read the board (`lead_read_to`, an event seq), so a lead
/// that comes back after a restart gets what came in since then. A run already there reads from
/// the upgrade on; a column already there is left alone, so it can run again.
pub fn lead_reads_the_board_to(tx: &Transaction) -> Result<usize> {
    if super::add_columns(tx, "runs", &[("lead_read_to", "INTEGER NOT NULL DEFAULT 0")])? == 0 {
        return Ok(0);
    }
    Ok(tx.execute(
        "UPDATE runs SET lead_read_to = (SELECT COALESCE(MAX(seq), 0) FROM events WHERE record_id = runs.id)",
        [],
    )?)
}

/// Data version 129: the title the person gives a goal run (`title`, empty while its goal names
/// it). A run already there has none: how many runs that is. A column already there is left alone,
/// so it can run again.
pub fn runs_take_a_title(tx: &Transaction) -> Result<usize> {
    if super::add_columns(tx, "runs", &[("title", "TEXT NOT NULL DEFAULT ''")])? == 0 {
        return Ok(0);
    }
    Ok(tx.query_row("SELECT COUNT(*) FROM runs", [], |r| r.get::<_, i64>(0))? as usize)
}

/// Data version 163: how a turn after a delivery found the person's folder (`folder_found`, none while no such
/// turn is on), for the restart that cuts it off. A column already there is left alone, so it can run again.
pub fn turns_keep_how_they_found_the_folder(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "runs", &[("folder_found", "TEXT")])?;
    Ok(0)
}

/// Data version 167: every question, approval and form has a number in the record it is of, and in the
/// chat that heard it first (`firstAsked`), from 1 and never given twice (`request_numbers`). Those from
/// before are numbered in the order they were asked; what is numbered already keeps its number, so it
/// can run again.
pub fn requests_take_numbers(tx: &Transaction) -> Result<usize> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS request_numbers (
           place TEXT NOT NULL, n INTEGER NOT NULL, record_id TEXT NOT NULL, key TEXT NOT NULL,
           PRIMARY KEY (place, n), UNIQUE (place, record_id, key));",
    )?;
    let asked: Vec<(String, Option<String>, String)> = tx
        .prepare(
            "SELECT record_id, data ->> '$.firstAsked.chat', data ->> '$.key' FROM events
             WHERE type IN ('question.asked', 'question.escalated', 'approval.requested', 'input.requested')
               AND json_valid(data) AND COALESCE(data ->> '$.key', '') != ''
             ORDER BY ts, record_id, seq",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut numbered = 0;
    for (record, chat, key) in asked {
        for place in std::iter::once(record.as_str()).chain(chat.as_deref()) {
            numbered += tx.execute(
                "INSERT OR IGNORE INTO request_numbers (place, n, record_id, key)
                 SELECT ?1, (SELECT COALESCE(MAX(n), 0) + 1 FROM request_numbers WHERE place = ?1), ?2, ?3
                 WHERE EXISTS (SELECT 1 FROM runs WHERE id = ?1 UNION ALL SELECT 1 FROM solos WHERE id = ?1)",
                params![place, record, key],
            )?;
        }
    }
    Ok(numbered)
}

/// Data version 171: `question.returned` says when it was the run's own lead that left the request to the person
/// (`data.lead`): the last request under its key before it says who heard it first (`firstAsked`), and the lead is
/// no chat. One that says so already is left as it is, so it can run again.
pub fn returned_requests_say_it_was_the_lead(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE events AS back SET data = json_set(data, '$.lead', json('true'))
         WHERE type = 'question.returned'
           AND CASE WHEN json_valid(data) THEN json_type(data, '$.lead') IS NULL ELSE 0 END
           AND (SELECT json_type(asked.data, '$.firstAsked') = 'object' AND asked.data ->> '$.firstAsked.chat' IS NULL
                FROM events asked
                WHERE asked.record_id = back.record_id AND asked.seq < back.seq
                  AND asked.type IN ('question.escalated', 'approval.requested')
                  AND CASE WHEN json_valid(asked.data) THEN asked.data ->> '$.key' = back.data ->> '$.key' ELSE 0 END
                ORDER BY asked.seq DESC LIMIT 1)",
        [],
    )?)
}
