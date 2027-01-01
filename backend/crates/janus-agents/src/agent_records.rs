//! The agent's own records of its sessions, in its configuration directory inside Janus home
//! (`CLAUDE_CONFIG_DIR` or `CODEX_HOME`, `Layout::agent_config`; never the person's own `~/.claude`
//! or `~/.codex`): which files belong to a session, and the tokens they say it used so far. How a
//! kind's records add up is its driver's (`Records::usage`); this file follows the files.
//!
//! - Claude Code: `projects/<project>/<session>.jsonl` and its subagents'
//!   `projects/<project>/<session>/subagents/*.jsonl`. Each `assistant` line carries
//!   `message.usage` and `message.model`; one response is written on several lines, so a response
//!   (`message.id` with `requestId`, or `requestRef` in later versions) counts once, its last line.
//! - Codex: `sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<session>.jsonl` (the ACP session id is the
//!   Codex thread id). `token_count` events carry the thread's running total; its `input_tokens`
//!   include the cache reads and writes, which are taken out as the runtime does. The model is the
//!   latest `turn_context`'s.
//!
//! Files are only read, from where the last read stopped; a line still being written waits for the
//! next read. The readings are cumulative per session and model, recorded as `session.usage` with
//! `source: "records"`; the usage ledger turns them into increments.

use crate::kinds::AgentKind;
use crate::usage::Tokens;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How often a running turn's records are read.
pub const EVERY: std::time::Duration = std::time::Duration::from_secs(20);

/// What the lines of one kind's records add up to, as its driver reads them.
pub trait UsageRecords: Send {
    /// The files of session `sid` in the agent configuration directory `config` that are not yet
    /// among `known` (the ones followed so far, in the order found).
    fn discover(&self, config: &Path, sid: &str, known: &[PathBuf]) -> Vec<PathBuf>;

    /// Add one line of the records.
    fn take(&mut self, line: &Value);

    /// What each model used so far.
    fn by_model(&self) -> BTreeMap<String, Tokens>;
}

/// Remove what the agent kept of `sessions` in its configuration directory `config`: what every
/// kind keeps there (`Profile::session_dirs`), such as Claude Code's
/// `projects/<project>/<session>.jsonl` (with `<session>/` beside it) and `session-env/<session>/`,
/// Codex's `sessions/<date>/rollout-<time>-<session>.jsonl`, Pi's
/// `sessions/<project>/<time>_<session>.jsonl`, Antigravity's
/// `antigravity-cli/{conversations,implicit,annotations,brain}/<session>…`, Grok's
/// `sessions/<project>/<session>/`. OpenCode's, in a database under its HOME, are left there.
pub fn forget(config: &Path, sessions: &HashSet<String>) {
    fn walk(dir: &Path, sessions: &HashSet<String>, depth: u8) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if sessions.iter().any(|s| of_session(&name, s)) {
                janus_base::layout::remove(&e.path());
            } else if depth > 0 && e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), sessions, depth - 1);
            }
        }
    }
    if sessions.is_empty() {
        return;
    }
    let mut tops: Vec<&str> = AgentKind::ALL.iter().flat_map(|k| k.profile().session_dirs).copied().collect();
    tops.sort();
    tops.dedup();
    for top in tops {
        walk(&config.join(top), sessions, 4);
    }
}

/// The folders in `config` of the sessions that worked in `dir`, a directory in Janus home, or below
/// it (`Profile::session_folders`). An agent names one after the path it was started with or the one the
/// system resolves it to.
fn projects_of(config: &Path, home: &Path, dir: &Path) -> Vec<PathBuf> {
    let Ok(below) = dir.strip_prefix(home) else { return vec![] };
    let resolved = home.real_path().unwrap_or_else(|_| home.to_path_buf()).join(below);
    let paths = [dir.written(), resolved.written()];
    let mut found = vec![];
    for folders in AgentKind::ALL.iter().filter_map(|k| k.profile().session_folders.as_ref()) {
        for e in std::fs::read_dir(config.join(folders.dir)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) && paths.iter().any(|p| (folders.within)(&name, p)) {
                found.push(e.path());
            }
        }
    }
    found
}

/// Remove the folders in `config` of sessions that worked in `dir`, a directory in Janus home, or
/// below it, once no file is left in them. One that still holds something stays whole: a session
/// that is not Janus's to forget, or what Claude Code remembers of the directory.
pub fn forget_dir(config: &Path, home: &Path, dir: &Path) {
    fn holds_nothing(dir: &Path) -> bool {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.into_iter().all(|e| {
                e.is_ok_and(|e| {
                    e.file_name() == ".DS_Store" || e.file_type().is_ok_and(|t| t.is_dir()) && holds_nothing(&e.path())
                })
            })
        })
    }
    for project in projects_of(config, home, dir) {
        if holds_nothing(&project) {
            janus_base::layout::remove(&project);
        }
    }
}

/// Remove every session in `config` that worked in `dir`, a directory in Janus home only
/// configuration checks work in.
pub fn forget_checks(config: &Path, home: &Path, dir: &Path) {
    for project in projects_of(config, home, dir) {
        janus_base::layout::remove(&project);
    }
}

/// Copy the record of session `sid` from one agent's configuration directory to another's of the
/// same `kind`, over one left there before, so the session goes on under the other account. Only
/// the session's own files (with its subagents' beside it) go, never a link and nothing of the
/// account's. False when there is nothing to copy: a kind whose sessions do not go on this way, or
/// no record of it.
pub fn carry(kind: AgentKind, from: &Path, to: &Path, sid: &str) -> std::io::Result<bool> {
    fn file(from: &Path, to: &Path) -> std::io::Result<()> {
        // Whole or not at all: an agent reads it as soon as it is there.
        let part = to.with_extension("janus-part");
        std::fs::copy(from, &part)?;
        janus_base::sys::rename(&part, to)
    }
    /// What `dir` holds of the session (all of it once `inside` it), into the same place below `to`.
    fn walk(dir: &Path, to: &Path, sid: &str, depth: u8, inside: bool) -> std::io::Result<bool> {
        let Ok(entries) = std::fs::read_dir(dir) else { return Ok(false) };
        let mut found = false;
        for e in entries.flatten() {
            let (name, kind) = (e.file_name(), e.file_type()?);
            let its = inside || of_session(&name.to_string_lossy(), sid);
            if kind.is_file() && its && Path::new(&name).extension().is_some_and(|x| x == "jsonl") {
                std::fs::create_dir_all(to)?;
                file(&e.path(), &to.join(&name))?;
                found |= !inside;
            } else if kind.is_dir() && depth > 0 {
                found |= walk(&e.path(), &to.join(&name), sid, depth - 1, its)?;
            }
        }
        Ok(found)
    }
    let Some(records) = kind.profile().records.as_ref().filter(|r| r.carries && from != to) else { return Ok(false) };
    if sid.is_empty() || Path::new(sid).file_name().and_then(|n| n.to_str()) != Some(sid) {
        return Ok(false);
    }
    let top = records.layout.dir;
    walk(&from.join(top), &to.join(top), sid, records.layout.depth + 2, false)
}

/// Whether an agent of `kind` that goes back into any session (`Profile::reopens_gone`) no longer has the
/// record of session `sid` in `config`.
pub fn missing(kind: AgentKind, config: &Path, sid: &str) -> bool {
    let p = kind.profile();
    let Some(records) = p.records.as_ref().filter(|_| p.reopens_gone) else { return false };
    find(&config.join(records.layout.dir), records.layout.depth + 1, &|name| of_session(name, sid)).is_none()
}

/// Whether a file or directory name in the agent's configuration directory is session `sid`'s:
/// `<sid>`, `<sid>.jsonl`, Codex's `rollout-<time>-<sid>.jsonl`, Pi's `<time>_<sid>.jsonl`, or
/// Antigravity's `<sid>.pb` and `<sid>.pbtxt`.
pub(crate) fn of_session(name: &str, sid: &str) -> bool {
    let file = [".jsonl", ".pbtxt", ".pb"].iter().find_map(|ext| name.strip_suffix(ext)).unwrap_or(name);
    !sid.is_empty() && (file == sid || file.strip_suffix(sid).is_some_and(|rest| rest.ends_with(['-', '_'])))
}

/// Counts a record line gives: every part reported, so adding them never leaves one unreported.
pub(crate) fn counts(input: i64, output: i64, cache_read: i64, cache_write: i64, thought: i64, total: i64) -> Tokens {
    Tokens {
        input: Some(input),
        output: Some(output),
        cached_read: Some(cache_read),
        cached_write: Some(cache_write),
        thought: Some(thought),
        total: Some(total),
    }
}

/// One file read so far: up to `offset`, the end of its last whole line.
struct Tail {
    path: PathBuf,
    offset: u64,
}

impl Tail {
    /// The whole lines appended since the last read; `None` when the file shrank (it was rewritten).
    fn lines(&mut self) -> Option<Vec<String>> {
        let Ok(mut file) = std::fs::File::open(&self.path) else { return Some(vec![]) };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            return None;
        }
        let mut buf = Vec::new();
        if len == self.offset || file.seek(SeekFrom::Start(self.offset)).is_err() || file.read_to_end(&mut buf).is_err()
        {
            return Some(vec![]);
        }
        let Some(end) = buf.iter().rposition(|b| *b == b'\n') else { return Some(vec![]) };
        self.offset += end as u64 + 1;
        Some(String::from_utf8_lossy(&buf[..end]).lines().map(str::to_owned).collect())
    }
}

/// A reader of one session's records, kept between its turns so each read takes only what is new.
// @project-doc docs/interfaces/20261213-usage.md#usage_records
pub struct Reader {
    kind: AgentKind,
    config: PathBuf,
    sid: String,
    files: Vec<Tail>,
    totals: Box<dyn UsageRecords>,
    /// The rows of the last reading given out.
    shown: Option<Vec<Value>>,
}

impl Reader {
    /// A reader of session `sid` in the agent configuration directory `config`; `None` when `sid`
    /// is not a plain file name, or when Janus does not read this kind's records (its usage is
    /// what its runtime reports).
    pub fn new(kind: AgentKind, config: PathBuf, sid: &str) -> Option<Reader> {
        if sid.is_empty() || Path::new(sid).file_name().and_then(|n| n.to_str()) != Some(sid) {
            return None;
        }
        let totals = kind.profile().records.as_ref()?.usage?();
        Some(Reader { kind, config, sid: sid.into(), files: vec![], totals, shown: None })
    }

    /// The session read.
    pub fn sid(&self) -> &str {
        &self.sid
    }

    /// The session's tokens by model so far, as `session.usage` data: always once records were
    /// found when the turn `ended`, else only when they changed since the last reading given out.
    pub fn reading(&mut self, ended: bool) -> Option<Value> {
        let known: Vec<PathBuf> = self.files.iter().map(|t| t.path.clone()).collect();
        for path in self.totals.discover(&self.config, &self.sid, &known) {
            self.files.push(Tail { path, offset: 0 });
        }
        let mut rewritten = false;
        let mut lines = vec![];
        for t in &mut self.files {
            match t.lines() {
                Some(mut new) => lines.append(&mut new),
                None => rewritten = true,
            }
        }
        if rewritten {
            // A file shrank: read everything again from the start.
            *self = Reader { shown: self.shown.take(), ..Reader::new(self.kind, self.config.clone(), &self.sid)? };
            return self.reading(ended);
        }
        for line in &lines {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                self.totals.take(&v);
            }
        }
        if self.files.is_empty() {
            return None;
        }
        let rows = self.rows();
        if !ended && self.shown.as_ref() == Some(&rows) {
            return None;
        }
        self.shown = Some(rows.clone());
        Some(json!({
            "source": crate::usage::RECORDS_SOURCE,
            "session": self.sid,
            "turnEnded": ended,
            "models": rows,
        }))
    }

    /// The running totals by model, models without any tokens left out.
    fn rows(&self) -> Vec<Value> {
        self.totals
            .by_model()
            .iter()
            .filter(|(_, c)| c.total.is_some_and(|t| t > 0))
            .map(|(model, c)| {
                let mut row = c.write();
                row["model"] = json!(model);
                row
            })
            .collect()
    }
}

/// The first file under `dir`, at most `depth` levels down, whose name `matches`. Links are not
/// followed: only what the agent wrote there is read.
pub(crate) fn find(dir: &Path, depth: u8, matches: &dyn Fn(&str) -> bool) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    // Newest names last in Codex's dated folders: look there first.
    entries.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
    if let Some(e) =
        entries.iter().find(|e| e.file_type().is_ok_and(|t| t.is_file()) && e.file_name().to_str().is_some_and(matches))
    {
        return Some(e.path());
    }
    if depth <= 1 {
        return None;
    }
    entries.iter().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).find_map(|e| find(&e.path(), depth - 1, matches))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        janus_base::testkit::scratch::dir(&format!("records-{name}"))
    }

    fn claude_line(id: &str, request: &str, model: &str, input: i64, output: i64, read: i64, write: i64) -> String {
        json!({ "type": "assistant", "requestId": request, "message": { "id": id, "model": model, "usage": {
            "input_tokens": input, "output_tokens": output, "cache_read_input_tokens": read, "cache_creation_input_tokens": write
        } } })
        .to_string()
    }

    /// What Claude Code names the folder of the sessions that worked in `dir`.
    fn claude_folder(dir: &Path) -> String {
        dir.written().replace(|c: char| !c.is_ascii_alphanumeric(), "-")
    }

    fn total(reading: &Value, model: &str) -> i64 {
        reading["models"].as_array().unwrap().iter().find(|r| r["model"] == model).unwrap()["totalTokens"]
            .as_i64()
            .unwrap()
    }

    #[test]
    fn names_of_a_session() {
        assert!(of_session("abc.jsonl", "abc"));
        assert!(of_session("abc", "abc"));
        assert!(of_session("rollout-2026-11-26T10-00-00-abc.jsonl", "abc"));
        assert!(of_session("2026-12-02T13-51-00-000Z_abc.jsonl", "abc"));
        assert!(!of_session("xabc.jsonl", "abc"));
        assert!(!of_session("abc.jsonl", ""));
    }

    /// Once a directory Janus made is deleted, the empty folders Claude Code named after it and what
    /// is below it go. Those that hold a file stay, and so do empty ones of any other directory: the
    /// person's projects, another record, a name that only starts the same.
    #[test]
    fn only_the_empty_folders_of_a_deleted_directory_go() {
        let home = dir("forget-dir").real_path().unwrap();
        let config = home.join("data/agents/a/config");
        let work = home.join("work/chats/c1");
        let project = |path: &Path| config.join("projects").join(claude_folder(path));
        let gone = [project(&work), project(&work.join("repo.x"))];
        let theirs = Path::new("/Users/me/code/app");
        let kept = [
            project(theirs),
            project(&home.join("work/chats/c2")),
            project(&home.join("work/chats/c1b")),
            project(&work.join("kept")),
        ];
        for d in gone.iter().chain(&kept) {
            std::fs::create_dir_all(d.join("memory")).unwrap();
        }
        std::fs::write(gone[0].join(".DS_Store"), "").unwrap();
        std::fs::write(kept[3].join("memory/MEMORY.md"), "note").unwrap();
        forget_dir(&config, &home, &work);
        assert!(gone.iter().all(|d| !d.exists()));
        assert!(kept.iter().all(|d| d.exists()));

        // The person's own project is no directory of Janus home, whoever asks.
        forget_dir(&config, &home, theirs);
        forget_checks(&config, &home, theirs);
        assert!(kept[0].exists());
    }

    /// Pi and Grok name the folders their own way, in `sessions`; the same ones go. What a check left goes
    /// whole, also what no session's id is on.
    #[test]
    fn the_folders_of_pi_and_grok_go_too() {
        let home = dir("forget-dir-others").real_path().unwrap();
        let pi = |path: &str| format!("--{}--", path.trim_start_matches('/').replace(['/', '\\', ':'], "-"));
        let grok = |path: &str| path.replace('%', "%25").replace('/', "%2F").replace('\\', "%5C").replace(':', "%3A");
        for (agent, named) in [("pi", &pi as &dyn Fn(&str) -> String), ("grok", &grok)] {
            let config = home.join("data/agents").join(agent).join("config");
            let folder = |path: &Path| config.join("sessions").join(named(&path.written()));
            let work = home.join("work/chats/c 1");
            let gone = [folder(&work), folder(&work.join("repo.x"))];
            let kept = [
                folder(Path::new("/Users/me/code/app")),
                folder(&home.join("work/chats/c 1b")),
                folder(&work.join("kept")),
            ];
            for d in gone.iter().chain(&kept) {
                std::fs::create_dir_all(d).unwrap();
            }
            std::fs::write(kept[2].join("theirs.jsonl"), "{}").unwrap();
            forget_dir(&config, &home, &work);
            assert!(gone.iter().all(|d| !d.exists()), "{agent}: {:?}", std::fs::read_dir(config.join("sessions")));
            assert!(kept.iter().all(|d| d.exists()), "{agent}");

            let probe = home.join("tmp/agents").join(agent).join("probe");
            std::fs::create_dir_all(folder(&probe)).unwrap();
            std::fs::write(folder(&probe).join("prompt_history.jsonl"), "{}").unwrap();
            forget_checks(&config, &home, &probe);
            assert!(!folder(&probe).exists() && kept.iter().all(|d| d.exists()), "{agent}");
        }
    }

    /// Grok keeps a session in a folder named by its id, below that of the directory it worked in.
    #[test]
    fn a_grok_session_goes_with_its_folder() {
        let config = dir("forget-grok");
        let at = |sid: &str| config.join("sessions/%2Fw").join(sid);
        for sid in ["s-1", "s-2"] {
            std::fs::create_dir_all(at(sid)).unwrap();
            std::fs::write(at(sid).join("updates.jsonl"), "{}").unwrap();
        }
        forget(&config, &HashSet::from(["s-1".to_string()]));
        assert!(!at("s-1").exists() && at("s-2").join("updates.jsonl").exists());
    }

    /// A home reached through a link: Claude Code may name the folder after either path.
    #[test]
    fn a_folder_named_after_the_resolved_path_goes_too() {
        let root = dir("forget-link").real_path().unwrap();
        let (real, link) = (root.join("real"), root.join("link"));
        std::fs::create_dir_all(&real).unwrap();
        janus_base::sys::link(&real, &link).unwrap();
        let config = link.join("config");
        let named = |home: &Path| config.join("projects").join(claude_folder(&home.join("work/chats/c1")));
        for home in [&real, &link] {
            std::fs::create_dir_all(named(home)).unwrap();
        }
        forget_dir(&config, &link, &link.join("work/chats/c1"));
        assert!(!named(&real).exists() && !named(&link).exists());
    }

    /// A session's own files go to the other account's directory, over older ones, and nothing
    /// else does: no other session, no credentials, nothing a link points at.
    #[test]
    fn a_session_is_carried_to_another_account() {
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let (from, to) = (dir("carry-codex-a"), dir("carry-codex-b"));
        let day = "sessions/2026/12/22";
        write(from.join("auth.json"), "secret");
        write(from.join(format!("{day}/rollout-2026-12-22T10-00-00-abc.jsonl")), "new");
        write(from.join(format!("{day}/rollout-2026-12-22T11-00-00-xyz.jsonl")), "other");
        write(from.join(format!("{day}/abc.json")), "not a record");
        write(from.join("outside.jsonl"), "outside");
        janus_base::sys::link(from.join("outside.jsonl"), from.join("sessions/2026/12/21-abc.jsonl")).unwrap();
        write(to.join(format!("{day}/rollout-2026-12-22T10-00-00-abc.jsonl")), "old");
        assert!(carry(AgentKind::Codex, &from, &to, "abc").unwrap());
        let mut files: Vec<String> = vec![];
        let mut dirs = vec![to.clone()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                match e.path().is_dir() {
                    true => dirs.push(e.path()),
                    false => files.push(e.path().strip_prefix(&to).unwrap().written()),
                }
            }
        }
        assert_eq!(files, [format!("{day}/rollout-2026-12-22T10-00-00-abc.jsonl")]);
        assert_eq!(std::fs::read_to_string(to.join(&files[0])).unwrap(), "new");

        // Claude Code's subagents go with it.
        let (from, to) = (dir("carry-claude-a"), dir("carry-claude-b"));
        write(from.join(".credentials.json"), "secret");
        write(from.join("projects/-tmp-w/s1.jsonl"), "main");
        write(from.join("projects/-tmp-w/s1/subagents/agent-1.jsonl"), "sub");
        write(from.join("projects/-tmp-w/s2.jsonl"), "other");
        assert!(carry(AgentKind::Claude, &from, &to, "s1").unwrap());
        assert!(to.join("projects/-tmp-w/s1/subagents/agent-1.jsonl").exists());
        assert!(!to.join("projects/-tmp-w/s2.jsonl").exists() && !to.join(".credentials.json").exists());

        // No record of it, a kind whose sessions do not go on this way, no plain session id.
        assert!(!carry(AgentKind::Claude, &from, &to, "s3").unwrap());
        assert!(!carry(AgentKind::Pi, &from, &to, "s1").unwrap());
        for sid in ["", "..", "../s1", "-tmp-w/s1"] {
            assert!(!carry(AgentKind::Claude, &from, &to, sid).unwrap(), "{sid}");
        }
    }

    #[test]
    fn claude_counts_each_response_once_its_last_line_and_reads_only_what_is_new() {
        let config = dir("claude");
        let project = config.join("projects/-tmp-w");
        std::fs::create_dir_all(&project).unwrap();
        let main = project.join("s1.jsonl");
        let mut r = Reader::new(AgentKind::Claude, config.clone(), "s1").unwrap();
        assert_eq!(r.reading(false), None, "no records yet");
        assert_eq!(r.reading(true), None, "nor at the end of the turn");

        // The same response streamed on two lines, then another one half written.
        let a1 = claude_line("m1", "q1", "opus", 100, 10, 500, 50);
        let a2 = claude_line("m1", "q1", "opus", 100, 45, 500, 50);
        let b = claude_line("m2", "q2", "haiku", 80, 20, 0, 0);
        let (head, rest) = b.split_at(20);
        std::fs::write(&main, format!("{{\"type\":\"user\"}}\n{a1}\n{a2}\n{head}")).unwrap();
        let first = r.reading(false).unwrap();
        assert_eq!(first["source"], "records");
        assert_eq!(first["session"], "s1");
        assert_eq!(first["turnEnded"], false);
        assert_eq!(total(&first, "opus"), 695);
        assert_eq!(first["models"].as_array().unwrap().len(), 1, "the half line waits");
        assert_eq!(r.reading(false), None, "nothing new: nothing to record");

        // The rest of the line, and a subagent of the session.
        let mut f = std::fs::OpenOptions::new().append(true).open(&main).unwrap();
        std::io::Write::write_all(&mut f, format!("{rest}\n").as_bytes()).unwrap();
        let sub = project.join("s1/subagents");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("agent-1.jsonl"), format!("{}\n", claude_line("m3", "q3", "haiku", 5, 5, 0, 0)))
            .unwrap();
        let second = r.reading(true).unwrap();
        assert_eq!((total(&second, "opus"), total(&second, "haiku")), (695, 110));
        assert_eq!(second["turnEnded"], true);
        assert!(r.reading(true).is_some(), "a turn's end is always recorded");
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn claude_reads_again_from_the_start_when_a_file_shrinks() {
        let config = dir("claude-shrink");
        let project = config.join("projects/p");
        std::fs::create_dir_all(&project).unwrap();
        let main = project.join("s2.jsonl");
        std::fs::write(
            &main,
            format!("{}\n{}\n", claude_line("a", "", "m", 10, 0, 0, 0), claude_line("b", "", "m", 20, 0, 0, 0)),
        )
        .unwrap();
        let mut r = Reader::new(AgentKind::Claude, config.clone(), "s2").unwrap();
        assert_eq!(total(&r.reading(false).unwrap(), "m"), 30);
        std::fs::write(&main, format!("{}\n", claude_line("c", "", "m", 7, 0, 0, 0))).unwrap();
        assert_eq!(total(&r.reading(false).unwrap(), "m"), 7);
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn codex_takes_the_cache_out_of_input_and_follows_the_model() {
        let config = dir("codex");
        let day = config.join("sessions/2026/11/26");
        std::fs::create_dir_all(&day).unwrap();
        let count = |input: i64, cached: i64, write: i64, output: i64, reasoning: i64| {
            json!({ "type": "event_msg", "payload": { "type": "token_count", "info": {
                "total_token_usage": { "input_tokens": input, "cached_input_tokens": cached, "cache_write_input_tokens": write,
                    "output_tokens": output, "reasoning_output_tokens": reasoning, "total_tokens": input + output },
                "last_token_usage": { "input_tokens": 1, "output_tokens": 1, "total_tokens": 2 } } } })
            .to_string()
        };
        let lines = [
            json!({ "type": "session_meta", "payload": { "id": "t1" } }).to_string(),
            json!({ "type": "turn_context", "payload": { "model": "gpt-a" } }).to_string(),
            json!({ "type": "event_msg", "payload": { "type": "token_count", "info": null } }).to_string(),
            count(1000, 600, 100, 200, 50),
            // Codex repeats the total when a request starts: nothing new.
            count(1000, 600, 100, 200, 50),
            json!({ "type": "turn_context", "payload": { "model": "gpt-b" } }).to_string(),
            count(3000, 2000, 100, 500, 80),
        ];
        std::fs::write(day.join("rollout-2026-11-26T10-00-00-t1.jsonl"), lines.join("\n") + "\n").unwrap();
        std::fs::write(day.join("rollout-2026-11-26T09-00-00-other.jsonl"), count(9, 0, 0, 9, 0) + "\n").unwrap();
        let mut r = Reader::new(AgentKind::Codex, config.clone(), "t1").unwrap();
        let reading = r.reading(true).unwrap();
        let rows = reading["models"].as_array().unwrap();
        let a = rows.iter().find(|r| r["model"] == "gpt-a").unwrap();
        assert_eq!(
            (
                a["inputTokens"].as_i64(),
                a["cachedReadTokens"].as_i64(),
                a["cachedWriteTokens"].as_i64(),
                a["outputTokens"].as_i64()
            ),
            (Some(300), Some(600), Some(100), Some(200))
        );
        assert_eq!((a["thoughtTokens"].as_i64(), a["totalTokens"].as_i64()), (Some(50), Some(1200)));
        let b = rows.iter().find(|r| r["model"] == "gpt-b").unwrap();
        assert_eq!(
            (b["inputTokens"].as_i64(), b["cachedReadTokens"].as_i64(), b["totalTokens"].as_i64()),
            (Some(600), Some(1400), Some(2300))
        );
        let _ = std::fs::remove_dir_all(&config);
    }

    /// Only of a kind that goes back into a session without its record is it asked whether there is one.
    #[test]
    fn a_record_is_missed_where_the_agent_would_not_say() {
        let config = dir("missing");
        for (kind, file) in [
            (AgentKind::Codex, "sessions/2026/11/26/rollout-2026-11-26T10-00-00-s1.jsonl"),
            (AgentKind::Pi, "sessions/--work--/2026-11-26T10-00-00_s1.jsonl"),
        ] {
            assert!(missing(kind, &config, "s1"), "{kind:?}");
            let file = config.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "{}").unwrap();
            assert!(!missing(kind, &config, "s1") && missing(kind, &config, "s2"), "{kind:?}");
            std::fs::remove_file(&file).unwrap();
        }
        for kind in [AgentKind::Claude, AgentKind::Opencode, AgentKind::Grok, AgentKind::Antigravity] {
            assert!(!missing(kind, &config, "s1"), "{kind:?} says so itself");
        }
        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn a_session_id_must_be_a_plain_name() {
        assert!(Reader::new(AgentKind::Claude, PathBuf::from("/tmp"), "../x").is_none());
        assert!(Reader::new(AgentKind::Claude, PathBuf::from("/tmp"), "").is_none());
    }
}
