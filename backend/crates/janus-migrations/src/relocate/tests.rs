//! Version 14 moving a home of the first layout into the categories of `Layout`.

use super::*;
use janus_base::sys::RealPath;
use janus_base::testkit::{git, resolved_dir, write};
use janus_model::record::{RecordKind, SoloKind};
use janus_model::testkit::default_employees;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// A home of the first layout, with a run in a worktree, a chat, an agent and a library item,
/// moves into the categories: every file lands in its new place, every recorded path follows
/// it (the database, the agent's own files, Claude Code's project names, git's worktree links),
/// and running the step again changes nothing.
#[test]
fn version_14_moves_the_first_layout_into_categories() {
    let h = resolved_dir("relocate-v14");
    let hs = h.to_string_lossy().to_string();
    let p = |rel: &str| h.join(rel);

    // The repository and the run's worktree, made by git where the first layout kept it.
    let repo = p("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&repo, &["worktree", "add", "-q", "--detach", &format!("{hs}/worktrees/rg"), "HEAD"]);

    // The database, at the top, at data version 13.
    let mut conn = Connection::open(p("janus.db")).unwrap();
    crate::upgrade(&mut conn, None, default_employees()).unwrap();
    conn.pragma_update(None, "user_version", 13).unwrap();
    // The tables and columns had their names of then (versions 77, 87, 88, 91, 95 and 132 renamed them).
    crate::testkit::before_projects(&conn);
    crate::testkit::before_solos(&conn);
    crate::testkit::before_run_records(&conn);
    crate::testkit::before_subtasks(&conn);
    crate::testkit::before_teams(&conn);
    conn.execute_batch(
        "ALTER TABLE outputs RENAME TO artifacts;
         ALTER TABLE attempts RENAME COLUMN workdir TO workspace;",
    )
    .unwrap();
    let report = format!("{hs}/artifacts/rg/T1/T1-a1-report.md");
    let goal = json!({ "team": [{ "id": "lead", "runtime": "cc" }], "worktree": { "repo": repo },
        "goalImages": [{ "path": format!("{hs}/runs/rg/attachments/1.png") }] });
    conn.execute(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('rg', 'goal', 'g', ?1, ?2, 'delivered', 0)",
        params![format!("{hs}/worktrees/rg"), goal.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('rc', 'chat', 'c', ?1, '{}', 'running', 0)",
        params![format!("{hs}/chats/rc")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO artifacts (run_id, task, attempt, name, kind, path, sha256, bytes, created_at) VALUES ('rg', 'T1', 1, 'r', 'report', ?1, '', 0, 0)",
        params![report],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('rg', 1, 0, 'artifact.created', 'janus', ?1, ?2)",
        params![format!("产物：{report}"), json!({ "path": report }).to_string()],
    )
    .unwrap();
    // `…/logs/rg` is not a prefix of `…/logs/rgx`: only whole names move.
    conn.execute(
        "INSERT INTO events (run_id, seq, ts, type, actor, text) VALUES ('rg', 2, 0, 'tool.call', 'lead', ?1)",
        params![format!("{hs}/logs/rgx/a.log")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('library_item', 'i1', ?1, 0)",
        params![json!({ "id": "i1", "name": "gh" }).to_string()],
    )
    .unwrap();
    drop(conn);

    // The files of the first layout.
    let chat_key = |dir: &str| dir.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    let old_project = format!("agents/cc/home/projects/{}", chat_key(&format!("{hs}/chats/rc")));
    for (rel, text) in [
        ("artifacts/rg/T1/T1-a1-report.md", "done"),
        ("runs/rg/members/lead/bundle/skills/x/SKILL.md", "x"),
        ("runs/rg/attachments/1.png", "png"),
        ("logs/rg/lead-goal.log", ""),
        ("logs/rc/chat.log", ""),
        ("chats/rc/notes.md", "scratch"),
        ("worktrees/deleted/old.patch", "diff"),
        (&format!("{old_project}/s1.jsonl"), &format!("{{\"cwd\":\"{hs}/chats/rc\"}}")),
        ("agents/cc/home/.claude.json", &format!("{{\"projects\":{{\"{hs}/chats/rc\":{{}}}}}}")),
        ("agents/cc/root/.npmrc", ""),
        // What an agent installed for itself writes its own place down.
        ("agents/cc/root/.cargo/env", &format!("export PATH=\"{hs}/agents/cc/root/.cargo/bin:$PATH\"")),
        ("agents/cc/root/.npm/tool", ""),
        ("agents/cc/secrets.json", "{}"),
        ("agents/cc/tmp/scratch", ""),
        ("agents/cc/probe/.keep", ""),
        ("agents/cc/test.log", "ok"),
        ("library/store/abc/SKILL.md", "s"),
        ("library/sources/s1/repo/README.md", ""),
        ("library/servers/i1/root/.cache/x", ""),
        ("library/servers/i1/tmp/x", ""),
        ("library/tools/i1-rev1.json", "[]"),
        ("library/tools/gone-rev1.json", "[]"),
        ("secrets/library/i1.json", "{}"),
        ("logs/library/mcp-gh.log", ""),
        ("adapters/claude/1.0.0/package.json", "{}"),
        ("prices/models.json", "{}"),
        ("updates/previous/Janus.app/Info.plist", ""),
        ("permissions/review.json", "{}"),
        ("signing/cert.pem", ""),
    ] {
        write(&p(rel), text);
    }

    std::fs::create_dir_all(p("agents/cc/root/.local/bin")).unwrap();
    janus_base::sys::link(p("agents/cc/root/.npm/tool"), p("agents/cc/root/.local/bin/tool")).unwrap();

    let layout = Layout::new(&h);
    // The app starts before the service upgrades the home, and records its guidance in the new place.
    write(&layout.app_state().join("permissions.json"), "{\"new\":true}");
    adopt_db(&layout).unwrap();
    let (db, report14) = crate::open(&layout, default_employees()).unwrap();
    assert_eq!((report14.from, report14.to), (13, crate::latest()));
    assert!(report14.backup.is_some_and(|b| b.starts_with(layout.backups())));

    let (rg, rc) = (RecordKind::Goal.dirs(&layout, "rg"), RecordKind::Solo(SoloKind::Chat).dirs(&layout, "rc"));
    for path in [
        layout.db(),
        rg.outputs("T1").join("T1-a1-report.md"),
        rg.bundle("lead").join("skills/x/SKILL.md"),
        rg.attachments().join("1.png"),
        rg.log("lead-goal.log"),
        rc.log("chat.log"),
        rc.work.join("notes.md"),
        rg.work.join(".git"),
        layout.deleted_runs().join("old.patch"),
        layout.agent_config("cc").join(".claude.json"),
        layout.agent_home("cc").join(".npmrc"),
        layout.agent_secrets("cc"),
        layout.agent_logs("cc").join("check.log"),
        layout.skills().join("abc/SKILL.md"),
        layout.source("s1").join("repo/README.md"),
        layout.server_home("i1").join(".cache/x"),
        layout.mcp_tools("i1").join("rev1.json"),
        layout.mcp_values("i1"),
        layout.library_log("i1"),
        layout.runtimes().join("claude/1.0.0/package.json"),
        layout.prices(),
        layout.updates().join("previous/Janus.app/Info.plist"),
    ] {
        assert!(path.exists(), "{} is there", path.display());
    }
    assert_eq!(layout.foreign(), ["repo", "signing"], "only what is not Janus's is left at the top");
    let record = std::fs::read_to_string(layout.app_state().join("permissions.json")).unwrap();
    assert_eq!(record, "{\"new\":true}", "the record the app wrote first stands");
    assert!(!layout.agent_tmp("cc").exists() && !layout.server_tmp("i1").exists(), "scratch is not kept");

    // The recorded paths follow the files.
    let conn = Connection::open(layout.db()).unwrap();
    let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    let new_report = rg.outputs("T1").join("T1-a1-report.md").to_string_lossy().to_string();
    assert_eq!(one("SELECT path FROM outputs"), new_report);
    assert_eq!(one("SELECT text FROM events WHERE seq = 1"), format!("产物：{new_report}"));
    assert_eq!(one("SELECT type FROM events WHERE seq = 1"), "output.created", "version 77 renamed the kind");
    assert_eq!(
        serde_json::from_str::<Value>(&one("SELECT data FROM events WHERE seq = 1")).unwrap()["path"],
        json!(new_report)
    );
    assert_eq!(
        one("SELECT text FROM events WHERE seq = 2"),
        format!("{hs}/logs/rgx/a.log"),
        "a longer name is left alone"
    );
    assert_eq!(one("SELECT workdir FROM runs WHERE id = 'rg'"), rg.work.to_string_lossy());
    assert_eq!(one("SELECT workdir FROM solos WHERE id = 'rc'"), rc.work.to_string_lossy());
    let snapshot: Value = serde_json::from_str(&one("SELECT snapshot FROM runs WHERE id = 'rg'")).unwrap();
    assert_eq!(snapshot["goalImages"][0]["path"], json!(rg.attachments().join("1.png")));
    assert_eq!(snapshot["worktree"]["repo"], json!(repo), "what is outside the home stays");

    // The agent's own files: the project is named after the new folder and names it.
    let project = layout.agent_config("cc").join("projects").join(chat_key(&rc.work.to_string_lossy()));
    let transcript = std::fs::read_to_string(project.join("s1.jsonl")).unwrap();
    assert!(transcript.contains(&rc.work.to_string_lossy().to_string()), "{transcript}");
    let settings = std::fs::read_to_string(layout.agent_config("cc").join(".claude.json")).unwrap();
    assert!(!settings.contains(&format!("{hs}/chats/")), "{settings}");
    // And what it installed in its HOME still finds itself there.
    let own = layout.agent_home("cc");
    let env = std::fs::read_to_string(own.join(".cargo/env")).unwrap();
    assert!(env.contains(&own.join(".cargo/bin").to_string_lossy().to_string()), "{env}");
    assert_eq!(std::fs::read_link(own.join(".local/bin/tool")).unwrap(), own.join(".npm/tool"));

    // Git knows where its worktree went, and it still works there.
    let listed = git(&repo, &["worktree", "list", "--porcelain"]);
    assert!(listed.contains(&rg.work.to_string_lossy().to_string()), "{listed}");
    git(&rg.work, &["status", "--short"]);

    // Again: everything is in place already.
    drop(db);
    let mut conn = Connection::open(layout.db()).unwrap();
    // Their names in version 14.
    crate::testkit::before_critiques(&conn);
    crate::testkit::before_solos(&conn);
    conn.execute_batch(
        "ALTER TABLE outputs RENAME COLUMN subtask TO task;
         ALTER TABLE outputs RENAME TO artifacts;
         ALTER TABLE attempts RENAME COLUMN subtask TO task;
         ALTER TABLE events RENAME COLUMN subtask TO task;
         ALTER TABLE verifications RENAME COLUMN subtask TO task;
         ALTER TABLE attempts RENAME COLUMN workdir TO workspace;
         ALTER TABLE runs RENAME COLUMN workdir TO cwd;
         ALTER TABLE runs RENAME COLUMN snapshot TO config;",
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    assert_eq!(move_to_categories(&tx, Some(&h)).unwrap(), 0, "a second run changes nothing");
    drop(tx);
    let _ = std::fs::remove_dir_all(&h);
}

/// A home as version 153 left it, below a link, with a memory consolidation, an MCP server, Codex
/// Computer Use and a pinned runtime; the home's path as it was recorded comes back.
fn home_of_153(name: &str) -> PathBuf {
    let real = resolved_dir(name);
    let h = real.with_extension("link");
    let _ = std::fs::remove_file(&h);
    janus_base::sys::link(&real, &h).unwrap();
    let hs = h.to_string_lossy().into_owned();
    drop(crate::open(&Layout::new(&h), default_employees()).unwrap());
    let conn = Connection::open(h.join("data/janus.db")).unwrap();
    crate::testkit::rewind(&conn, 153);
    let dir = |category: &str| format!("{hs}/{category}/consolidations/k1");
    conn.execute(
        "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES ('k1', 'consolidation', 't', ?1, ?2, 'done', 0)",
        params![dir("work"), json!({ "bundle": format!("{}/bundle", dir("data")) }).to_string()],
    )
    .unwrap();
    for (seq, owner, text) in [
        (1, "solo", format!("log {}/a.log, data {}", dir("logs"), dir("data"))),
        (2, "solo", format!("{hs}/work/consolidations-of-mine/k1 /w/consolidations/k1")),
        (3, "solo", format!("{}/data/library/servers/i1/x", real.display())),
    ] {
        conn.execute(
            "INSERT INTO events (record_id, owner, seq, ts, type, actor, text, data) VALUES ('k1', ?1, ?2, 0, 'tool.call', 'lead', ?3, ?4)",
            params![owner, seq, text, json!({ "path": text }).to_string()],
        )
        .unwrap();
    }
    let project = dir("work").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    for (rel, text) in [
        ("data/consolidations/k1/bundle/a", ""),
        ("work/consolidations/k1/notes.md", "n"),
        ("logs/consolidations/k1/consolidation.log", "l"),
        ("data/library/servers/i1/.npmrc", &format!("cache={hs}/data/library/servers/i1/.npm")),
        ("cache/computer-use/1.0/Codex Computer Use.app/x", ""),
        ("cache/runtimes/claude/9.9.9/package.json", "{}"),
        ("cache/runtimes/claude/pinned", "9.9.9"),
        ("data/agents/cx/config/computer-use/Codex Computer Use.app/x", ""),
        ("data/agents/cx/config/config.toml", &format!("notify = [\"{hs}/data/agents/cx/config/computer-use/n\"]")),
        (&format!("data/agents/cc/config/projects/{project}/s1.jsonl"), &format!("{{\"cwd\":\"{}\"}}", dir("work"))),
        ("data/agents/cc/config/projects/-w-consolidations-k1/s2.jsonl", "{\"cwd\":\"/w/consolidations/k1\"}"),
    ] {
        write(&h.join(rel), text);
    }
    janus_base::sys::link("1.0", h.join("cache/computer-use/current")).unwrap();
    janus_base::sys::link("9.9.9", h.join("cache/runtimes/claude/current")).unwrap();
    h
}

/// Every folder of a home of version 153 is in its place of today, and what was recorded of the old
/// ones follows.
fn is_moved(h: &Path) {
    let layout = Layout::new(h);
    let hs = h.to_string_lossy().into_owned();
    let k1 = RecordKind::Solo(SoloKind::Consolidation).dirs(&layout, "k1");
    for path in [
        k1.data.join("bundle/a"),
        k1.work.join("notes.md"),
        k1.log("consolidation.log"),
        layout.server_home("i1").join(".npmrc"),
        layout.computer_use().join("current/Codex Computer Use.app/x"),
        h.join("data/agents/cx/config/computer-use/Codex Computer Use.app/x"),
    ] {
        assert!(path.exists(), "{} is there", path.display());
    }
    for old in [
        "data/consolidations",
        "work/consolidations",
        "logs/consolidations",
        "data/library/servers",
        "cache/computer-use",
        "cache/runtimes/claude/pinned",
    ] {
        assert!(!h.join(old).exists(), "{old} is gone");
    }
    let conn = Connection::open(layout.db()).unwrap();
    let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(one("SELECT workdir FROM solos"), k1.work.to_string_lossy());
    let snapshot: Value = serde_json::from_str(&one("SELECT snapshot FROM solos")).unwrap();
    assert_eq!(snapshot["bundle"], json!(k1.data.join("bundle")));
    let real = h.real_path().unwrap();
    for (seq, text) in [
        (1, format!("log {}/a.log, data {}", k1.logs.display(), k1.data.display())),
        (2, format!("{hs}/work/consolidations-of-mine/k1 /w/consolidations/k1")),
        (3, format!("{}/data/library/mcp-servers/i1/x", real.display())),
    ] {
        assert_eq!(one(&format!("SELECT text FROM events WHERE seq = {seq}")), text);
        assert_eq!(one(&format!("SELECT data ->> '$.path' FROM events WHERE seq = {seq}")), text);
    }
    assert_eq!(
        one("SELECT data ->> '$.version' FROM configs WHERE kind = 'pinned_runtime' AND id = 'claude'"),
        "9.9.9"
    );

    let read = |rel: &str| std::fs::read_to_string(h.join(rel)).unwrap();
    let key =
        k1.work.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    assert_eq!(
        read(&format!("data/agents/cc/config/projects/{key}/s1.jsonl")),
        format!("{{\"cwd\":\"{}\"}}", k1.work.display())
    );
    assert_eq!(
        read("data/agents/cc/config/projects/-w-consolidations-k1/s2.jsonl"),
        "{\"cwd\":\"/w/consolidations/k1\"}"
    );
    assert_eq!(read("data/library/mcp-servers/i1/.npmrc"), format!("cache={hs}/data/library/mcp-servers/i1/.npm"));
    assert_eq!(
        read("data/agents/cx/config/config.toml"),
        format!("notify = [\"{hs}/data/agents/cx/config/computer-use/n\"]")
    );
}

fn upgraded(h: &Path) {
    drop(crate::open(&Layout::new(h), default_employees()).unwrap());
}

/// Version 155 renames the folders and what is on record of them follows, once: again, it changes
/// nothing. A home without any of them gets none.
#[test]
fn version_155_names_folders_after_what_they_hold() {
    let h = home_of_153("relocate-v155");
    upgraded(&h);
    is_moved(&h);
    let mut conn = Connection::open(h.join("data/janus.db")).unwrap();
    let tx = conn.transaction().unwrap();
    assert_eq!(folders_say_what_they_hold(&tx, Some(&h)).unwrap(), 0);
    assert_eq!(folders_say_what_they_hold(&tx, None).unwrap(), 0, "a dry run moves nothing");
    drop(tx);
    is_moved(&h);

    let bare = resolved_dir("relocate-v155-bare");
    upgraded(&bare);
    assert_eq!(names(&bare), ["data"]);
    assert_eq!(names(&bare.join("data")), ["janus.db"]);
}

/// Cut short at any point, the upgrade is finished the next time: some folders moved, or all of
/// them, with the database as it was.
#[test]
fn version_155_cut_short_is_finished_the_next_time() {
    for (name, moved) in [
        ("some", vec![("work/consolidations", "work/memory-consolidations")]),
        (
            "all",
            vec![
                ("data/library/servers", "data/library/mcp-servers"),
                ("cache/computer-use", "cache/codex-computer-use"),
                ("data/consolidations", "data/memory-consolidations"),
                ("work/consolidations", "work/memory-consolidations"),
                ("logs/consolidations", "logs/memory-consolidations"),
            ],
        ),
    ] {
        let h = home_of_153(&format!("relocate-v155-cut-{name}"));
        for (from, to) in moved {
            std::fs::rename(h.join(from), h.join(to)).unwrap();
        }
        upgraded(&h);
        is_moved(&h);
    }
}

/// Something stands at a new name already: what is not there yet joins it. In the cache, which is
/// made again, what is there stands.
#[test]
fn version_155_joins_a_folder_already_there() {
    let h = home_of_153("relocate-v155-there");
    write(&h.join("data/library/mcp-servers/other/x"), "theirs");
    write(&h.join("cache/codex-computer-use/1.0/Codex Computer Use.app/x"), "theirs");
    janus_base::sys::link("1.0", h.join("cache/codex-computer-use/current")).unwrap();
    write(&h.join("work/memory-consolidations/k2/x"), "");
    upgraded(&h);
    is_moved(&h);
    let read = |rel: &str| std::fs::read_to_string(h.join(rel)).unwrap();
    assert_eq!(read("data/library/mcp-servers/other/x"), "theirs");
    assert_eq!(read("cache/codex-computer-use/current/Codex Computer Use.app/x"), "theirs");
    assert!(h.join("work/memory-consolidations/k2/x").exists());
}

/// Upgraded, back to an older Janus with the database from before, and upgraded again: the server and
/// the consolidation it used meanwhile are under both names. The ones used last are in effect, where
/// the recorded paths lead; the earlier copies are inside them, so deleting the object deletes both.
/// Cut short between the two moves, it is finished the next time.
#[test]
fn version_155_keeps_both_copies_of_what_is_there_twice() {
    for cut in [false, true] {
        let h = home_of_153(&format!("relocate-v155-twice-{cut}"));
        write(&h.join("data/library/mcp-servers/i1/.npmrc"), "earlier");
        write(&h.join("data/library/mcp-servers/i1/token"), "earlier sign-in");
        write(&h.join("data/library/servers/i1/token"), "last sign-in");
        write(&h.join("work/memory-consolidations/k1/notes.md"), "earlier");
        write(&h.join("logs/memory-consolidations/stray"), "a file");
        write(&h.join("logs/consolidations/stray"), "another");
        if cut {
            let to = h.join("data/library/servers/i1").join(EARLIER);
            std::fs::rename(h.join("data/library/mcp-servers/i1"), to).unwrap();
        }
        upgraded(&h);
        // Files both folders have, no object's: neither is lost, and the upgrade goes through.
        for (at, text) in [("memory-consolidations", "a file"), ("consolidations", "another")] {
            let stray = h.join("logs").join(at).join("stray");
            assert_eq!(std::fs::read_to_string(&stray).unwrap(), text);
            std::fs::remove_file(stray).unwrap();
        }
        std::fs::remove_dir(h.join("logs/consolidations")).unwrap();
        is_moved(&h);
        let layout = Layout::new(&h);
        let i1 = layout.server_home("i1");
        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
        assert_eq!(read(i1.join("token")), "last sign-in");
        assert_eq!(read(i1.join(EARLIER).join("token")), "earlier sign-in");
        assert_eq!(read(i1.join(EARLIER).join(".npmrc")), "earlier");
        assert_eq!(layout.server_homes(), [i1.as_path()], "the earlier copy is no server of its own");
        let k1 = h.join("work/memory-consolidations/k1");
        assert_eq!(
            (read(k1.join("notes.md")), read(k1.join(EARLIER).join("notes.md"))),
            ("n".into(), "earlier".into())
        );

        for path in layout.item_paths("i1").into_iter().filter(|p| p.exists()) {
            std::fs::remove_dir_all(path).unwrap();
        }
        assert_eq!(names(&h.join("data/library")), ["mcp-servers"]);
        assert!(names(&h.join("data/library/mcp-servers")).is_empty(), "nothing is left of a deleted server");
    }
}
