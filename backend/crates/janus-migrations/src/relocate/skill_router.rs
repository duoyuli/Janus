//! Version 181: `janus-skills`, the folder of a bundle that lists the member's library skills, is
//! called `janus-skill-router`. A record goes on with the bundle it began with, so the folder takes
//! the new name where it is, and what was recorded of the old one follows, as for any move
//! (`super`). There are as many of them as records, so an old path is known by its shape, not by a
//! list of every one.
//!
//! What agents recorded follows only where it is text of up to `MAX_REWRITE`. OpenCode keeps its
//! sessions in a database of its own (`opencode.db`), and Codex writes a bundle's path shortened
//! (`e0/janus-skills/…`): those, and a longer transcript, go on naming the old folder. It is left at
//! that: the session opens with the folder there is, and an agent that reads the old path is told it
//! is not there and looks for the new one. Tried with OpenCode 2.7.0 on a free model: 8 conversations
//! that had read a skill before were asked for a file beside it after. Each missed once and then found it.
//! Codex 2.18.0 did too, told to look in the folder of now if the old one was gone.

use super::{Relocation, names, rewrite_files};
use anyhow::Result;
use rusqlite::{Transaction, params};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

const OLD: &str = "janus-skills";
const NEW: &str = "janus-skill-router";

/// The folders of `data/` whose records have bundles, and where in a bundle agents look for skills.
const RECORDS: [&str; 4] = ["goals", "chats", "loops", "memory-consolidations"];
const SKILLS: [&str; 2] = ["skills", ".agents/skills"];

pub(crate) fn the_skill_catalog_is_a_router(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let mut changed = rewrite_events(tx)?;
    let Some(home) = home else { return Ok(changed) };
    let mut plan = Relocation::default();
    let mut catalogs: Vec<PathBuf> = vec![];
    for group in RECORDS.map(|g| home.join("data").join(g)) {
        for bundles in names(&group).iter().map(|record| group.join(record).join("bundle")) {
            // A member's own, and the one before it when Janus stopped while it was made again.
            for bundle in names(&bundles).iter().map(|b| bundles.join(b)) {
                for skills in SKILLS.map(|s| bundle.join(s.replace('/', MAIN_SEPARATOR_STR))) {
                    plan.remade_folder(skills.join(OLD), skills.join(NEW));
                    catalogs.push(skills.join(NEW).join("SKILL.md"));
                }
            }
        }
    }
    changed += plan.apply(tx, home, &[], &[], &[])?;
    for catalog in catalogs {
        // The one under the new name already says so.
        let Ok(text) = std::fs::read_to_string(&catalog) else { continue };
        let named = text.replacen(&format!("\nname: {OLD}\n"), &format!("\nname: {NEW}\n"), 1);
        let now = rename_paths(&named).unwrap_or(named);
        if now != text {
            std::fs::write(&catalog, now)?;
            changed += 1;
        }
    }
    Ok(changed + rewrite_files(&home.join("data/agents"), &rename_paths)?)
}

/// The paths events recorded, and the name among the commands a session offered: a conversation
/// offers those of the last one until its own session has said.
fn rewrite_events(tx: &Transaction) -> Result<usize> {
    let mut changed = tx.execute(
        "UPDATE events SET data = replace(data, ?1 || '\"', ?2 || '\"')
         WHERE type = 'session.commands' AND instr(data, ?1 || '\"')",
        [OLD, NEW],
    )?;
    for column in ["text", "data"] {
        let rows: Vec<(i64, String)> = tx
            .prepare(&format!("SELECT rowid, {column} FROM events WHERE instr({column}, ?1)"))?
            .query_map([OLD], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (rowid, text) in rows {
            if let Some(new) = rename_paths(&text) {
                changed +=
                    tx.execute(&format!("UPDATE events SET {column} = ?1 WHERE rowid = ?2"), params![new, rowid])?;
            }
        }
    }
    Ok(changed)
}

/// `text` with the folder's new name in every path to one in a bundle; none when it has no such path.
fn rename_paths(text: &str) -> Option<String> {
    let (mut out, mut done) = (String::new(), 0);
    for (at, _) in text.match_indices(OLD) {
        let end = at + OLD.len();
        let whole = text[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || "_-.".contains(c)));
        if whole && is_in_bundle(&text[..at]) {
            out.push_str(&text[done..at]);
            out.push_str(NEW);
            done = end;
        }
    }
    (done > 0).then(|| out + &text[done..])
}

/// Whether what comes before a name ends in `…/bundle/<member>/skills/`, or `.agents/skills/`.
fn is_in_bundle(before: &str) -> bool {
    let Some(skills) = up(before, "skills") else { return false };
    let bundle = up(skills, ".agents").unwrap_or(skills);
    last(bundle).and_then(|(rest, _member)| up(rest, "bundle")).is_some()
}

/// What `path` has before its last folder, when that is `name`.
fn up<'a>(path: &'a str, name: &str) -> Option<&'a str> {
    last(path).filter(|(_, last)| *last == name).map(|(rest, _)| rest)
}

/// `path`, which ends in a separator, as what comes before its last folder and that folder. In
/// JSON a `\` is written more than once.
fn last(path: &str) -> Option<(&str, &str)> {
    let dir = path.trim_end_matches(['/', '\\']);
    let name = dir.rsplit(['/', '\\']).next().filter(|_| dir.len() < path.len())?;
    Some((&dir[..dir.len() - name.len()], name))
}
