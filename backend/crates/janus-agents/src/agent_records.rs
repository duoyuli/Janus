//! The agent's own records of its sessions, in its configuration directory inside Janus home
//! (`CLAUDE_CONFIG_DIR` or `CODEX_HOME`, `Layout::agent_config`; never the person's own `~/.claude`
//! or `~/.codex`): which files belong to a session, to remove them with it and to carry them to another
//! account.

use crate::kinds::AgentKind;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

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
    !kept_in(&config.join(records.layout.dir), records.layout.depth + 1, sid)
}

/// Whether `dir` has a file of session `sid`'s, at most `depth` levels down. Links are not followed.
fn kept_in(dir: &Path, depth: u8, sid: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| match e.file_type() {
        Ok(t) if t.is_file() => e.file_name().to_str().is_some_and(|name| of_session(name, sid)),
        Ok(t) if t.is_dir() && depth > 1 => kept_in(&e.path(), depth - 1, sid),
        _ => false,
    })
}

/// Whether a file or directory name in the agent's configuration directory is session `sid`'s:
/// `<sid>`, `<sid>.jsonl`, Codex's `rollout-<time>-<sid>.jsonl`, Pi's `<time>_<sid>.jsonl`, or
/// Antigravity's `<sid>.pb` and `<sid>.pbtxt`.
pub(crate) fn of_session(name: &str, sid: &str) -> bool {
    let file = [".jsonl", ".pbtxt", ".pb"].iter().find_map(|ext| name.strip_suffix(ext)).unwrap_or(name);
    !sid.is_empty() && (file == sid || file.strip_suffix(sid).is_some_and(|rest| rest.ends_with(['-', '_'])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        janus_base::testkit::scratch::dir(&format!("records-{name}"))
    }

    /// What Claude Code names the folder of the sessions that worked in `dir`.
    fn claude_folder(dir: &Path) -> String {
        dir.written().replace(|c: char| !c.is_ascii_alphanumeric(), "-")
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
}
