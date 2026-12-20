//! Teams: a folder with its shared context and its members. What a team does is above it (goal
//! runs in `janus-runs`, the Loops and the team memory in `janus-solos`), and so is the run team built from one
//! (`members_for`, at the session layer).

use crate::Library;
use crate::employee::Employee;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::util::check_id;
use janus_base::util::expand_home;
use janus_base::util::new_id;
use janus_base::util::now_ms;
use janus_kernel::told::Happened;
use janus_store::ConfigKind;
use janus_store::Setting;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A team, as stored (`configs` kind `team`): a folder, the shared context every
/// session of it reads, its lead and its members.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub id: String,
    pub name: String,
    /// The folder, resolved.
    pub path: String,
    /// The employee that leads its runs; one of `members`.
    pub lead: String,
    pub members: Vec<TeamMember>,
    /// The shared context (`shared_context_section`).
    pub shared_context: String,
    /// Whether its sessions get 「关于你」 (`Sessions::about_you`), unless the person turned it off for
    /// every session.
    pub about_you: bool,
    /// Whether its consolidations read the commits of its folder's git repository
    /// (`memory::commits`); a git team with no memories yet starts its first one from them.
    pub read_commits: bool,
}

impl Setting for Team {
    const KIND: ConfigKind = ConfigKind::Team;
    fn id(&self) -> &str {
        &self.id
    }
}

/// An employee in a team, and how many instances of it a run gets (the lead has `LEAD_CLONES`).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct TeamMember {
    pub employee: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clones: Option<i64>,
}

impl TeamMember {
    pub fn clones(&self) -> i64 {
        self.clones.unwrap_or(1).clamp(1, MAX_CLONES)
    }
}

/// A team as the editor sends it (`POST /api/setup/teams`).
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TeamInput {
    pub id: String,
    pub name: String,
    pub path: String,
    pub lead: String,
    pub members: Vec<TeamMember>,
    pub shared_context: String,
    /// Whether its sessions get 「关于你」; none keeps what the team had (on for a new one).
    pub about_you: Option<bool>,
    /// Whether its consolidations read the repository's commits; none keeps what the team had (on
    /// for a new one).
    pub read_commits: Option<bool>,
}

impl Library {
    pub fn teams(&self) -> Result<Vec<Team>> {
        self.k.db.list::<Team>()
    }

    pub fn team(&self, id: &str) -> Result<Team> {
        self.find_team(id)?.ok_or_else(|| anyhow!("团队 {id} 不存在"))
    }

    /// Team `id`, or `None` when it was deleted: for work that goes on without it, so that a
    /// failed read is not taken for a deleted team.
    pub fn find_team(&self, id: &str) -> Result<Option<Team>> {
        self.k.db.get::<Team>(id)
    }

    /// The team whose folder is `dir`, a real path: a chat working there may search its memory.
    // @project-doc docs/domains/20261123-team_memory.md#memory_read
    pub fn team_at(&self, dir: &std::path::Path) -> Option<Team> {
        janus_base::config::logged(self.teams(), "reading the teams")?
            .into_iter()
            .find(|t| std::path::Path::new(&t.path) == dir)
    }

    /// Team `id`'s shared context with `lines` added at the end, one bullet each: what the
    /// editor opens with, unsaved, when the person takes up a lead's suggestions or a note.
    // @project-doc docs/interfaces/20261031-http_api.md#setup
    pub fn shared_context_draft(&self, id: &str, lines: &[String]) -> Result<String> {
        Ok(shared_context_with(&self.team(id)?.shared_context, lines))
    }

    /// The folder the person typed or picked (a team's, a chat's project), as the real path
    /// of a directory that is there: `~` is their home as Janus knows it (`host_home`).
    pub fn existing_folder(&self, typed: &str) -> Result<PathBuf> {
        let path = expand_home(typed.trim(), &self.k.cfg.host_home);
        if !path.is_dir() {
            bail!("目录不存在：{}", path.display());
        }
        Ok(path.canonicalize()?)
    }

    /// Save a team, new or changed, and tell the app (`Change::Teams`): one made by another client
    /// is otherwise not in its list until it reconnects. A new one is told (`Happened::TeamMade`):
    /// the steward opens it to drafts.
    // @project-doc docs/domains/20261031-agents_and_employees.md#teams
    pub fn save_team(&self, input: &TeamInput) -> Result<Team> {
        let path = self.existing_folder(&input.path)?;
        let id = match input.id.as_str() {
            "" => new_id("w"),
            id => {
                check_id(id)?;
                id.to_string()
            }
        };
        let lead = input.lead.as_str();
        let mut members = vec![];
        for m in &input.members {
            let employee = self.employee(&m.employee)?;
            let clones = if employee.id == lead { LEAD_CLONES } else { m.clones() };
            members.push(TeamMember { employee: employee.id, clones: (clones > 1).then_some(clones) });
        }
        if !members.iter().any(|m| m.employee == lead) {
            bail!("请从成员中选择一个负责人");
        }
        let lead_employee = self.k.db.get::<Employee>(lead)?.unwrap_or_default();
        if !lead_employee.lead {
            bail!("数字员工「{}」没有开启「可以担任负责人」", lead_employee.name);
        }
        let bound = self.agents.agent(&lead_employee.agent).is_ok();
        if !bound {
            bail!("负责人「{}」还没有绑定 Agent", lead_employee.name);
        }
        self.check_lead_runtime(&lead_employee.name, &lead_employee.agent)?;
        if members.len() < 2 {
            bail!("除了负责人，至少还需要一名成员");
        }
        let name = match input.name.trim() {
            "" => path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "team".into()),
            n => n.to_string(),
        };
        let shared_context = input.shared_context.trim();
        if shared_context.chars().count() > SHARED_CONTEXT_LIMIT {
            bail!("共享资料最多 {SHARED_CONTEXT_LIMIT} 个字符，现在有 {} 个，请精简", shared_context.chars().count());
        }
        let mut team = Team {
            id,
            name,
            path: path.to_string_lossy().into(),
            lead: lead.to_string(),
            members,
            shared_context: shared_context.to_string(),
            about_you: true,
            read_commits: true,
        };
        let before = self.k.db.get::<Team>(&team.id)?;
        let made = before.is_none();
        team.about_you = input.about_you.unwrap_or(before.as_ref().is_none_or(|t| t.about_you));
        team.read_commits = input.read_commits.unwrap_or(before.as_ref().is_none_or(|t| t.read_commits));
        self.k.db.put(&team, now_ms())?;
        let _ = self.k.changes.send(janus_kernel::Change::Teams);
        if made {
            self.k.tell(Happened::TeamMade(&team.id));
        }
        self.k.tell(Happened::TeamSaved(&team.id));
        Ok(team)
    }

    /// Delete a digital employee, unless a team has it as a member: the person takes it out of
    /// the team first.
    pub fn delete_employee(&self, id: &str) -> Result<()> {
        if let Some(team) = self.teams()?.into_iter().find(|team| team.members.iter().any(|m| m.employee == id)) {
            bail!("团队「{}」正在使用这名数字员工，请先移除", team.name);
        }
        self.remove_employee(id)
    }

    /// Delete a team; what belongs to it hears so (`Happened::TeamGone`): its Loops and its team
    /// memory go too. Its runs stay, with the name and folder they recorded, and so do its
    /// consolidations; the runs its Loops dispatched are the person's work. A Loop made meanwhile
    /// deletes itself when it finds its team gone (`create_loop`).
    pub fn delete_team(&self, id: &str) -> Result<()> {
        self.k.db.delete_config(ConfigKind::Team, id)?;
        let _ = self.k.changes.send(janus_kernel::Change::Teams);
        self.k.tell(Happened::TeamGone(id));
        Ok(())
    }
}

pub const MAX_CLONES: i64 = 8;

/// The instances of the lead a run gets: one, whatever the team says of it.
pub const LEAD_CLONES: i64 = 1;

/// The most a team's shared context may hold: it goes into every session's prompt.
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
mod team_tests {
    use super::*;
    use crate::testkit::library as test_app;
    use janus_agents::testkit::test_agent;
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
    fn a_team_folder_with_tilde_is_in_the_persons_home() {
        let dir = janus_base::testkit::scratch::dir("team-tilde");
        let app = test_app(&dir);
        std::fs::create_dir_all(app.k.cfg.host_home.join("proj")).unwrap();
        let err = |path: &str| {
            app.save_team(&janus_base::testkit::input(json!({ "name": "W", "path": path }))).unwrap_err().to_string()
        };
        // The folder is found there; what stops this team is that it has no lead yet.
        assert!(err("~/proj").contains("负责人"), "{}", err("~/proj"));
        let missing = err("~/elsewhere");
        assert!(
            missing.contains(&format!("目录不存在：{}", app.k.cfg.host_home.join("elsewhere").display())),
            "{missing}"
        );
    }

    /// A team's member stays until the person takes it out of the team; then it can go. Saving and
    /// deleting the team tell the app.
    #[tokio::test]
    async fn an_employee_a_team_has_is_not_deleted() {
        let dir = janus_base::testkit::scratch::dir("team-keeps-employee");
        let app = test_app(&dir);
        let agent = test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } }));
        app.k.db.put_config(ConfigKind::Agent, "codex-1", &agent, now_ms()).unwrap();
        for (id, lead) in [("lead", true), ("dev", false)] {
            app.save_employee(&janus_base::testkit::input(
                json!({ "id": id, "name": id, "agent": "codex-1", "lead": lead }),
            ))
            .unwrap();
        }
        let members = json!([{ "employee": "lead" }, { "employee": "dev" }]);
        // The app hears of a team saved or deleted by any client.
        let mut heard = app.k.changes.subscribe();
        let teams_heard = |heard: &mut tokio::sync::broadcast::Receiver<janus_kernel::Change>| {
            std::iter::from_fn(|| heard.try_recv().ok()).any(|c| matches!(c, janus_kernel::Change::Teams))
        };
        let team = app
            .save_team(&janus_base::testkit::input(json!({
                "name": "W", "path": dir.to_string_lossy(), "members": members, "lead": "lead"
            })))
            .unwrap();
        assert!(teams_heard(&mut heard), "a saved team reaches the app");
        let err = app.delete_employee("dev").unwrap_err().to_string();
        assert!(err.contains("团队「W」正在使用这名数字员工"), "{err}");
        assert!(app.employee("dev").is_ok(), "the employee is still there");
        app.delete_team(&team.id).unwrap();
        assert!(teams_heard(&mut heard), "a deleted team reaches the app");
        app.delete_employee("dev").unwrap();
        assert!(app.employee("dev").is_err());
    }
}

/// The team's shared context as a section of a prompt; nothing when the team has none.
/// `wins` names what takes precedence when the two disagree.
// @project-doc docs/domains/20261031-agents_and_employees.md#team_shared_context
pub fn shared_context_section(shared_context: &str, wins: Wins, lang: Lang) -> String {
    let shared_context = shared_context.trim();
    if shared_context.is_empty() {
        return String::new();
    }
    let head = match (wins, lang) {
        (Wins::Goal, Lang::Zh) => {
            "团队共享资料（用户维护，所有协作者都能看到；已有的事实直接用，不再调研或问用户；和本次目标冲突时以目标为准）："
        }
        (Wins::Goal, Lang::En) => {
            "Shared team context (kept by the user and given to every collaborator; use the facts in it without researching or asking again; the current goal wins where they conflict):"
        }
        (Wins::Subtask, Lang::Zh) => "团队共享资料（用户维护；和子任务描述冲突时以描述为准）：",
        (Wins::Subtask, Lang::En) => {
            "Shared team context (kept by the user; your subtask's description wins where they conflict):"
        }
        (Wins::Loop, Lang::Zh) => "团队共享资料（用户维护；和值班的提示冲突时以提示为准）：",
        (Wins::Loop, Lang::En) => {
            "Shared team context (kept by the user; this Loop's prompt wins where they conflict):"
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
}
