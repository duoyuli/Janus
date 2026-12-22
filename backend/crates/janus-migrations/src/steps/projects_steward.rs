//! The steward's part of data version 132 (`projects`): what it drafted and handed off names the
//! project and who does it, in place of a team, or of a folder with an employee or an Agent; its
//! follow-ups and its activity name the project; and each team it could draft for is a project it
//! may start work in.

use super::rename_column;
use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What became of the old teams and of the folders chats worked in.
#[derive(Default)]
pub(super) struct Moved {
    /// Each old team's project, by id: the same for the teams of one folder.
    pub projects: HashMap<String, String>,
    /// Each old team's preset, by id: its people.
    pub presets: HashMap<String, String>,
    /// Each folder's project, by the folder's real path.
    pub folders: HashMap<String, String>,
}

impl Moved {
    /// Old team `id`'s project; the id itself for a team deleted since.
    fn project(&self, id: &str) -> String {
        self.projects.get(id).cloned().unwrap_or_else(|| id.to_string())
    }
}

/// The steward's tables and settings from version 131 to 132. What has its new shape already is
/// left alone.
pub(super) fn run(tx: &Transaction, moved: &Moved) -> Result<()> {
    dispatches_name_who(tx, moved)?;
    follow_ups_name_their_project(tx, moved)?;
    activity_names_projects(tx)?;
    super::super::edit_configs(tx, "steward", |_, s| settings_have_projects(s, moved))?;
    Ok(())
}

/// A dispatch to a team is one to its project, for the preset its people became; one to a chat is
/// one to the folder's project (none for a folder no project has, a temporary chat) with whom it
/// was: `project` and `who` in place of `team`, `target`, `employee` and `agent`.
fn dispatches_name_who(tx: &Transaction, moved: &Moved) -> Result<()> {
    if rename_column(tx, "steward_dispatches", "employee", "who")? == 0 {
        return Ok(());
    }
    struct Was {
        id: String,
        target: String,
        team: String,
        folder: String,
        employee: String,
        agent: String,
    }
    let rows: Vec<Was> = tx
        .prepare("SELECT id, target, team, project, who, agent FROM steward_dispatches")?
        .query_map([], |r| {
            Ok(Was {
                id: r.get(0)?,
                target: r.get(1)?,
                team: r.get(2)?,
                folder: r.get(3)?,
                employee: r.get(4)?,
                agent: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    for was in rows {
        let (project, who) = if was.target == "chat" {
            let who = match was.employee.as_str() {
                "" => json!({ "agent": was.agent }),
                employee => json!({ "employee": employee }),
            };
            (moved.folders.get(&was.folder).cloned().unwrap_or_default(), who)
        } else {
            (moved.project(&was.team), json!({ "preset": moved.presets.get(&was.team).unwrap_or(&was.team) }))
        };
        tx.execute(
            "UPDATE steward_dispatches SET project = ?2, who = ?3 WHERE id = ?1",
            params![was.id, project, who.to_string()],
        )?;
    }
    tx.execute_batch(
        "ALTER TABLE steward_dispatches DROP COLUMN team;
         ALTER TABLE steward_dispatches DROP COLUMN target;
         ALTER TABLE steward_dispatches DROP COLUMN agent;",
    )?;
    Ok(())
}

/// A follow-up's `team` is its `project`.
fn follow_ups_name_their_project(tx: &Transaction, moved: &Moved) -> Result<()> {
    if rename_column(tx, "steward_follow_ups", "team", "project")? == 0 {
        return Ok(());
    }
    for (team, project) in moved.projects.iter().filter(|(team, project)| team != project) {
        tx.execute("UPDATE steward_follow_ups SET project = ?1 WHERE project = ?2", [project, team])?;
    }
    Ok(())
}

/// What the steward did with a team's run or Loop names its project, by the name the team had then.
fn activity_names_projects(tx: &Transaction) -> Result<()> {
    tx.execute(
        "UPDATE steward_activity
         SET data = json_remove(json_set(data, '$.project', json_extract(data, '$.team')), '$.team')
         WHERE kind IN ('dispatched', 'drafted', 'relayed', 'answered', 'stopped', 'retried', 'loop_woken')
           AND json_valid(data) AND json_type(data, '$.team') IS NOT NULL",
        [],
    )?;
    Ok(())
}

/// The steward's `teams` (team id to `off` or `ask`) is the set of `projects` it may start work in:
/// those whose every team was set to `ask` (teams of one folder are one project, and one of them
/// closed to it keeps the project closed), and the projects made from folders only chats worked in,
/// where it could start chats before. Whether it changed.
fn settings_have_projects(s: &mut Map<String, Value>, moved: &Moved) -> bool {
    if s.contains_key("projects") {
        return false;
    }
    let teams = s.remove("teams").unwrap_or_default();
    let closed: HashSet<&String> =
        moved.projects.iter().filter(|(team, _)| teams[team.as_str()] != "ask").map(|(_, project)| project).collect();
    // `folders` has every project there is: each was made of one.
    let on: BTreeSet<&String> = moved.folders.values().filter(|p| !closed.contains(p)).collect();
    s.insert("projects".into(), json!(on));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    /// The steward's tables as version 131 left them, with only what this step reads or keeps.
    fn before() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE configs (kind TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL,
               updated_at INTEGER NOT NULL, PRIMARY KEY (kind, id));
             CREATE TABLE steward_dispatches (id TEXT PRIMARY KEY, team TEXT NOT NULL, goal TEXT NOT NULL, run_id TEXT,
               target TEXT NOT NULL DEFAULT 'team', project TEXT NOT NULL DEFAULT '', employee TEXT NOT NULL DEFAULT '',
               agent TEXT NOT NULL DEFAULT '', chat_sends INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX steward_dispatches_run_id ON steward_dispatches (run_id);
             CREATE TABLE steward_follow_ups (id TEXT PRIMARY KEY, team TEXT, sent_to TEXT);
             CREATE TABLE steward_activity (id TEXT PRIMARY KEY, kind TEXT NOT NULL, data TEXT NOT NULL);
             INSERT INTO steward_dispatches (id, team, goal) VALUES ('d1', 't1', 'a'), ('d2', 't2', 'b'), ('d3', 'gone', 'c');
             INSERT INTO steward_dispatches (id, team, goal, target, project, employee, agent, chat_sends) VALUES
               ('d4', '', 'd', 'chat', '/work/site', 'ada', '', 2), ('d5', '', 'e', 'chat', '/tmp/x', '', 'codex', 1),
               ('d6', '', 'f', 'chat', '', '', 'codex', 1);
             INSERT INTO steward_follow_ups VALUES ('f1', 't2', 'team'), ('f2', NULL, NULL), ('f3', 'gone', NULL);
             INSERT INTO steward_activity VALUES
               ('l1', 'dispatched', '{\"run\":\"r\",\"to\":\"team\",\"team\":\"官网\",\"goal\":\"g\",\"dispatch\":\"d1\"}'),
               ('l2', 'loop_woken', '{\"loop\":\"o\",\"name\":\"巡检\",\"team\":\"官网\"}'),
               ('l3', 'stopped', '{\"run\":\"r\",\"to\":\"chat\",\"with\":\"Codex\"}');",
        )
        .unwrap();
        conn
    }

    /// `t1` and `t2` worked in one folder, `t1`'s project; `/work/notes` had only chats.
    fn moved() -> Moved {
        let map = |of: &[(&str, &str)]| of.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        Moved {
            projects: map(&[("t1", "t1"), ("t2", "t1"), ("t3", "t3")]),
            presets: map(&[("t1", "p-t1"), ("t2", "p-t2"), ("t3", "p-t3")]),
            folders: map(&[("/work/site", "t1"), ("/work/app", "t3"), ("/work/notes", "w-1")]),
        }
    }

    fn upgrade(conn: &mut Connection) {
        let tx = conn.transaction().unwrap();
        run(&tx, &moved()).unwrap();
        tx.commit().unwrap();
    }

    fn rows(conn: &Connection, sql: &str) -> Vec<[String; 3]> {
        let mut stmt = conn.prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?])).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }

    /// Each dispatch, follow-up and activity row names its project, and who does it; run again, the
    /// step changes nothing.
    #[test]
    fn what_was_handed_off_names_its_project_and_who() {
        let mut conn = before();
        for _ in 0..2 {
            upgrade(&mut conn);
            assert_eq!(
                rows(&conn, "SELECT id, project, who FROM steward_dispatches ORDER BY id"),
                [
                    ["d1", "t1", r#"{"preset":"p-t1"}"#],
                    ["d2", "t1", r#"{"preset":"p-t2"}"#],
                    ["d3", "gone", r#"{"preset":"gone"}"#],
                    ["d4", "t1", r#"{"employee":"ada"}"#],
                    ["d5", "", r#"{"agent":"codex"}"#],
                    ["d6", "", r#"{"agent":"codex"}"#],
                ]
            );
            assert_eq!(
                rows(
                    &conn,
                    "SELECT id, COALESCE(project, '-'), COALESCE(sent_to, '-') FROM steward_follow_ups ORDER BY id"
                ),
                [["f1", "t1", "team"], ["f2", "-", "-"], ["f3", "gone", "-"]]
            );
            let activity = rows(&conn, "SELECT id, kind, data FROM steward_activity ORDER BY id");
            let data: Vec<Value> = activity.iter().map(|r| serde_json::from_str(&r[2]).unwrap()).collect();
            assert_eq!(
                data,
                [
                    json!({ "run": "r", "to": "team", "project": "官网", "goal": "g", "dispatch": "d1" }),
                    json!({ "loop": "o", "name": "巡检", "project": "官网" }),
                    json!({ "run": "r", "to": "chat", "with": "Codex" }),
                ]
            );
        }
        let left: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('steward_dispatches') WHERE name IN ('team', 'target', 'employee', 'agent')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    /// The teams it could draft for are projects it may start work in, and so are the projects made
    /// of folders it could start chats in. A team off, or gone, is not, nor one sharing its folder
    /// with a team that was off.
    #[test]
    fn a_team_open_to_the_steward_is_a_project_open_to_it() {
        let mut conn = before();
        for (teams, on) in [
            (json!({ "t1": "ask", "t2": "ask", "t3": "off", "gone": "ask" }), json!(["t1", "w-1"])),
            (json!({ "t1": "ask", "t2": "off", "t3": "ask" }), json!(["t3", "w-1"])),
        ] {
            conn.execute("DELETE FROM configs", []).unwrap();
            conn.execute(
                "INSERT INTO configs VALUES ('steward', 'app', ?1, 1)",
                [json!({ "model": "m", "teams": teams }).to_string()],
            )
            .unwrap();
            for _ in 0..2 {
                upgrade(&mut conn);
                let data: String =
                    conn.query_row("SELECT data FROM configs WHERE kind = 'steward'", [], |r| r.get(0)).unwrap();
                assert_eq!(serde_json::from_str::<Value>(&data).unwrap(), json!({ "model": "m", "projects": on }));
            }
        }
    }
}
