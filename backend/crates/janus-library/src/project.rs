//! Projects: a folder, and what goes with the folder whoever works in it: its shared context, who
//! consolidates its memory, and the Agent its work goes to by default. What is done in one is above it
//! (goal runs in `janus-runs`; chats, Loops and the project memory in `janus-solos`).

use crate::Library;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::util::check_id;
use janus_base::util::expand_home;
use janus_base::util::new_id;
use janus_base::util::now_ms;
use janus_kernel::told::Happened;
use janus_model::who::{JustAgent, One, Who};
use janus_store::ConfigKind;
use janus_store::Setting;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A project, as stored (`configs` kind `project`): a folder, the shared context every session in
/// it reads, and the Agent its work goes to by default. Its memories and Loops name it by id.
// @project-doc docs/domains/20261031-agents_and_employees.md#projects
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    /// The folder, resolved; no other project has it.
    pub path: String,
    /// The Agent that gets what is started in it, unless the person picks someone else then: a digital
    /// employee or a team is picked for one piece of work, never kept here.
    pub who: JustAgent,
    /// The shared context (`shared_context_section`).
    pub shared_context: String,
    /// Whether its sessions get 「关于你」 (`Sessions::about_you`), unless the person turned it off for
    /// every session.
    pub about_you: bool,
    /// Whether its consolidations read the commits of its folder's git repository
    /// (`memory::commits`); a git project with no memories yet starts its first one from them.
    pub read_commits: bool,
    /// Who consolidates its memory; `None` for the Agent its work goes to (`kept_by`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeper: Option<One>,
}

impl Project {
    /// Whether its work goes to `one`, or `one` consolidates its memory.
    pub fn has(&self, one: &One) -> bool {
        One::from(self.who.clone()) == *one || self.keeper.as_ref() == Some(one)
    }

    /// Who consolidates its memory: whom the person picked, else the Agent its work goes to.
    pub fn kept_by(&self) -> One {
        self.keeper.clone().unwrap_or_else(|| self.who.clone().into())
    }
}

impl Setting for Project {
    const KIND: ConfigKind = ConfigKind::Project;
    fn id(&self) -> &str {
        &self.id
    }
}

/// A project as the app sends it (`POST /api/setup/projects`): an empty `id` makes a new one; what
/// is left out stays as it was.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectInput {
    pub id: String,
    pub name: Option<String>,
    pub path: Option<String>,
    /// Where a new project's folder comes from, when it is not one that is there (`path`).
    pub from: Option<ProjectFrom>,
    /// An Agent; anyone else is refused in words (`Library::checked_default`).
    pub who: Option<Who>,
    pub shared_context: Option<String>,
    pub about_you: Option<bool>,
    pub read_commits: Option<bool>,
    /// `null` goes back to the Agent its work goes to (`Project::kept_by`).
    #[serde(deserialize_with = "janus_base::wire::said")]
    pub keeper: Option<Option<One>>,
}

/// A folder Janus makes for a new project, in the folder `into`, which is there.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum ProjectFrom {
    /// An empty one called `name`.
    New { name: String, into: String },
    /// A clone of the Git repository at `url`, called as it is (`Library::clone_project`).
    Git { url: String, into: String },
}

impl Library {
    /// Every project, the oldest first. A list the person sees has them as `in_order` does.
    pub fn projects(&self) -> Result<Vec<Project>> {
        self.k.db.list::<Project>()
    }

    pub fn project(&self, id: &str) -> Result<Project> {
        self.find_project(id)?.ok_or_else(|| anyhow!("项目 {id} 不存在"))
    }

    /// Project `id`, or `None` when it was deleted: for work that goes on without it, so that a
    /// failed read is not taken for a deleted project.
    pub fn find_project(&self, id: &str) -> Result<Option<Project>> {
        self.k.db.get::<Project>(id)
    }

    /// The project whose folder is `dir`, a real path.
    pub fn project_at(&self, dir: &std::path::Path) -> Option<Project> {
        janus_base::config::logged(self.projects(), "reading the projects")?
            .into_iter()
            .find(|t| std::path::Path::new(&t.path) == dir)
    }

    /// Project `id`'s shared context with `lines` added at the end, one bullet each: what the
    /// editor opens with, unsaved, when the person takes up a lead's suggestions or a note.
    pub fn shared_context_draft(&self, id: &str, lines: &[String]) -> Result<String> {
        Ok(shared_context_with(&self.project(id)?.shared_context, lines))
    }

    /// The folder the person typed or picked (a project's, a chat's project), as the real path
    /// of a directory that is there: `~` is their home as Janus knows it (`host_home`).
    pub fn existing_folder(&self, typed: &str) -> Result<PathBuf> {
        let path = expand_home(typed.trim(), &self.k.cfg.host_home);
        if !path.is_dir() {
            bail!("目录不存在：{}", path.display());
        }
        Ok(path.real_path()?)
    }

    /// Where a folder called `name` would be made in `into`: one that is not there, or is there and
    /// empty. Nothing is made yet.
    fn folder_to_make(&self, into: &str, name: &str) -> Result<PathBuf> {
        let name = name.trim();
        if !janus_base::paths::is_file_name(name) {
            bail!("给文件夹起个名字，不能含「{}」", janus_base::paths::NOT_IN_A_NAME);
        }
        let dir = self.existing_folder(into)?.join(name);
        // A link that leads nowhere is there too.
        if dir.symlink_metadata().is_err() {
            return Ok(dir);
        }
        if !dir.is_dir() {
            bail!("{} 已经有了，换个名字", dir.display());
        }
        let dir = dir.real_path()?;
        self.free_folder(&dir, "")?;
        if std::fs::read_dir(&dir)?.next().is_some() {
            bail!("{} 里已经有文件了：换个名字，或者直接选这个文件夹", dir.display());
        }
        Ok(dir)
    }

    /// Refuses folder `dir` when it is a project already, other than project `id`.
    pub(crate) fn free_folder(&self, dir: &std::path::Path, id: &str) -> Result<()> {
        match self.project_at(dir).filter(|other| other.id != id) {
            Some(other) => bail!("这个文件夹已经是项目「{}」了", other.name),
            None => Ok(()),
        }
    }

    /// `who` as a project keeps it by default: an Agent that is there.
    fn checked_default(&self, who: &Who) -> Result<JustAgent> {
        let Who::Agent(agent) = who else {
            bail!("项目只能默认交给一个 Agent，不能是数字员工或团队：要交给他们，每次开始前再选");
        };
        self.person(&One::Agent(agent.clone()))?;
        Ok(JustAgent { agent: agent.clone() })
    }

    /// Save a project, new or changed. One cloned is saved when its clone is done
    /// (`clone_project`).
    pub fn save_project(&self, input: &ProjectInput) -> Result<Project> {
        if matches!(input.from, Some(ProjectFrom::Git { .. })) {
            bail!("克隆的项目克隆完才保存");
        }
        let one_at_a_time = self.placing();
        let project = self.checked_project(input)?;
        // Made last, so that a project refused leaves nothing behind.
        let new_folder = Some(std::path::Path::new(&project.path)).filter(|f| input.from.is_some() && !f.exists());
        if let Some(folder) = new_folder {
            std::fs::create_dir(folder).with_context(|| format!("建不了文件夹 {}", folder.display()))?;
        }
        if let Err(err) = self.k.db.put(&project, now_ms()) {
            if let Some(folder) = new_folder {
                let _ = std::fs::remove_dir(folder);
            }
            return Err(err);
        }
        drop(one_at_a_time);
        self.told_of_project(&project.id);
        Ok(project)
    }

    /// Project `id` was written: tell the app (`Change::Projects`): one made by another client is
    /// otherwise not in its list until it reconnects.
    pub(crate) fn told_of_project(&self, id: &str) {
        self.projects_changed();
        self.k.tell(Happened::ProjectSaved(id));
    }

    /// Tell the app its projects changed.
    pub(crate) fn projects_changed(&self) {
        let _ = self.k.changes.send(janus_kernel::Change::Projects);
    }

    /// The project `input` asks for: everything in it holds, and nothing is written or made yet.
    pub(crate) fn checked_project(&self, input: &ProjectInput) -> Result<Project> {
        let before = match input.id.as_str() {
            "" => None,
            id => {
                check_id(id)?;
                self.find_project(id)?
            }
        };
        let made = before.is_none();
        let mut project = before.unwrap_or_else(|| Project {
            id: if input.id.is_empty() { new_id("w") } else { input.id.clone() },
            about_you: true,
            read_commits: true,
            ..Project::default()
        });
        let folder = match (&input.path, &input.from) {
            (Some(_), Some(_)) => bail!("path 和 from 只能写一个"),
            (None, Some(_)) if !made => bail!("from 只用来新建项目"),
            (Some(path), None) => {
                let path = self.existing_folder(path)?;
                self.free_folder(&path, &project.id)?;
                Some(path)
            }
            (None, Some(ProjectFrom::New { name, into })) => Some(self.folder_to_make(into, name)?),
            (None, Some(ProjectFrom::Git { url, into })) => {
                let url = url.trim();
                janus_base::git::address(url, self.k.cfg.local_remotes, self.k.language())?;
                Some(self.folder_to_make(into, janus_base::git::repo_name(url))?)
            }
            (None, None) if made => bail!("选一个文件夹"),
            (None, None) => None,
        };
        if let Some(folder) = folder {
            project.path = folder.written();
        }
        if let Some(name) = &input.name {
            project.name = name.trim().to_string();
        }
        if project.name.is_empty() {
            project.name = janus_model::chat::project_name(std::path::Path::new(&project.path));
        }
        match &input.who {
            Some(who) => project.who = self.checked_default(who)?,
            None if made => bail!("选一下默认交给哪个 Agent"),
            None => {}
        }
        if let Some(text) = &input.shared_context {
            let text = text.trim();
            let n = text.chars().count();
            // Merged from several teams it may already be over: it can be saved as it is or shorter.
            if n > SHARED_CONTEXT_LIMIT && n > project.shared_context.chars().count() {
                bail!("共享资料最多 {SHARED_CONTEXT_LIMIT} 个字符，现在有 {n} 个，请精简");
            }
            project.shared_context = text.to_string();
        }
        if let Some(on) = input.about_you {
            project.about_you = on;
        }
        if let Some(on) = input.read_commits {
            project.read_commits = on;
        }
        if let Some(keeper) = &input.keeper {
            if let Some(one) = keeper {
                self.person(one)?;
            }
            project.keeper = keeper.clone();
        }
        Ok(project)
    }

    /// Delete a digital employee, unless it always stays (`employee::fixed`), or a preset, a project
    /// or a Loop still has it: the person puts someone else there first.
    pub fn delete_employee(&self, id: &str) -> Result<()> {
        let lang = self.k.language();
        let _one_at_a_time = self.placing();
        if let Some(why) = self.everyone(lang)?.iter().find(|e| e.id == id).and_then(|e| e.stays(lang)) {
            bail!(why);
        }
        if let Some(why) = self.used_by(&One::Employee(id.to_string()))? {
            bail!(why);
        }
        self.remove_employee(id)
    }
}

/// The most a project's shared context may hold: it goes into every session's prompt.
pub const SHARED_CONTEXT_LIMIT: usize = 8000;

/// `shared_context` with `lines` added at the end, one `- ` bullet each.
fn shared_context_with(shared_context: &str, lines: &[String]) -> String {
    let added = lines.iter().map(|l| format!("- {}", l.trim())).collect::<Vec<_>>().join("\n");
    match shared_context.trim() {
        "" => added,
        current => format!("{current}\n{added}"),
    }
}

#[cfg(test)]
mod project_tests {
    use super::*;
    use crate::testkit::library as test_app;
    use serde_json::json;

    /// Suggested lines go at the end of what is there, one bullet each; with nothing there they are all of it.
    #[test]
    fn suggested_lines_are_added_at_the_end_as_bullets() {
        let lines = vec!["用 pnpm".to_string(), " 测试先跑 lint ".to_string()];
        assert_eq!(shared_context_with("  规则一\n", &lines), "规则一\n- 用 pnpm\n- 测试先跑 lint");
        assert_eq!(shared_context_with("", &lines), "- 用 pnpm\n- 测试先跑 lint");
    }

    /// `~` in a folder the person typed is their home as Janus knows it (`host_home`), not the
    /// process's `HOME`.
    #[test]
    fn a_project_folder_with_tilde_is_in_the_persons_home() {
        let dir = janus_base::testkit::scratch::dir("project-tilde");
        let app = test_app(&dir);
        std::fs::create_dir_all(app.k.cfg.host_home.join("proj")).unwrap();
        let err = |path: &str| {
            app.save_project(&janus_base::testkit::input(json!({ "name": "W", "path": path }))).unwrap_err().to_string()
        };
        // The folder is found there; what stops this project is that it has no Agent yet.
        assert!(err("~/proj").contains("默认交给哪个 Agent"), "{}", err("~/proj"));
        let missing = err("~/elsewhere");
        assert!(
            missing.contains(&format!("目录不存在：{}", app.k.cfg.host_home.join("elsewhere").display())),
            "{missing}"
        );
    }

    /// An employee who keeps a project's memory stays until the person has someone else do it; then
    /// it can go. Saving and deleting the project tell the app.
    #[tokio::test]
    async fn an_employee_a_project_has_is_not_deleted() {
        let dir = janus_base::testkit::scratch::dir("project-keeps-employee");
        let app = test_app(&dir);
        crate::testkit::people(&app, &[("dev", false)]);
        // The app hears of a project saved or deleted by any client.
        let mut heard = app.k.changes.subscribe();
        let projects_heard = |heard: &mut tokio::sync::broadcast::Receiver<janus_kernel::Change>| {
            std::iter::from_fn(|| heard.try_recv().ok()).any(|c| matches!(c, janus_kernel::Change::Projects))
        };
        let project = app
            .save_project(&janus_base::testkit::input(json!({
                "name": "W", "path": dir.written(), "who": { "agent": "codex-1" }, "keeper": { "employee": "dev" }
            })))
            .unwrap();
        assert!(projects_heard(&mut heard), "a saved project reaches the app");
        let err = app.delete_employee("dev").unwrap_err().to_string();
        assert!(err.contains("项目「W」还在用它"), "{err}");
        assert!(app.employee("dev").is_ok(), "the employee is still there");
        app.begin_deletion(&project.id).unwrap();
        assert!(projects_heard(&mut heard), "a deleted project reaches the app");
        app.delete_employee("dev").unwrap();
        assert!(app.employee("dev").is_err());
    }

    /// A project keeps what an edit leaves out; a folder is one project's; its memory is kept by whom
    /// the person picked, else by the Agent its work goes to.
    #[test]
    fn an_edit_changes_what_it_names_and_a_folder_is_one_projects() {
        let dir = janus_base::testkit::scratch::dir("project-edit");
        let app = test_app(&dir);
        crate::testkit::people(&app, &[("dev", false)]);
        let save = |v| app.save_project(&janus_base::testkit::input(v));
        let made = save(json!({ "path": dir.written(), "who": { "agent": "codex-1" }, "sharedContext": " 用 pnpm " }))
            .unwrap();
        assert_eq!(made.name, dir.file_name().unwrap().to_string_lossy(), "named after its folder");
        assert!(made.about_you && made.read_commits && made.shared_context == "用 pnpm");
        assert_eq!(made.kept_by(), One::Agent("codex-1".into()));
        let edited = save(json!({ "id": made.id, "name": "官网", "readCommits": false })).unwrap();
        assert_eq!((edited.name.as_str(), &edited.path, &edited.who), ("官网", &made.path, &made.who));
        assert!(!edited.read_commits && edited.shared_context == "用 pnpm");
        let kept = save(json!({ "id": made.id, "keeper": { "employee": "dev" } })).unwrap();
        assert_eq!(kept.kept_by(), One::Employee("dev".into()));
        let renamed = save(json!({ "id": made.id, "name": "官网" })).unwrap();
        assert_eq!(renamed.keeper, kept.keeper, "left out, it stays");
        assert!(save(json!({ "id": made.id, "keeper": { "employee": "nobody" } })).is_err());
        let back = save(json!({ "id": made.id, "keeper": null })).unwrap();
        assert_eq!((&back.keeper, back.kept_by()), (&None, One::Agent("codex-1".into())), "the default");
        let err = save(json!({ "name": "again", "path": dir.written(), "who": { "agent": "codex-1" } }));
        assert!(err.unwrap_err().to_string().contains("已经是项目「官网」"));
        let long = "字".repeat(SHARED_CONTEXT_LIMIT + 1);
        assert!(save(json!({ "id": made.id, "sharedContext": long })).is_err());
    }

    /// A project's work goes to an Agent by default and to nobody else: a digital employee, a preset
    /// and a team put together are refused with why, for a new project, one there is and one to be
    /// cloned, and so is an Agent there is not. Nothing is made or changed.
    #[tokio::test]
    async fn only_an_agent_is_a_projects_default() {
        let dir = janus_base::testkit::scratch::dir("project-default-agent");
        let app = test_app(&dir);
        crate::testkit::people(&app, &[("pm", true), ("dev", false)]);
        let input = |v| janus_base::testkit::input::<ProjectInput>(v);
        let seats = json!([{ "employee": "pm" }, { "employee": "dev" }]);
        let preset = json!({ "name": "队", "lead": { "employee": "pm" }, "seats": seats });
        let preset = app.save_preset(&janus_base::testkit::input(preset)).unwrap();
        let made = app.save_project(&input(json!({ "path": dir.written(), "who": { "agent": "codex-1" } }))).unwrap();
        let new = json!({ "new": { "name": "x", "into": dir.written() } });
        let git = json!({ "git": { "url": "https://h/x.git", "into": dir.written() } });
        for (who, why) in [
            (json!({ "employee": "dev" }), "不能是数字员工或团队"),
            (json!({ "preset": preset.id }), "不能是数字员工或团队"),
            (json!({ "team": { "lead": { "employee": "pm" }, "seats": seats } }), "不能是数字员工或团队"),
            (json!({ "agent": "gone" }), "gone"),
        ] {
            for (said, did) in [
                ("changed", app.save_project(&input(json!({ "id": made.id, "who": who }))).map(drop)),
                ("new", app.save_project(&input(json!({ "from": new, "who": who }))).map(drop)),
                ("cloned", app.clone_project(&input(json!({ "from": git, "who": who })), Lang::Zh).map(drop)),
            ] {
                let err = did.unwrap_err().to_string();
                assert!(err.contains(why), "{said} {who}: {err}");
            }
        }
        assert_eq!(app.projects().unwrap().len(), 1);
        assert_eq!(app.project(&made.id).unwrap().who, JustAgent { agent: "codex-1".into() });
        assert!(app.clone_rows(Lang::Zh).unwrap().is_empty() && !dir.join("x").exists());
    }

    /// A new project can have a new empty folder. A name that is no folder's, a folder with files in
    /// it, another project's, or anything else wrong with the project is refused with nothing made
    /// and nothing touched.
    #[test]
    fn a_project_can_be_made_with_a_new_folder() {
        let dir = janus_base::testkit::scratch::dir("project-new-folder");
        let app = test_app(&dir);
        crate::testkit::people(&app, &[("dev", false)]);
        let code = app.k.cfg.host_home.join("code");
        std::fs::create_dir_all(&code).unwrap();
        let code = code.real_path().unwrap();
        let who = json!({ "agent": "codex-1" });
        let save = |v| app.save_project(&janus_base::testkit::input(v));
        let new = |name: &str| save(json!({ "from": { "new": { "name": name, "into": "~/code" } }, "who": who }));
        let err = |made: Result<Project>| made.unwrap_err().to_string();

        let made = new(" 博客 ").unwrap();
        assert_eq!((made.name.as_str(), PathBuf::from(&made.path)), ("博客", code.join("博客")));
        assert_eq!(std::fs::read_dir(&made.path).unwrap().count(), 0, "empty, not a Git repository");
        assert!(err(new("博客")).contains("已经是项目「博客」"));
        std::fs::create_dir(code.join("empty")).unwrap();
        assert!(new("empty").is_ok(), "an empty folder will do");

        std::fs::create_dir(code.join("full")).unwrap();
        std::fs::write(code.join("full/a.txt"), "a").unwrap();
        assert!(err(new("full")).contains("已经有文件了"));
        std::fs::write(code.join("file"), "a").unwrap();
        assert!(err(new("file")).contains("已经有了"));
        for name in ["", " ", ".", "..", "a/b", "../up", "a\nb"] {
            assert!(err(new(name)).contains("起个名字"), "{name:?}");
        }
        let nowhere = json!({ "from": { "new": { "name": "x", "into": "~/nowhere" } }, "who": who });
        assert!(err(save(nowhere)).contains("目录不存在"));
        let nobody = json!({ "from": { "new": { "name": "x", "into": "~/code" } }, "who": { "agent": "nobody" } });
        assert!(save(nobody).is_err() && !code.join("x").exists(), "refused, it leaves no folder");
        let both = json!({ "path": "~/code", "from": { "new": { "name": "x", "into": "~/code" } }, "who": who });
        assert!(err(save(both)).contains("只能写一个"));
        let again = json!({ "id": made.id, "from": { "new": { "name": "x", "into": "~/code" } } });
        assert!(err(save(again)).contains("只用来新建"));
        assert_eq!(std::fs::read_to_string(code.join("full/a.txt")).unwrap(), "a");
        let unknown = json!({ "from": { "new": { "name": "x", "into": "~/code", "git": true } } });
        assert!(serde_json::from_value::<ProjectInput>(unknown).is_err());
    }
}

/// The project's shared context as a section of a prompt; nothing when the project has none.
/// `wins` names what takes precedence when the two disagree.
pub fn shared_context_section(shared_context: &str, wins: Wins, lang: Lang) -> String {
    let shared_context = shared_context.trim();
    if shared_context.is_empty() {
        return String::new();
    }
    let head = match (wins, lang) {
        (Wins::Goal, Lang::Zh) => {
            "项目共享资料（用户维护，所有协作者都能看到；已有的事实直接用，不再调研或问用户；和本次目标冲突时以目标为准）："
        }
        (Wins::Goal, Lang::En) => {
            "Shared project context (kept by the user and given to every collaborator; use the facts in it without researching or asking again; the current goal wins where they conflict):"
        }
        (Wins::Subtask, Lang::Zh) => "项目共享资料（用户维护；和子任务描述冲突时以描述为准）：",
        (Wins::Subtask, Lang::En) => {
            "Shared project context (kept by the user; your subtask's description wins where they conflict):"
        }
        (Wins::Loop, Lang::Zh) => "项目共享资料（用户维护；和值班的提示冲突时以提示为准）：",
        (Wins::Chat, Lang::Zh) => "项目共享资料（用户维护；和用户在对话里说的冲突时以用户说的为准）：",
        (Wins::Chat, Lang::En) => {
            "Shared project context (kept by the user; what they say in this chat wins where they conflict):"
        }
        (Wins::Loop, Lang::En) => {
            "Shared project context (kept by the user; this Loop's prompt wins where they conflict):"
        }
    };
    format!("\n\n{head}\n{shared_context}")
}

/// What takes precedence over the shared context where they disagree.
#[derive(Clone, Copy)]
pub enum Wins {
    /// The lead's goal.
    Goal,
    /// A collaborator's subtask description.
    Subtask,
    /// A Loop's prompt.
    Loop,
    /// What the person says in a chat.
    Chat,
}
