//! Runs' data versions: the branch a worktree run goes back to (10), and who a goal run is for (19).

use anyhow::Result;
use rusqlite::Transaction;
use std::path::PathBuf;

/// Data version 3.
pub(crate) const COMMANDS_KEEP_STATE: &str = "ALTER TABLE commands ADD COLUMN state TEXT NOT NULL DEFAULT 'done';";
/// Data version 4.
pub(crate) const NO_LEASES: &str = "DROP TABLE IF EXISTS leases;";
/// Data version 12.
pub(crate) const RUNS_HAVE_A_KIND: &str = "ALTER TABLE runs ADD COLUMN kind TEXT NOT NULL DEFAULT 'goal';";
/// Data version 18.
pub(crate) const NO_TIME_OR_COST_LIMITS: &str = "INSERT INTO events (run_id, seq, ts, type, actor, text)
               SELECT id, (SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE run_id = runs.id),
                      CAST(strftime('%s', 'now') AS INTEGER) * 1000, 'run.interrupted', 'janus',
                      '任务不再有时间和费用上限：等你追加预算的任务改为已中断，可以从中断处继续'
               FROM runs WHERE status = 'waiting_input';
             UPDATE runs SET status = 'interrupted' WHERE status = 'waiting_input';
             UPDATE runs SET config = json_remove(config, '$.costLimitUsd') WHERE json_type(config, '$.costLimitUsd') IS NOT NULL;";
/// Data version 30.
pub(crate) const LOOP_SESSIONS_ARE_NOT_DISPATCHED: &str = "UPDATE runs SET loop_id = NULL WHERE kind = 'loop';";
/// Data version 31.
pub(crate) const INBOX_MARKS: &str = "CREATE TABLE IF NOT EXISTS inbox_marks (key TEXT PRIMARY KEY, snoozed_until INTEGER, ignored INTEGER NOT NULL DEFAULT 0);";
/// Data version 35.
pub(crate) const RUN_INDEXES: &str = "CREATE INDEX IF NOT EXISTS runs_listed ON runs (kind, created_at, id);
             CREATE INDEX IF NOT EXISTS runs_queue ON runs (status, created_at, id);";
/// Data version 76: `run.failed` keeps its reason apart (`data.reason`, see `status::RunFailure`)
/// so each reader words it in their language. Events from before take the reason their text was
/// written with, and an error taken from that text when they kept none.
pub(crate) const RUN_FAILURES_HAVE_A_REASON: &str = "UPDATE events SET data = json_set(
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
pub(crate) const CHATS_SAY_WITH_WHOM_AND_WHERE: &str =
    "UPDATE runs SET config = json_set(config, '$.chat', json('{\"with\":\"role\",\"dir\":\"own\"}'))
             WHERE kind = 'chat' AND json_type(config, '$.chat') IS NULL;";

/// Data version 10: a run in a worktree records the branch accepting brings its result back to
/// (`runs.config.worktree.branch`, `null` for a detached `HEAD`). Runs from before take the branch
/// the checkout is on now when the run's start is in its history, so replaying the run's commits
/// there replays only them; otherwise `null`, and accepting such a run leaves merging its commit
/// to the person unless the checkout is detached where the run can fast-forward it.
// @project-doc docs/architecture/20261031-data_model.md#migrations
pub(crate) fn record_source_branch(tx: &rusqlite::Transaction) -> Result<usize> {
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
        let head = crate::git::read(&repo, &["symbolic-ref", "-q", "HEAD"]);
        let branch = head.and_then(|h| h.trim().strip_prefix("refs/heads/").map(str::to_owned)).filter(|b| {
            let tip =
                crate::git::read(&repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{b}^{{commit}}")]);
            tip.is_some_and(|tip| {
                !base.is_empty()
                    && crate::git::read(&repo, &["merge-base", "--is-ancestor", base, tip.trim()]).is_some()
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
pub(crate) fn add_run_origin(tx: &Transaction) -> Result<usize> {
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
pub(crate) fn rename_member_connection(tx: &Transaction) -> Result<usize> {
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
pub(crate) fn add_run_lang(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE runs SET config = json_set(config, '$.lang', 'zh') WHERE json_extract(config, '$.lang') IS NULL",
        [],
    )?)
}
