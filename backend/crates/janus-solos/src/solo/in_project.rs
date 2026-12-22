//! Putting a temporary chat in a project: from then on it works in the project's folder, reads its
//! shared context and memory, and others can be brought in. What was said stays; the files it
//! wrote in its own directory move to the project's folder with it.

use super::CLOSING;
use crate::Solos;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use janus_kernel::records::RecordRow;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::record::Actor;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::ops::RecordOp;
use janus_model::session::status::Parked;
use janus_model::solo::ops::SoloWhy;
use janus_session::action::Refused;
use janus_session::{ProjectOf, SendTo, Steer};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use tokio::task::block_in_place;

/// A file or folder at the top of the chat's own directory, and where in the project it went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedFile {
    pub name: String,
    pub to: String,
    pub what: Entry,
}

wire_enum! {
    pub enum Entry {
        File = "file",
        Folder = "folder",
    }
}

impl Solos {
    /// Put temporary chat `row` in project `id` (`SoloFacts::rule` says when). Its session closes,
    /// its files move, and the session opens again in the project's folder; a chat nobody had open
    /// stays closed.
    // @project-doc docs/domains/20261120-chats.md#into_project
    pub async fn put_in_project(&self, row: &RecordRow, id: &str) -> Result<(), Refused> {
        let project = self.library.project(id)?;
        let folder = self.library.existing_folder(&project.path)?;
        let was_open = {
            // Nothing opens it while it moves: a message sent meanwhile waits for this, then opens
            // it in its new folder.
            let _moving = self.registry.revival(&row.id).await;
            let was_open = self.close_between_turns(&row.id, RecordOp::Project, Parked::Project).await?;
            let own = RecordKind::dirs(row.kind, &self.k.cfg.layout, &row.id).work;
            // Between volumes the files are copied, which may take minutes. Not awaited, so that a
            // request given up meanwhile does not leave them moved and the chat where it was.
            let brought = block_in_place(|| Brought::all(&own, &folder))?;
            let there = json!(ProjectOf::of(&project));
            if let Err(err) = self.k.db.put_solo_in_project(&row.id, &folder.to_string_lossy(), &there) {
                block_in_place(|| brought.back());
                return Err(err.into());
            }
            let moved = block_in_place(|| brought.settled(&own));
            self.sessions.record(
                &row.id,
                ev(EventKind::RunInProject, Actor::User, format!("放进项目「{}」", project.name)).to(Actor::Lead).data(
                    json!({
                        "project": { "id": project.id, "name": project.name },
                        "from": own.canonicalize().unwrap_or(own), "workdir": folder, "files": moved,
                    }),
                ),
            )?;
            was_open
        };
        self.k.tell(Happened::Relisted(&row.id));
        if was_open {
            // The chat is in the project either way; the next message opens it again.
            janus_base::config::logged(self.resume(&row.id).await, "opening a chat in its project");
        }
        Ok(())
    }

    async fn resume(&self, id: &str) -> Result<()> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        solos.resume_solo(id).await.map(drop)
    }

    /// Close Solo `id`'s session if it is open, for `op`, unless the rule refuses it (it is in a
    /// turn); whether it was open.
    pub(super) async fn close_between_turns(&self, id: &str, op: RecordOp, why: Parked) -> Result<bool, Refused> {
        let Some(solo) = self.solo(id) else {
            // Asked again under the lock: it may have moved, stopped or become a run since the
            // request came.
            let row = self.solo_row(id)?;
            self.stored_facts(&row).allowed(op)?;
            return Ok(false);
        };
        solo.facts(&solo.hub.st.lock().unwrap()).allowed(op)?;
        // Closing already, to free its seat: nobody was using it.
        let parking = solo.hub.st.lock().unwrap().main.parking();
        if !parking {
            self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Park(why))?;
        }
        let gone = tokio::time::timeout(CLOSING, self.registry.gone(id)).await;
        // A message got in first and it is in a turn now, or the agent does not let go.
        gone.map_err(|_| Refused::from(janus_model::record::ops::Why::from(SoloWhy::Busy(op))))?;
        Ok(!parking)
    }
}

/// A chat's files brought into a project's folder, until the chat is there too: all of them, or
/// none.
struct Brought(Vec<BroughtFile>);

struct BroughtFile {
    file: MovedFile,
    from: PathBuf,
    to: PathBuf,
    /// The folder is on another volume: a copy, the original still in its place.
    copied: bool,
}

impl Brought {
    /// Bring what is in `own` into `folder`, top level by top level; when one cannot be, those before
    /// it go back. A name already taken there is never overwritten nor merged into: it gets a number
    /// (「报告 2.md」). The chat's own `.git` stays behind, since it would turn the project into
    /// another repository.
    fn all(own: &Path, folder: &Path) -> Result<Brought> {
        let mut brought = Brought(vec![]);
        let Ok(entries) = std::fs::read_dir(own) else { return Ok(brought) };
        let mut names: Vec<_> = entries.filter_map(|e| Some(e.ok()?.file_name())).filter(|n| n != ".git").collect();
        names.sort();
        for name in names {
            let (from, name) = (own.join(&name), name.to_string_lossy().into_owned());
            let what = if from.is_dir() && !from.is_symlink() { Entry::Folder } else { Entry::File };
            let to = free_place(folder, &name, what);
            let copied = match bring(&from, &to) {
                Ok(copied) => copied,
                Err(err) => {
                    brought.back();
                    return Err(err).with_context(|| format!("「{name}」没能移到 {}", folder.display()));
                }
            };
            let called = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            brought.0.push(BroughtFile { file: MovedFile { name, to: called, what }, from, to, copied });
        }
        Ok(brought)
    }

    /// The chat stays where it was: so do its files.
    fn back(self) {
        for f in self.0 {
            let done = if f.copied { remove(&f.to) } else { std::fs::rename(&f.to, &f.from) };
            janus_base::config::logged(done.map_err(Into::into), "a chat's file not put back");
        }
    }

    /// The chat is in the project: nothing of what was brought stays in `own`, nor `own` when
    /// nothing else is in it. What moved.
    fn settled(self, own: &Path) -> Vec<MovedFile> {
        let mut moved = vec![];
        for f in self.0 {
            if f.copied {
                janus_base::config::logged(remove(&f.from).map_err(Into::into), "a chat's moved file not removed");
            }
            moved.push(f.file);
        }
        let _ = std::fs::remove_dir(own);
        moved
    }
}

/// `name` in `folder`, numbered when it is taken.
fn free_place(folder: &Path, name: &str, what: Entry) -> PathBuf {
    let path = Path::new(name);
    let (stem, ext) = match (what, path.file_stem(), path.extension()) {
        (Entry::File, Some(stem), Some(ext)) => {
            (stem.to_string_lossy().into_owned(), format!(".{}", ext.to_string_lossy()))
        }
        _ => (name.to_string(), String::new()),
    };
    std::iter::once(name.to_string())
        .chain((2..).map(|n| format!("{stem} {n}{ext}")))
        .map(|n| folder.join(n))
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .expect("a free number")
}

/// Rename `from` to `to`, or copy it when they are on different volumes; whether it was copied. A
/// copy that fails leaves nothing at `to`.
fn bring(from: &Path, to: &Path) -> std::io::Result<bool> {
    match std::fs::rename(from, to) {
        Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {}
        done => return done.map(|()| false),
    }
    copy_whole(from, to).map(|()| true)
}

fn copy_whole(from: &Path, to: &Path) -> std::io::Result<()> {
    copy(from, to).inspect_err(|_| {
        let _ = remove(to);
    })
}

fn remove(path: &Path) -> std::io::Result<()> {
    if path.is_dir() && !path.is_symlink() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    if !from.is_dir() {
        return std::fs::copy(from, to).map(drop);
    }
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// What a chat's session that was loaded again is told, ahead of the person's next words, once it
/// was put in a project and no prompt has gone in since: a loaded session keeps the system layer
/// it had, which knows nothing of the project. `guide` is what a new session there is told.
pub fn moved_note(events: &[Event], guide: &str, lang: Lang) -> Option<String> {
    let moved = events
        .iter()
        .rev()
        .take_while(|e| e.kind() != EventKind::SessionPrompt)
        .find(|e| e.kind() == EventKind::RunInProject)?;
    let d = moved.data.as_ref()?;
    let (name, folder) = (d["project"]["name"].as_str()?, d["workdir"].as_str()?);
    let files: Vec<MovedFile> = serde_json::from_value(d["files"].clone()).unwrap_or_default();
    let renamed: Vec<String> =
        files.iter().filter(|f| f.name != f.to).map(|f| format!("{} → {}", f.name, f.to)).collect();
    let files = match (files.is_empty(), renamed.is_empty()) {
        (true, _) => String::new(),
        (false, true) => lang
            .pick("你在原来目录里写的文件已经一起搬过来。", " The files you wrote in the old directory moved with it.")
            .to_string(),
        (false, false) => {
            let list = renamed.join(lang.pick("、", ", "));
            tr!(
                lang,
                "你在原来目录里写的文件已经一起搬过来，重名的改了名：{list}。",
                " The files you wrote in the old directory moved with it; those whose names were taken got new ones: {list}."
            )
        }
    };
    let said = tr!(
        lang,
        "（用户把这段对话放进了项目「{name}」。现在的工作目录是 {folder}，之后都在这里干活。{files}）",
        "(The user put this chat in the project “{name}”. Your working directory is now {folder}; work there from here on.{files})"
    );
    Some(format!("{said}\n\n{}", guide.trim()).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::scratch;

    /// Names already in the project stay as they are; the chat's files get a number, a folder whole.
    #[test]
    fn a_taken_name_is_numbered_and_nothing_is_overwritten() {
        let dir = scratch::dir("chat-files");
        let (own, folder) = (dir.join("own"), dir.join("project"));
        std::fs::create_dir_all(own.join("notes")).unwrap();
        std::fs::create_dir_all(own.join(".git")).unwrap();
        std::fs::create_dir_all(folder.join("notes")).unwrap();
        for (at, text) in
            [("own/a.md", "chat"), ("own/b.md", "chat"), ("own/notes/n.md", "chat"), ("project/a.md", "project")]
        {
            std::fs::write(dir.join(at), text).unwrap();
        }
        let moved = Brought::all(&own, &folder).unwrap().settled(&own);
        let went: Vec<(&str, &str)> = moved.iter().map(|m| (m.name.as_str(), m.to.as_str())).collect();
        assert_eq!(went, vec![("a.md", "a 2.md"), ("b.md", "b.md"), ("notes", "notes 2")]);
        let read = |at: &str| std::fs::read_to_string(folder.join(at)).unwrap();
        assert_eq!(
            (read("a.md"), read("a 2.md"), read("notes 2/n.md")),
            ("project".into(), "chat".into(), "chat".into())
        );
        assert!(own.join(".git").exists() && !folder.join(".git").exists(), "its own repository stays behind");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// One file that cannot be brought leaves the chat's directory as it was, and nothing in the
    /// project; so does a chat that could not be put there after its files were.
    #[test]
    fn a_move_that_fails_puts_everything_back() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch::dir("chat-files-back");
        let (own, folder) = (dir.join("own"), dir.join("project"));
        std::fs::create_dir_all(own.join("locked")).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        for at in ["a.md", "locked/in.md"] {
            std::fs::write(own.join(at), "chat").unwrap();
        }
        let mode = |at: &Path, mode| std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
        let whole = || {
            assert_eq!(std::fs::read_to_string(own.join("a.md")).unwrap(), "chat");
            assert_eq!(std::fs::read_to_string(own.join("locked/in.md")).unwrap(), "chat");
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "nothing is left in the project");
        };
        // A folder nobody may write to is not moved: its own `..` would change.
        mode(&own.join("locked"), 0o500);
        let failed = Brought::all(&own, &folder).map(drop).unwrap_err();
        mode(&own.join("locked"), 0o700);
        assert!(format!("{failed:#}").contains("「locked」没能移到"), "{failed:#}");
        whole();
        Brought::all(&own, &folder).unwrap().back();
        whole();
        // Between volumes, half a copy goes too.
        mode(&own.join("locked/in.md"), 0o000);
        assert!(copy_whole(&own.join("locked"), &folder.join("locked")).is_err());
        mode(&own.join("locked/in.md"), 0o600);
        whole();
        let _ = std::fs::remove_dir_all(dir);
    }
}
