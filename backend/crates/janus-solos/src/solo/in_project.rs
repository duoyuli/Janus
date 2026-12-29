//! Putting a temporary chat in a project: from then on it works in the project's folder, or in a copy
//! of it when that is not free (`solo::copy`), reads its
//! shared context and memory, and others can be brought in. What was said stays; the files it
//! wrote in its own directory move to the project's folder with it. What moves is written down first
//! (`Brought`), so a move the service was stopped in is finished or taken back when it starts again.

use super::CLOSING;
use super::copy::ChatCopy;
use crate::Solos;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::tr;
use janus_base::wire_enum;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_library::project::Project;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::ops::RecordOp;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::session::status::Parked;
use janus_model::solo::ops::SoloWhy;
use janus_model::worktrees::StartedBy;
use janus_session::action::Refused;
use janus_session::{ProjectOf, RecordSnapshot, SendTo, Steer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{ErrorKind, Write};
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
    /// its files move, and the session opens again where it works in the project; a chat nobody had open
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
            // Not awaited, so that a request given up meanwhile does not leave them moved and the chat
            // where it was.
            block_in_place(|| self.bring_into(row, &project, folder))?;
            was_open
        };
        self.k.tell(Happened::Relisted(&row.id));
        if was_open {
            // The chat is in the project either way; the next message opens it again.
            janus_base::config::logged(self.resume(&row.id).await, "opening a chat in its project");
        }
        Ok(())
    }

    /// Chat `row`, its session closed, works in `project` from now on: where in it is judged as for a chat
    /// that starts there, and its files go to that place, the project's folder or the chat's copy. All of
    /// it, or none.
    fn bring_into(&self, row: &RecordRow, project: &Project, folder: PathBuf) -> Result<()> {
        let dirs = row.kind.dirs(&self.k.cfg.layout, &row.id);
        let there = json!(ProjectOf::of(project));
        let mut with_project = row.snapshot.clone();
        with_project["project"] = there.clone();
        let place = {
            // Not longer: between volumes the files are copied, which may take minutes, and a chat that is not
            // in a turn keeps nobody out of the folder.
            let _writing = self.worktree_writes.take();
            let by = if row.origin.dispatches(&with_project) { StartedBy::Dispatcher } else { StartedBy::Person };
            self.place_chat(&row.id, folder, by, false, Lang::of_snapshot(&row.snapshot))?
        };
        let take_back = || {
            let _writing = self.worktree_writes.take();
            self.take_back_copy(&row.id, &place);
        };
        let brought = Brought::all(&dirs.work, &place.workdir, dirs.data.join(MOVING)).inspect_err(|_| take_back())?;
        let stored = self.k.db.put_solo_in_project(&row.id, &place.workdir.written(), &there, &place.snapshot());
        stored.inspect_err(|_| {
            brought.back();
            take_back();
        })?;
        self.moved_with(&row.id, &project.id, &project.name, &brought, place.told())?;
        // What it wrote is in the copy, and on no branch.
        self.look_at_copy(&row.id);
        Ok(())
    }

    /// Chat `id` is stored as project `project`'s, `place` saying where it works: nothing of what it brought stays behind, and its
    /// log says where it went.
    fn moved_with(&self, id: &str, project: &str, name: &str, brought: &Brought, place: Value) -> Result<()> {
        let settled = brought.settled();
        // A chat is put in a project once.
        if self.k.db.latest_event(id, EventKind::RunInProject)?.is_none() {
            let own = &brought.own;
            let moved: Vec<&MovedFile> = brought.files.iter().map(|f| &f.file).collect();
            self.sessions.record(
                id,
                ev(EventKind::RunInProject, Actor::User, format!("放进项目「{name}」")).to(Actor::Lead).data(json!({
                    "project": { "id": project, "name": name },
                    "from": own.real_path().unwrap_or_else(|_| own.clone()), "workdir": brought.folder, "files": moved,
                }))
                .also(place),
            )?;
        }
        brought.over(settled, "a chat's moved file not removed");
        Ok(())
    }

    /// After a restart: the chats the service was stopped in while their files moved. One stored as
    /// the project's is finished; any other goes back to be the temporary chat it was. One that
    /// fails is logged, and the next start tries it again.
    pub(super) fn recover_moves(&self) {
        let chats = RecordKind::Solo(SoloKind::Chat);
        let all = chats.dirs(&self.k.cfg.layout, "").data;
        let Ok(entries) = std::fs::read_dir(all) else { return };
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            let journal = entry.path().join(MOVING);
            if journal.exists() {
                janus_base::config::logged(self.recover_move(&id, journal), &format!("recovering the move of {id}"));
            }
        }
    }

    fn recover_move(&self, id: &str, journal: PathBuf) -> Result<()> {
        let Some(brought) = Brought::written(journal.clone())? else {
            // Stopped before it was written: nothing had moved.
            return Ok(janus_base::sys::remove_file(journal)?);
        };
        // A folder on a volume that is not there now says nothing of what is in it.
        anyhow::ensure!(brought.folder.is_dir(), "{} is not there", brought.folder.display());
        let row = self.k.db.record(id)?.context("the chat is not there")?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let place = ChatCopy::of(&snapshot).map_or_else(|| json!({}), |c| c.told());
        match snapshot.project.filter(|p| !p.id.is_empty()) {
            Some(project) => self.moved_with(id, &project.id, &project.name, &brought, place),
            None => {
                brought.back();
                Ok(())
            }
        }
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

/// Where a chat's data says what is moving, while it is (`Brought`).
const MOVING: &str = "moving.jsonl";

/// A chat's files brought into a project's folder, until the chat is there too: all of them, or
/// none. `journal` says the same on disk, each file before anything happens to it, and goes once
/// the files are all here or all there.
struct Brought {
    own: PathBuf,
    folder: PathBuf,
    files: Vec<BroughtFile>,
    journal: PathBuf,
}

/// The journal's first line; a `BroughtFile` on each line after it, the last one for a file holds.
#[derive(Serialize, Deserialize)]
struct Moving {
    own: PathBuf,
    folder: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BroughtFile {
    #[serde(flatten)]
    file: MovedFile,
    /// The folder is on another volume: a copy, the original still in its place.
    copied: bool,
}

impl Brought {
    /// Bring what is in `own` into `folder`, top level by top level; when one cannot be, all go
    /// back. A name already taken there is never overwritten nor merged into: it gets a number
    /// (「报告 2.md」). The chat's own `.git` stays behind, since it would turn the project into
    /// another repository.
    fn all(own: &Path, folder: &Path, journal: PathBuf) -> Result<Brought> {
        let mut brought = Brought { own: own.to_path_buf(), folder: folder.to_path_buf(), files: vec![], journal };
        match brought.bring() {
            Ok(()) => Ok(brought),
            Err(err) => {
                brought.back();
                Err(err)
            }
        }
    }

    fn bring(&mut self) -> Result<()> {
        if let Some(data) = self.journal.parent() {
            std::fs::create_dir_all(data)?;
        }
        let mut journal = std::fs::File::create(&self.journal)?;
        write_line(&mut journal, &Moving { own: self.own.clone(), folder: self.folder.clone() })?;
        let Ok(entries) = std::fs::read_dir(&self.own) else { return Ok(()) };
        let mut names: Vec<_> = entries.filter_map(|e| Some(e.ok()?.file_name())).filter(|n| n != ".git").collect();
        names.sort();
        for name in names {
            let (from, name) = (self.own.join(&name), name.to_string_lossy().into_owned());
            let what = if from.is_dir() && !from.is_symlink() { Entry::Folder } else { Entry::File };
            let to = free_place(&self.folder, &name, what);
            let called = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut file = BroughtFile { file: MovedFile { name: name.clone(), to: called, what }, copied: false };
            write_line(&mut journal, &file)?;
            let mut done = janus_base::sys::rename(&from, &to);
            if done.as_ref().is_err_and(|err| err.kind() == ErrorKind::CrossesDevices) {
                file.copied = true;
                write_line(&mut journal, &file)?;
                done = copy(&from, &to);
            }
            self.files.push(file);
            done.with_context(|| format!("「{name}」没能移到 {}", self.folder.display()))?;
        }
        Ok(())
    }

    /// What `journal` says was moving; none when it was not written yet. A last line cut short is
    /// of a file nothing had happened to.
    fn written(journal: PathBuf) -> Result<Option<Brought>> {
        let text = std::fs::read_to_string(&journal)?;
        let mut lines = text.lines();
        let Some(Moving { own, folder }) = lines.next().and_then(|l| serde_json::from_str(l).ok()) else {
            return Ok(None);
        };
        let mut files: Vec<BroughtFile> = vec![];
        for file in lines.map_while(|l| serde_json::from_str::<BroughtFile>(l).ok()) {
            files.retain(|f| f.file.name != file.file.name);
            files.push(file);
        }
        Ok(Some(Brought { own, folder, files, journal }))
    }

    /// The chat stays where it was: so do its files. One that had not moved yet stays as it is, and
    /// so does what has its name in the project.
    fn back(&self) {
        let back = self.files.iter().map(|f| {
            let (from, to) = (self.own.join(&f.file.name), self.folder.join(&f.file.to));
            match (f.copied, there(&from)) {
                (true, true) => remove(&to),
                (false, false) if there(&to) => janus_base::sys::rename(&to, &from),
                _ => Ok(()),
            }
        });
        self.over(every(back), "a chat's file not put back");
    }

    /// The chat is in the project: nothing of what was brought stays in its own directory, nor the
    /// directory when nothing else is in it.
    fn settled(&self) -> std::io::Result<()> {
        let gone = every(self.files.iter().filter(|f| f.copied).map(|f| remove(&self.own.join(&f.file.name))));
        let _ = std::fs::remove_dir(&self.own);
        gone
    }

    /// Nothing is moving any more. What could not be `done` is logged, and the next start tries it
    /// again.
    fn over(&self, done: std::io::Result<()>, what: &str) {
        let done = done.and_then(|()| janus_base::sys::remove_file(&self.journal));
        janus_base::config::logged(done.map_err(Into::into), what);
    }
}

/// On disk before what it says happens.
fn write_line(journal: &mut std::fs::File, line: &impl Serialize) -> Result<()> {
    writeln!(journal, "{}", serde_json::to_string(line)?)?;
    Ok(journal.sync_data()?)
}

/// All of them tried; the first that failed.
fn every(done: impl Iterator<Item = std::io::Result<()>>) -> std::io::Result<()> {
    let mut all = Ok(());
    for one in done {
        all = all.and(one);
    }
    all
}

/// Whether something is at `path`, a link that leads nowhere too.
fn there(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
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
        .find(|p| !there(p))
        .expect("a free number")
}

/// Remove what is at `path`, if anything is.
fn remove(path: &Path) -> std::io::Result<()> {
    let gone = match path {
        link if link.is_symlink() => janus_base::sys::remove_link(link),
        folder if folder.is_dir() => janus_base::sys::remove_dir_all(folder),
        file => janus_base::sys::remove_file(file),
    };
    gone.or_else(|err| if err.kind() == ErrorKind::NotFound { Ok(()) } else { Err(err) })
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_symlink() {
        return janus_base::sys::link(std::fs::read_link(from)?, to);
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

    /// What the journal in `dir` says after it was written with `files`: name, name in the project,
    /// whether it is a copy.
    fn moving(dir: &Path, files: &[(&str, &str, bool)]) -> Brought {
        let journal = dir.join(MOVING);
        let mut file = std::fs::File::create(&journal).unwrap();
        write_line(&mut file, &Moving { own: dir.join("own"), folder: dir.join("project") }).unwrap();
        for (name, to, copied) in files {
            let moved = MovedFile { name: name.to_string(), to: to.to_string(), what: Entry::File };
            write_line(&mut file, &BroughtFile { file: moved, copied: *copied }).unwrap();
        }
        file.write_all(b"{\"name\":\"cut sh").unwrap();
        Brought::written(journal).unwrap().unwrap()
    }

    /// Taken back from what is on disk, wherever it was stopped: what moved goes back, half a copy
    /// goes, and what the person put in the project under a name that had not moved yet stays.
    #[test]
    fn a_move_stopped_half_way_goes_back_by_its_journal() {
        let dir = scratch::dir("chat-files-stopped");
        let (own, folder) = (dir.join("own"), dir.join("project"));
        for at in [&own, &folder] {
            std::fs::create_dir_all(at).unwrap();
        }
        std::fs::write(folder.join("moved 2.md"), "moved").unwrap();
        std::fs::write(own.join("copied.md"), "whole").unwrap();
        std::fs::write(folder.join("copied.md"), "who").unwrap();
        std::fs::write(own.join("next.md"), "chat").unwrap();
        std::fs::write(folder.join("next.md"), "person").unwrap();
        let files = [
            ("moved.md", "moved 2.md", false),
            ("copied.md", "copied.md", false),
            ("copied.md", "copied.md", true),
            ("next.md", "next.md", false),
        ];
        // Stopped again while going back, it goes on from there.
        for _ in 0..2 {
            moving(&dir, &files).back();
            let read = |at: &Path, name: &str| std::fs::read_to_string(at.join(name)).ok();
            for (name, text) in [("moved.md", "moved"), ("copied.md", "whole"), ("next.md", "chat")] {
                assert_eq!(read(&own, name).as_deref(), Some(text));
            }
            assert_eq!(read(&folder, "next.md").as_deref(), Some("person"));
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing of the chat's is left there");
            assert!(!dir.join(MOVING).exists());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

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
        let brought = Brought::all(&own, &folder, dir.join(MOVING)).unwrap();
        brought.settled().unwrap();
        let went: Vec<(&str, &str)> =
            brought.files.iter().map(|f| (f.file.name.as_str(), f.file.to.as_str())).collect();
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
        use janus_base::testkit::system::{pin, set_readable};
        let dir = scratch::dir("chat-files-back");
        let (own, folder) = (dir.join("own"), dir.join("project"));
        std::fs::create_dir_all(own.join("locked")).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        for at in ["a.md", "locked/in.md"] {
            std::fs::write(own.join(at), "chat").unwrap();
        }
        let whole = || {
            assert_eq!(std::fs::read_to_string(own.join("a.md")).unwrap(), "chat");
            assert_eq!(std::fs::read_to_string(own.join("locked/in.md")).unwrap(), "chat");
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "nothing is left in the project");
            assert!(!dir.join(MOVING).exists(), "nothing is moving");
        };
        let pinned = pin(&own.join("locked"));
        let failed = Brought::all(&own, &folder, dir.join(MOVING)).map(drop).unwrap_err();
        drop(pinned);
        assert!(format!("{failed:#}").contains("「locked」没能移到"), "{failed:#}");
        whole();
        Brought::all(&own, &folder, dir.join(MOVING)).unwrap().back();
        whole();
        // Between volumes, half a copy goes too.
        set_readable(&own.join("locked/in.md"), false);
        assert!(copy(&own.join("locked"), &folder.join("locked")).is_err());
        set_readable(&own.join("locked/in.md"), true);
        moving(&dir, &[("locked", "locked", true)]).back();
        whole();
        let _ = std::fs::remove_dir_all(dir);
    }
}
