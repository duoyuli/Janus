//! Teams: a folder with its shared context and team, and the run team built from one. What a team
//! does lives under it: its goal runs (`run`), its Loops (`loops`) and what it remembers (`memory`).

pub(crate) mod loops;
pub(crate) mod memory;
pub(crate) mod run;

use crate::app::App;
use crate::employee::Employee;
use crate::engine::session::Member;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_base::util::check_id;
use janus_base::util::expand_home;
use janus_base::util::new_id;
use janus_base::util::now_ms;
use janus_kernel::told::Happened;
use janus_model::record::Actor;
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
    /// Whether its sessions get 「关于你」 (`App::about_you`), unless the person turned it off for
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

/// An employee in a team, and how many instances of it a run gets (the lead has one).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct TeamMember {
    pub employee: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clones: Option<i64>,
}

impl TeamMember {
    fn clones(&self) -> i64 {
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

impl App {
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
    pub(crate) fn team_at(&self, dir: &std::path::Path) -> Option<Team> {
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
            let clones = if employee.id == lead { 1 } else { m.clones() };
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

    /// Snapshot the environment into the run's members. The lead keeps the fixed member id "lead";
    /// a collaborator employee with `clones > 1` expands into multiple independent members that all
    /// record the same `employee`. A member's id is never a word the log uses for someone else
    /// (`Actor::RESERVED`): an employee whose id is one (named User, say) is `<id>-employee`.
    // @project-doc docs/domains/20261031-agents_and_employees.md#member_snapshot
    pub fn members_for(&self, team: &Team) -> Result<(PathBuf, Vec<Member>)> {
        let member_id = |employee: &str| {
            if Actor::RESERVED.contains(&employee) { format!("{employee}-employee") } else { employee.to_string() }
        };
        let mut reserved: std::collections::HashSet<String> = Actor::RESERVED.iter().map(|w| w.to_string()).collect();
        for m in &team.members {
            if m.employee != team.lead && m.clones() <= 1 {
                reserved.insert(member_id(&m.employee));
            }
        }
        let mut members = vec![];
        // The library as it is now, pinned for every member: every item is for every digital
        // employee. Values are read when a session opens.
        // @project-doc docs/domains/20261116-resource_library.md#delivery
        let library = self.items()?;
        for m in &team.members {
            let employee =
                self.k.db.get::<Employee>(&m.employee)?.ok_or_else(|| anyhow!("数字员工 {} 已被删除", m.employee))?;
            let lead = m.employee == team.lead;
            if lead && !employee.lead {
                bail!("数字员工「{}」没有开启「可以担任负责人」，请在团队设置里换一个负责人", employee.name);
            }
            if lead {
                self.check_lead_runtime(&employee.name, &employee.agent)?;
            }
            let base = self.employee_member(&employee, &library, lead)?;
            let clones = if lead { 1 } else { m.clones() as usize };
            let base_id = member_id(&employee.id);
            for k in 1..=clones {
                let (id, name) = if lead {
                    (Actor::Lead.to_string(), base.name.clone())
                } else if clones == 1 {
                    (base_id.clone(), base.name.clone())
                } else {
                    let mut candidate = format!("{base_id}-{k}");
                    let mut n = 2usize;
                    while !reserved.insert(candidate.clone()) {
                        candidate = format!("{base_id}-{k}-{n}");
                        n += 1;
                    }
                    (candidate, format!("{} #{k}", base.name))
                };
                members.push(Member { id, name, ..base.clone() });
            }
        }
        if !members.iter().any(|m| m.lead) {
            bail!("团队没有负责人");
        }
        Ok((PathBuf::from(&team.path), members))
    }
}

pub const MAX_CLONES: i64 = 8;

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
    use crate::app::test_app;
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

    /// The runtime alone is not enough: the employee must also allow being the lead.
    #[test]
    fn only_a_employee_that_may_lead_can_be_the_team_lead() {
        let dir = janus_base::testkit::scratch::dir("team-lead");
        let app = test_app(&dir);
        // An agent written directly: copying the user's own agent config is not the subject.
        app.k
            .db
            .put_config(
                ConfigKind::Agent,
                "codex-1",
                &test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        let c = json!({ "id": "codex-1" });
        let can = app
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "can-lead", "name": "负责人", "agent": c["id"], "lead": true }),
            ))
            .unwrap();
        let cannot = app
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "cannot-lead", "name": "成员", "agent": c["id"], "lead": false }),
            ))
            .unwrap();
        let members = json!([{ "employee": can.id }, { "employee": cannot.id }]);
        let saved = app
            .save_team(&janus_base::testkit::input(
                json!({ "name": "W", "path": dir.to_string_lossy(), "members": members, "lead": can.id }),
            ))
            .unwrap();
        assert_eq!(saved.lead, can.id);
        let err = app
            .save_team(&janus_base::testkit::input(
                json!({ "name": "W2", "path": dir.to_string_lossy(), "members": members, "lead": cannot.id }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("没有开启「可以担任负责人」"), "{err}");
        // A team whose lead employee loses the flag cannot start a run either.
        app.save_employee(&janus_base::testkit::input(
            json!({ "id": "can-lead", "name": "负责人", "agent": c["id"], "lead": false }),
        ))
        .unwrap();
        let err = app.members_for(&saved).unwrap_err().to_string();
        assert!(err.contains("没有开启「可以担任负责人」"), "{err}");

        // An Agent without /goal (Pi) never leads: the editor refuses the switch, and an employee
        // recorded with it anyway (written straight to the database) leads neither a team
        // nor a run.
        let pi = test_agent("pi-1", "pi", json!({ "name": "Pi", "options": { "controls": [] } }));
        app.k.db.put_config(ConfigKind::Agent, "pi-1", &pi, now_ms()).unwrap();
        let err = app
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "pi-lead", "name": "派", "agent": "pi-1", "lead": true }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let member = app
            .save_employee(&janus_base::testkit::input(
                json!({ "id": "pi-lead", "name": "派", "agent": "pi-1", "lead": false }),
            ))
            .unwrap();
        app.k.db.put(&crate::employee::Employee { lead: true, ..member }, now_ms()).unwrap();
        let members = json!([{ "employee": "pi-lead" }, { "employee": cannot.id }]);
        let err = app
            .save_team(&janus_base::testkit::input(
                json!({ "name": "W3", "path": dir.to_string_lossy(), "members": members, "lead": "pi-lead" }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let team = Team {
            lead: "pi-lead".into(),
            members: vec![
                TeamMember { employee: "pi-lead".into(), clones: None },
                TeamMember { employee: cannot.id.clone(), clones: None },
            ],
            ..saved
        };
        let err = app.members_for(&team).unwrap_err().to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collaborator_clones_expand_with_shared_employee_and_avoid_id_collisions() {
        let dir = janus_base::testkit::scratch::dir("team-clones");
        let app = test_app(&dir);
        app.k
            .db
            .put_config(
                ConfigKind::Agent,
                "codex-1",
                &test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        app.save_employee(&janus_base::testkit::input(
            json!({ "id": "lead-r", "name": "PMO", "agent": "codex-1", "lead": true }),
        ))
        .unwrap();
        app.save_employee(&janus_base::testkit::input(json!({ "id": "dev", "name": "研发", "agent": "codex-1" })))
            .unwrap();
        app.save_employee(&janus_base::testkit::input(json!({ "id": "dev-1", "name": "专员", "agent": "codex-1" })))
            .unwrap();
        let team = app
            .save_team(&janus_base::testkit::input(json!({
                "name": "W", "path": dir.to_string_lossy(), "lead": "lead-r",
                "members": [{ "employee": "lead-r", "clones": 4 }, { "employee": "dev", "clones": 3 }, { "employee": "dev-1" }]
            })))
            .unwrap();
        assert!(team.members[0].clones.is_none(), "lead never stores >1 clones");
        assert_eq!(team.members[1].clones, Some(3));
        let (_, members) = app.members_for(&team).unwrap();
        let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["lead", "dev-1-2", "dev-2", "dev-3", "dev-1"]);
        let devs: Vec<&Member> = members.iter().filter(|m| m.employee == "dev").collect();
        assert_eq!(devs.len(), 3);
        assert_eq!(devs[0].name, "研发 #1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A digital employee whose id is a word the log uses for someone else (saved as `user`, or
    /// `janus`) is a member under another id: what it does is never read as the person's or
    /// Janus's.
    #[test]
    fn a_member_never_takes_a_word_the_log_uses_for_someone_else() {
        let dir = janus_base::testkit::scratch::dir("team-reserved");
        let app = test_app(&dir);
        app.k
            .db
            .put_config(
                ConfigKind::Agent,
                "codex-1",
                &test_agent("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        for (id, lead) in [("lead", true), ("user", false), ("janus", false), ("steward", false)] {
            app.save_employee(&janus_base::testkit::input(
                json!({ "id": id, "name": id, "agent": "codex-1", "lead": lead }),
            ))
            .unwrap();
        }
        let team = app
            .save_team(&janus_base::testkit::input(json!({
                "name": "W", "path": dir.to_string_lossy(), "lead": "lead",
                "members": [{ "employee": "lead" }, { "employee": "user" }, { "employee": "janus", "clones": 2 }, { "employee": "steward" }]
            })))
            .unwrap();
        let (_, members) = app.members_for(&team).unwrap();
        let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["lead", "user-employee", "janus-employee-1", "janus-employee-2", "steward-employee"]);
        assert!(ids.iter().skip(1).all(|id| matches!(Actor::of(id), Actor::Member(_))));

        // A new digital employee from a name that is one of those words gets another id.
        let made = app
            .new_employees(
                [janus_model::employee::file::EmployeeFile {
                    name: "User".into(),
                    prompt: "你是用户研究员。".into(),
                    ..Default::default()
                }],
                "",
            )
            .unwrap();
        assert_eq!(made[0].id, "user-2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
