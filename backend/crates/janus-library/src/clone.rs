//! Projects cloned from a Git repository. The clone goes on after the request that asked for it: it
//! is kept as a setup object (`ProjectClone`) until its folder is there and the project is made, or
//! until the person has seen why it did not come to that. The sidebar lists it, and is told of
//! each change like any other of the projects'.

use crate::Library;
use crate::project::{Project, ProjectFrom, ProjectInput};
use anyhow::{Context, Result, bail};
use janus_base::git::{self, CloneError};
use janus_base::lang::Lang;
use janus_base::util::{new_id, now_ms};
use janus_base::wire_enum;
use janus_store::{ConfigKind, Db, Setting};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;

/// How long a clone may take.
const LIMIT: Duration = Duration::from_secs(30 * 60);

/// A project on its way from a Git repository, as stored (`configs` kind `project_clone`).
// @project-doc docs/domains/20261031-agents_and_employees.md#project_from
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProjectClone {
    /// The project it becomes, checked; its folder is not there yet. The clone goes by its id.
    pub project: Project,
    /// The repository's address, which carries no sign-in (`git::address`).
    pub url: String,
    pub started_at: i64,
    /// Why it ended without a project; `None` while it goes on.
    pub failure: Option<CloneFailure>,
}

/// Why a clone ended without a project.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CloneFailure {
    /// It took longer than it may.
    TimedOut,
    /// Janus ended while it went on.
    Restarted,
    /// Its folder is something else's by now.
    Taken,
    /// What git or the system said.
    Said(String),
}

impl CloneFailure {
    fn text(&self, l: Lang) -> String {
        match self {
            CloneFailure::TimedOut => l
                .pick(
                    "30 分钟还没克隆完，已经停下。可以先在终端里克隆好，再选那个文件夹",
                    "It was not done after 30 minutes, so it stopped. Clone it in a terminal, then pick that folder",
                )
                .into(),
            CloneFailure::Restarted => l.pick("Janus 退出时还没克隆完", "Janus quit before the clone was done").into(),
            CloneFailure::Taken => l
                .pick(
                    "克隆的时候，那个位置有了别的文件或项目",
                    "Other files or another project took its place meanwhile",
                )
                .into(),
            CloneFailure::Said(what) => what.clone(),
        }
    }
}

impl Setting for ProjectClone {
    const KIND: ConfigKind = ConfigKind::ProjectClone;
    fn id(&self) -> &str {
        &self.project.id
    }
}

impl ProjectClone {
    /// The folder it is cloned into, beside where the project's will be, so that it takes its place
    /// in one step. Its name is this clone's own: Janus made it and may remove it.
    fn staging(&self) -> PathBuf {
        let folder = Path::new(&self.project.path);
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        folder.with_file_name(format!(".{name}.janus-{}", self.project.id))
    }
}

wire_enum! {
    /// Where a clone stands.
    pub enum CloneState {
        Cloning = "cloning",
        /// Told to stop, and not gone yet.
        Stopping = "stopping",
        Failed = "failed",
    }
}

/// A clone as the app shows it: beside the projects, until it is one.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CloneRow {
    /// The id the project will have.
    pub id: String,
    pub name: String,
    pub path: String,
    pub url: String,
    pub state: CloneState,
    /// What the end of its row says.
    pub line: &'static str,
    /// Why it failed.
    pub why: Option<String>,
}

impl Library {
    /// The clones going on or failed, the last started first.
    fn clones(&self) -> Result<Vec<ProjectClone>> {
        let mut clones = self.k.db.list::<ProjectClone>()?;
        clones.sort_by_key(|c| std::cmp::Reverse(c.started_at));
        Ok(clones)
    }

    /// `clones` as the app shows them, written in `l`.
    pub fn clone_rows(&self, l: Lang) -> Result<Vec<CloneRow>> {
        Ok(self.clones()?.into_iter().map(|c| self.clone_row(c, l)).collect())
    }

    fn clone_row(&self, c: ProjectClone, l: Lang) -> CloneRow {
        let (state, line) = if c.failure.is_some() {
            (CloneState::Failed, l.pick("没克隆下来", "Not cloned"))
        } else if self.state.clones.lock().unwrap().contains_key(&c.project.id) {
            (CloneState::Cloning, l.pick("正在克隆", "Cloning"))
        } else {
            (CloneState::Stopping, l.pick("正在取消", "Stopping"))
        };
        let why = c.failure.as_ref().map(|f| f.text(l));
        CloneRow { id: c.project.id, name: c.project.name, path: c.project.path, url: c.url, state, line, why }
    }

    /// The projects, with those the clones going on become: whom one is given to has to stay until it
    /// is made.
    pub(crate) fn projects_and_to_come(&self) -> Result<Vec<Project>> {
        let mut projects = self.projects()?;
        projects.extend(going_in(&self.k.db.conn())?.into_iter().map(|c| c.project));
        Ok(projects)
    }

    /// The clones going on now, by id: restarting Janus would cut them off.
    pub fn cloning(&self) -> Vec<String> {
        self.state.clones.lock().unwrap().keys().cloned().collect()
    }

    /// Start cloning the project `input` asks for. It is checked as one that is saved, and its folder
    /// must be free; what fails after this is said in the clone's row.
    pub fn clone_project(self: &Arc<Self>, input: &ProjectInput, l: Lang) -> Result<CloneRow> {
        let Some(ProjectFrom::Git { url, .. }) = &input.from else { bail!("缺少 from.git") };
        let _one_at_a_time = self.placing();
        let mut project = self.checked_project(input)?;
        project.id = new_id("w");
        let clone = ProjectClone { project, url: url.trim().into(), started_at: now_ms(), failure: None };
        for other in self.clones()?.into_iter().filter(|c| c.project.path == clone.project.path) {
            if other.failure.is_none() {
                bail!("已经在往 {} 克隆了", other.project.path);
            }
            // Asked for again: how it went before no longer matters.
            self.k.db.delete_config(ConfigKind::ProjectClone, &other.project.id)?;
        }
        let staging = clone.staging();
        std::fs::create_dir(&staging).with_context(|| format!("建不了文件夹 {}", staging.display()))?;
        if let Err(err) = self.k.db.put(&clone, clone.started_at) {
            remove_staging(&staging);
            return Err(err);
        }
        let (stop, stopped) = oneshot::channel();
        self.state.clones.lock().unwrap().insert(clone.project.id.clone(), stop);
        self.projects_changed();
        let (library, going) = (self.clone(), clone.clone());
        tokio::spawn(async move {
            let stop = async {
                let _ = stopped.await;
            };
            let done = git::clone(&going.url, &staging, LIMIT, library.k.cfg.local_remotes, stop).await;
            let id = going.project.id.clone();
            let ended = tokio::task::spawn_blocking(move || library.end_clone(going, done)).await;
            if let Some(Err(err)) = janus_base::config::logged(ended.map_err(Into::into), "ending a clone") {
                janus_base::config::log(format!("clone {id} not ended: {err:#}"));
            }
        });
        Ok(self.clone_row(clone, l))
    }

    /// A clone ended: make its project, or remove what it left and say why, or, when the person
    /// stopped it, forget it.
    fn end_clone(&self, mut clone: ProjectClone, done: std::result::Result<(), CloneError>) -> Result<()> {
        let staging = clone.staging();
        let id = clone.project.id.clone();
        let settled = {
            // In the order `clone_project` takes them: the other way round, a clone that ends as another
            // starts would wait for it for ever, and it for this one.
            let _one_at_a_time = self.placing();
            // Held until the project is there: a stop comes before that or finds no clone to stop.
            let mut going = self.state.clones.lock().unwrap();
            let stopped = going.remove(&id).is_none();
            match done {
                _ if stopped => Err(None),
                Ok(()) => self.settle_project(&clone, &staging).map_err(Some),
                Err(CloneError::TimedOut) => Err(Some(CloneFailure::TimedOut)),
                Err(CloneError::Stopped) => Err(None),
                Err(CloneError::Said(what)) => Err(Some(CloneFailure::Said(what))),
            }
        };
        let Err(failure) = settled else {
            self.told_of_project(&id);
            return Ok(());
        };
        remove_staging(&staging);
        match failure {
            Some(why) => {
                clone.failure = Some(why);
                self.k.db.put(&clone, now_ms())?;
            }
            None => self.k.db.delete_config(ConfigKind::ProjectClone, &id)?,
        }
        self.projects_changed();
        Ok(())
    }

    /// Put the finished clone in its place and make the project of it, while the caller holds `placing`.
    fn settle_project(&self, clone: &ProjectClone, staging: &Path) -> std::result::Result<(), CloneFailure> {
        let folder = Path::new(&clone.project.path);
        if self.free_folder(folder, "").is_err() {
            return Err(CloneFailure::Taken);
        }
        // Onto nothing or an empty folder; one with anything in it is refused by the system.
        if let Err(err) = std::fs::rename(staging, folder) {
            return Err(if folder.exists() { CloneFailure::Taken } else { CloneFailure::Said(err.to_string()) });
        }
        if let Err(err) = self.turn_into_project(&clone.project.id) {
            let _ = std::fs::rename(folder, staging);
            return Err(CloneFailure::Said(format!("{err:#}")));
        }
        Ok(())
    }

    /// Put the project of clone `id` in the clone's place, in one write: as it is stored now, whom it
    /// is given to having maybe changed since it started (`accept_in`).
    fn turn_into_project(&self, id: &str) -> Result<()> {
        let mut conn = self.k.db.conn();
        let tx = conn.transaction()?;
        let clone = going_in(&tx)?.into_iter().find(|c| c.project.id == id).context("克隆的记录不在了")?;
        let project = serde_json::to_value(&clone.project)?;
        self.k.db.put_config_in(&tx, ConfigKind::Project, id, &project, now_ms())?;
        Db::delete_config_in(&tx, ConfigKind::ProjectClone, id)?;
        tx.commit()?;
        Ok(())
    }

    /// Stop clone `id`, or, when it failed, forget it. `false` when there is none.
    pub fn drop_clone(&self, id: &str) -> Result<bool> {
        let mut going = self.state.clones.lock().unwrap();
        let Some(clone) = self.k.db.get::<ProjectClone>(id)? else { return Ok(false) };
        if clone.failure.is_some() {
            self.k.db.delete_config(ConfigKind::ProjectClone, id)?;
        } else {
            // Its end is awaited where it goes on (`end_clone`), which removes its folder.
            going.remove(id);
        }
        drop(going);
        self.projects_changed();
        Ok(true)
    }

    /// At start: a clone Janus did not see the end of leaves nothing in the person's folder.
    pub fn settle_clones(&self) -> Result<()> {
        let going = going_in(&self.k.db.conn())?;
        for mut clone in going {
            remove_staging(&clone.staging());
            clone.failure = Some(CloneFailure::Restarted);
            self.k.db.put(&clone, now_ms())?;
        }
        Ok(())
    }
}

/// The clones going on, as `conn` has them.
pub(crate) fn going_in(conn: &Connection) -> Result<Vec<ProjectClone>> {
    Ok(Db::list_in::<ProjectClone>(conn)?.into_iter().filter(|c| c.failure.is_none()).collect())
}

/// Remove the folder a clone was made in. What git started may write there for a moment more, so
/// it is tried again before giving up.
fn remove_staging(staging: &Path) {
    let mut left = None;
    for _ in 0..10 {
        match std::fs::remove_dir_all(staging) {
            Ok(()) => return,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
            Err(err) => left = Some(err),
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if let Some(err) = left {
        janus_base::config::log(format!("{} not removed after a clone: {err}", staging.display()));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testkit::{library, library_with, people};
    use janus_base::testkit::git;
    use janus_model::who::One;
    use serde_json::{Value, json};

    /// A library over `name`'s scratch directory, with `dev` in it and `code` in the person's home.
    fn at(name: &str) -> (Arc<Library>, PathBuf) {
        let dir = janus_base::testkit::scratch::dir(name);
        let app = library(&dir);
        people(&app, &[("dev", false)]);
        let code = app.k.cfg.host_home.join("code");
        std::fs::create_dir_all(&code).unwrap();
        (app, code.canonicalize().unwrap())
    }

    /// A repository called `calc` with one file, and its address.
    fn repo(app: &Library) -> String {
        let of = app.k.cfg.host_home.join("remote/calc");
        std::fs::create_dir_all(&of).unwrap();
        git(&of, &["init", "-q"]);
        std::fs::write(of.join("a.txt"), "a").unwrap();
        git(&of, &["add", "a.txt"]);
        git(&of, &["commit", "-qm", "a"]);
        format!("file://{}", of.display())
    }

    fn ask(app: &Arc<Library>, url: &str, more: Value) -> Result<CloneRow> {
        let mut input = json!({ "from": { "git": { "url": url, "into": "~/code" } }, "who": { "employee": "dev" } });
        input.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        app.clone_project(&janus_base::testkit::input(input), Lang::Zh)
    }

    /// `clone` ends with its folder there.
    pub(crate) fn ended_well(app: &Library, clone: ProjectClone) {
        std::fs::create_dir(clone.staging()).unwrap();
        app.state.clones.lock().unwrap().insert(clone.project.id.clone(), oneshot::channel().0);
        app.end_clone(clone, Ok(())).unwrap();
        assert!(app.clones().unwrap().is_empty());
    }

    async fn until(what: &str, done: impl Fn() -> bool) {
        for _ in 0..600 {
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what} never came");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
        names.sort();
        names
    }

    /// The project comes when its folder is there; the clone's row is what there is until then.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_repository_becomes_a_project() {
        let (app, code) = at("clone-project");
        let url = repo(&app);
        let row = ask(&app, &url, json!({ "sharedContext": "用 pnpm" })).unwrap();
        assert_eq!((row.name.as_str(), row.state, row.line), ("calc", CloneState::Cloning, "正在克隆"));
        assert!(app.used_by(&One::Employee("dev".into())).unwrap().is_some(), "whom it is given to stays");
        until("the project", || app.find_project(&row.id).unwrap().is_some()).await;
        until("the clone's end", || app.clone_rows(Lang::Zh).unwrap().is_empty()).await;
        let project = app.project(&row.id).unwrap();
        assert_eq!((PathBuf::from(&project.path), project.shared_context.as_str()), (code.join("calc"), "用 pnpm"));
        assert_eq!(std::fs::read_to_string(code.join("calc/a.txt")).unwrap(), "a");
        assert_eq!(names(&code), ["calc"], "nothing else is left");
        let again = ask(&app, &url, json!({})).unwrap_err().to_string();
        assert!(again.contains("已经是项目「calc」"), "{again}");
    }

    /// What is wrong is refused before anything is made: the address, the folder, the project.
    #[tokio::test]
    async fn a_clone_is_checked_before_it_starts() {
        let dir = janus_base::testkit::scratch::dir("clone-checked");
        let app = library_with(&dir, |cfg| cfg.local_remotes = false);
        people(&app, &[("dev", false)]);
        let code = app.k.cfg.host_home.join("code");
        std::fs::create_dir_all(code.join("full")).unwrap();
        std::fs::write(code.join("full/a.txt"), "mine").unwrap();
        let refused = ["", "ext::sh -c id", "file:///tmp/x.git", "/tmp/x.git", "--upload-pack=id", "http://host/x.git"];
        for url in refused {
            assert!(ask(&app, url, json!({})).is_err(), "{url}");
        }
        let signed = ask(&app, "https://me:s3cret@host/x.git", json!({})).unwrap_err().to_string();
        assert!(signed.contains("不要带用户名和密码") && !signed.contains("s3cret"), "{signed}");
        let err = |url: &str, more: Value| ask(&app, url, more).unwrap_err().to_string();
        assert!(err("https://host/full.git", json!({})).contains("已经有文件了"));
        assert!(err("https://host/.git", json!({})).contains("名字"));
        assert!(ask(&app, "https://host/x.git", json!({ "who": { "employee": "nobody" } })).is_err());
        assert!(app.clones().unwrap().is_empty());
        assert_eq!(names(&code), ["full"]);
        assert_eq!(std::fs::read_to_string(code.join("full/a.txt")).unwrap(), "mine");
    }

    /// One that fails says why and leaves nothing; asked for again it starts over, and can be
    /// forgotten.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_clone_that_fails_leaves_only_why() {
        let (app, code) = at("clone-fails");
        let failed = |id: &str| {
            let rows = app.clone_rows(Lang::Zh).unwrap();
            rows.into_iter().find(|r| r.id == id && r.state == CloneState::Failed)
        };
        let first = ask(&app, "file:///nowhere/calc.git", json!({})).unwrap();
        until("the failure", || failed(&first.id).is_some()).await;
        assert!(failed(&first.id).unwrap().why.is_some_and(|w| w.contains("/nowhere/calc")));
        assert!(names(&code).is_empty() && app.projects().unwrap().is_empty());
        assert!(app.used_by(&One::Employee("dev".into())).unwrap().is_none());
        let second = ask(&app, "file:///nowhere/calc.git", json!({})).unwrap();
        until("the second failure", || failed(&second.id).is_some()).await;
        assert!(failed(&first.id).is_none(), "the new one takes its place");
        assert!(app.drop_clone(&second.id).unwrap() && !app.drop_clone(&second.id).unwrap());
        assert!(app.clones().unwrap().is_empty());
    }

    /// The person can stop one that goes on; the same folder is not cloned into twice meanwhile.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_clone_can_be_stopped() {
        let (app, code) = at("clone-stopped");
        // Takes the connection and never answers.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/calc.git", silent.local_addr().unwrap());
        let row = ask(&app, &url, json!({})).unwrap();
        assert_eq!(names(&code), [format!(".calc.janus-{}", row.id)]);
        assert!(ask(&app, &url, json!({})).unwrap_err().to_string().contains("已经在往"));
        assert!(app.drop_clone(&row.id).unwrap());
        until("its end", || app.clones().unwrap().is_empty()).await;
        assert!(names(&code).is_empty() && app.projects().unwrap().is_empty());
    }

    /// A folder that filled up meanwhile is left as it is.
    #[tokio::test]
    async fn a_place_taken_meanwhile_is_not_written_over() {
        let (app, code) = at("clone-taken");
        let project = Project {
            id: "w1".into(),
            name: "calc".into(),
            path: code.join("calc").to_string_lossy().into(),
            ..Default::default()
        };
        let clone = ProjectClone { project, url: "https://h/calc".into(), started_at: 1, failure: None };
        std::fs::create_dir(clone.staging()).unwrap();
        std::fs::create_dir(code.join("calc")).unwrap();
        std::fs::write(code.join("calc/mine.txt"), "mine").unwrap();
        app.k.db.put(&clone, 1).unwrap();
        app.state.clones.lock().unwrap().insert("w1".into(), oneshot::channel().0);
        app.end_clone(clone, Ok(())).unwrap();
        assert_eq!(app.clones().unwrap()[0].failure, Some(CloneFailure::Taken));
        assert_eq!(names(&code), ["calc"]);
        assert_eq!(names(&code.join("calc")), ["mine.txt"]);
    }

    /// A clone that ends while something else is being saved waits with nothing in hand: who saves may
    /// be starting another clone, and need the list of them.
    #[tokio::test]
    async fn a_clone_that_ends_waits_its_turn_empty_handed() {
        let (app, code) = at("clone-turn");
        let project = Project {
            id: "w1".into(),
            name: "calc".into(),
            path: code.join("calc").to_string_lossy().into(),
            ..Default::default()
        };
        let clone = ProjectClone { project, url: "https://h/calc".into(), started_at: 1, failure: None };
        app.k.db.put(&clone, 1).unwrap();
        std::thread::scope(|s| {
            let saving = app.placing();
            let ending = s.spawn(|| ended_well(&app, clone));
            std::thread::sleep(Duration::from_millis(200));
            assert!(app.state.clones.try_lock().is_ok(), "the clones are free");
            assert!(!ending.is_finished());
            drop(saving);
        });
        assert!(app.find_project("w1").unwrap().is_some());
    }

    /// After a restart a clone that was going on is a failed one, its folder gone and no other.
    #[tokio::test]
    async fn a_restart_clears_what_a_clone_left() {
        let (app, code) = at("clone-restart");
        let project = Project {
            id: "w1".into(),
            name: "calc".into(),
            path: code.join("calc").to_string_lossy().into(),
            ..Default::default()
        };
        let clone = ProjectClone { project, url: "https://h/calc".into(), started_at: 1, failure: None };
        std::fs::create_dir_all(clone.staging().join(".git")).unwrap();
        std::fs::create_dir(code.join(".calc.mine")).unwrap();
        app.k.db.put(&clone, 1).unwrap();
        app.settle_clones().unwrap();
        let row = &app.clone_rows(Lang::Zh).unwrap()[0];
        assert_eq!((row.state, row.why.as_deref()), (CloneState::Failed, Some("Janus 退出时还没克隆完")));
        assert_eq!(names(&code), [".calc.mine"]);
    }
}
