//! Workspaces: a folder with its shared context and team, and the run team built from one.

use super::*;
use crate::db::Setting;
use serde::{Deserialize, Serialize};

/// A workspace, as stored (`configs` kind `workspace`): a folder, the shared context every
/// session of it reads, and its team.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// The folder, resolved.
    pub path: String,
    /// The employee that leads its runs; one of `members`.
    pub lead: String,
    pub members: Vec<WorkspaceMember>,
    /// The shared context (`shared_context_section`).
    pub shared_context: String,
}

impl Setting for Workspace {
    const KIND: ConfigKind = ConfigKind::Workspace;
    fn id(&self) -> &str {
        &self.id
    }
}

/// An employee in a workspace's team, and how many instances of it a run gets (the lead has one).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct WorkspaceMember {
    pub employee: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clones: Option<i64>,
}

impl WorkspaceMember {
    fn clones(&self) -> i64 {
        self.clones.unwrap_or(1).clamp(1, MAX_CLONES)
    }
}

/// A workspace as the editor sends it (`POST /api/setup/workspaces`).
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkspaceInput {
    pub id: String,
    pub name: String,
    pub path: String,
    pub lead: String,
    pub members: Vec<WorkspaceMember>,
    pub shared_context: String,
}

impl App {
    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        self.db.list::<Workspace>()
    }

    pub fn workspace(&self, id: &str) -> Result<Workspace> {
        self.find_workspace(id)?.ok_or_else(|| anyhow!("工作区 {id} 不存在"))
    }

    /// Workspace `id`, or `None` when it was deleted: for work that goes on without it, so that a
    /// failed read is not taken for a deleted workspace.
    pub fn find_workspace(&self, id: &str) -> Result<Option<Workspace>> {
        self.db.get::<Workspace>(id)
    }

    /// Workspace `id`'s shared context with `lines` added at the end, one bullet each: what the
    /// editor opens with, unsaved, when the person takes up a lead's suggestions or a note.
    // @project-doc docs/interfaces/20261031-http_api.md#setup
    pub fn shared_context_draft(&self, id: &str, lines: &[String]) -> Result<String> {
        Ok(shared_context_with(&self.workspace(id)?.shared_context, lines))
    }

    /// The folder the person typed or picked (a workspace's, a chat's project), as the real path
    /// of a directory that is there: `~` is their home as Janus knows it (`host_home`).
    pub fn existing_folder(&self, typed: &str) -> Result<PathBuf> {
        let path = expand_home(typed.trim(), &self.cfg.host_home);
        if !path.is_dir() {
            bail!("目录不存在：{}", path.display());
        }
        Ok(path.canonicalize()?)
    }

    // @project-doc docs/domains/20261031-agents_and_employees.md#workspaces
    pub fn save_workspace(&self, input: &WorkspaceInput) -> Result<Workspace> {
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
            members.push(WorkspaceMember { employee: employee.id, clones: (clones > 1).then_some(clones) });
        }
        if !members.iter().any(|m| m.employee == lead) {
            bail!("请从成员中选择一个负责人");
        }
        let lead_employee = self.db.get::<Employee>(lead)?.unwrap_or_default();
        if !lead_employee.lead {
            bail!("数字员工「{}」没有开启「可以担任负责人」", lead_employee.name);
        }
        let bound = self.connection(&lead_employee.connection).is_ok();
        if !bound {
            bail!("负责人「{}」还没有绑定 Agent", lead_employee.name);
        }
        self.check_lead_runtime(&lead_employee.name, &lead_employee.connection)?;
        if members.len() < 2 {
            bail!("除了负责人，至少还需要一名成员");
        }
        let name = match input.name.trim() {
            "" => path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "workspace".into()),
            n => n.to_string(),
        };
        let shared_context = input.shared_context.trim();
        if shared_context.chars().count() > SHARED_CONTEXT_LIMIT {
            bail!("共享资料最多 {SHARED_CONTEXT_LIMIT} 个字符，现在有 {} 个，请精简", shared_context.chars().count());
        }
        let ws = Workspace {
            id,
            name,
            path: path.to_string_lossy().into(),
            lead: lead.to_string(),
            members,
            shared_context: shared_context.to_string(),
        };
        self.db.put(&ws, now_ms())?;
        Ok(ws)
    }

    /// Delete a workspace with its Loops and its team memory. Its runs stay, with the name and
    /// folder they recorded, and so do its consolidations; the runs its Loops dispatched are the
    /// person's work. A Loop made meanwhile is caught by the second pass, or deletes itself when it
    /// finds its workspace gone (`create_loop`).
    pub async fn delete_workspace(self: &Arc<Self>, id: &str) -> Result<()> {
        self.delete_loops_of(id).await?;
        self.db.delete_config(ConfigKind::Workspace, id)?;
        self.db.delete_workspace_memories(id)?;
        self.delete_loops_of(id).await
    }

    /// Snapshot the environment into the run's team. The lead keeps the fixed member id "lead";
    /// a collaborator employee with `clones > 1` expands into multiple independent members that all
    /// record the same `employee_id`.
    // @project-doc docs/domains/20261031-agents_and_employees.md#member_snapshot
    pub fn members_for(&self, ws: &Workspace) -> Result<(PathBuf, Vec<Member>)> {
        let mut reserved: std::collections::HashSet<String> = ["lead".to_string()].into_iter().collect();
        for m in &ws.members {
            if m.employee != ws.lead && m.clones() <= 1 {
                reserved.insert(if m.employee == "lead" { "lead-employee".into() } else { m.employee.clone() });
            }
        }
        let mut members = vec![];
        // The library as it is now, pinned for every member: every item is for every digital
        // employee. Values are read when a session opens.
        // @project-doc docs/domains/20261116-resource_library.md#delivery
        let library = self.items()?;
        for m in &ws.members {
            let employee =
                self.db.get::<Employee>(&m.employee)?.ok_or_else(|| anyhow!("数字员工 {} 已被删除", m.employee))?;
            let lead = m.employee == ws.lead;
            if lead && !employee.lead {
                bail!("数字员工「{}」没有开启「可以担任负责人」，请在工作区里换一个负责人", employee.name);
            }
            if lead {
                self.check_lead_runtime(&employee.name, &employee.connection)?;
            }
            let base = self.employee_member(&employee, &library, lead)?;
            let clones = if lead { 1 } else { m.clones() as usize };
            let base_id = if employee.id == "lead" { "lead-employee" } else { employee.id.as_str() };
            for k in 1..=clones {
                let (id, name) = if lead {
                    ("lead".to_string(), base.name.clone())
                } else if clones == 1 {
                    (base_id.to_string(), base.name.clone())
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
            bail!("工作区没有负责人");
        }
        Ok((PathBuf::from(&ws.path), members))
    }
}

impl App {
    /// An employee as a run member: its agent, model, controls, standing instructions and the library
    /// pinned for the run. The id is the lead's fixed `lead` when `lead` is set, otherwise the
    /// employee's id; a workspace team renames the instances of an employee with several clones.
    // @project-doc docs/domains/20261031-agents_and_employees.md#member_snapshot
    pub fn employee_member(&self, employee: &Employee, library: &[crate::library::Item], lead: bool) -> Result<Member> {
        let conn_id = employee.connection.as_str();
        if conn_id.is_empty() {
            bail!("数字员工「{}」还没有绑定 Agent 连接", employee.name);
        }
        let conn = self.connection(conn_id)?;
        let session = member_session(&employee.session, &conn);
        let permission = session_label(&session, conn.controls());
        Ok(Member {
            id: if lead { "lead".into() } else { employee.id.clone() },
            name: employee.name.clone(),
            desc: employee.desc.clone(),
            connection: conn_id.into(),
            lead,
            color: employee.color.clone(),
            init: employee.init.clone(),
            model: employee.model.clone(),
            effort: employee.effort.clone(),
            session,
            permission,
            runtime: conn.base,
            prompt: conn.prompt.clone(),
            employee_prompt: employee.prompt.clone(),
            resources: library.to_vec(),
            employee_id: employee.id.clone(),
            connection_name: conn.name,
            hires: employee.hires,
        })
    }
}

pub const MAX_CLONES: i64 = 8;

/// The most a workspace's shared context may hold: it goes into every session's prompt.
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
mod workspace_tests {
    use super::*;
    use crate::orchestrator::test_app;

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
    fn a_workspace_folder_with_tilde_is_in_the_persons_home() {
        let dir = crate::scratch::dir("workspace-tilde");
        let app = test_app(&dir);
        std::fs::create_dir_all(app.cfg.host_home.join("proj")).unwrap();
        let err = |path: &str| {
            app.save_workspace(&crate::agents::input(json!({ "name": "W", "path": path }))).unwrap_err().to_string()
        };
        // The folder is found there; what stops this workspace is that it has no lead yet.
        assert!(err("~/proj").contains("负责人"), "{}", err("~/proj"));
        let missing = err("~/elsewhere");
        assert!(
            missing.contains(&format!("目录不存在：{}", app.cfg.host_home.join("elsewhere").display())),
            "{missing}"
        );
    }

    /// The runtime alone is not enough: the employee must also allow being the lead.
    #[test]
    fn only_a_employee_that_may_lead_can_be_the_workspace_lead() {
        let dir = crate::scratch::dir("workspace-lead");
        let app = test_app(&dir);
        // A connection written directly: copying the user's own agent config is not the subject.
        app.db
            .put_config(
                ConfigKind::Connection,
                "codex-1",
                &test_connection("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        let c = json!({ "id": "codex-1" });
        let can = app
            .save_employee(&crate::agents::input(
                json!({ "id": "can-lead", "name": "负责人", "connection": c["id"], "lead": true }),
            ))
            .unwrap();
        let cannot = app
            .save_employee(&crate::agents::input(
                json!({ "id": "cannot-lead", "name": "成员", "connection": c["id"], "lead": false }),
            ))
            .unwrap();
        let members = json!([{ "employee": can.id }, { "employee": cannot.id }]);
        let saved = app
            .save_workspace(&crate::agents::input(
                json!({ "name": "W", "path": dir.to_string_lossy(), "members": members, "lead": can.id }),
            ))
            .unwrap();
        assert_eq!(saved.lead, can.id);
        let err = app
            .save_workspace(&crate::agents::input(
                json!({ "name": "W2", "path": dir.to_string_lossy(), "members": members, "lead": cannot.id }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("没有开启「可以担任负责人」"), "{err}");
        // A workspace whose lead employee loses the flag cannot start a run either.
        app.save_employee(&crate::agents::input(
            json!({ "id": "can-lead", "name": "负责人", "connection": c["id"], "lead": false }),
        ))
        .unwrap();
        let err = app.members_for(&saved).unwrap_err().to_string();
        assert!(err.contains("没有开启「可以担任负责人」"), "{err}");

        // An Agent without /goal (Pi) never leads: the editor refuses the switch, and an employee
        // recorded with it anyway (written straight to the database) leads neither a workspace
        // nor a run.
        let pi = test_connection("pi-1", "pi", json!({ "name": "Pi", "options": { "controls": [] } }));
        app.db.put_config(ConfigKind::Connection, "pi-1", &pi, now_ms()).unwrap();
        let err = app
            .save_employee(&crate::agents::input(
                json!({ "id": "pi-lead", "name": "派", "connection": "pi-1", "lead": true }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let member = app
            .save_employee(&crate::agents::input(
                json!({ "id": "pi-lead", "name": "派", "connection": "pi-1", "lead": false }),
            ))
            .unwrap();
        app.db.put(&crate::agents::Employee { lead: true, ..member }, now_ms()).unwrap();
        let members = json!([{ "employee": "pi-lead" }, { "employee": cannot.id }]);
        let err = app
            .save_workspace(&crate::agents::input(
                json!({ "name": "W3", "path": dir.to_string_lossy(), "members": members, "lead": "pi-lead" }),
            ))
            .unwrap_err()
            .to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let ws = Workspace {
            lead: "pi-lead".into(),
            members: vec![
                WorkspaceMember { employee: "pi-lead".into(), clones: None },
                WorkspaceMember { employee: cannot.id.clone(), clones: None },
            ],
            ..saved
        };
        let err = app.members_for(&ws).unwrap_err().to_string();
        assert!(err.contains("不支持 /goal"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collaborator_clones_expand_with_shared_employee_id_and_avoid_id_collisions() {
        let dir = crate::scratch::dir("workspace-clones");
        let app = test_app(&dir);
        app.db
            .put_config(
                ConfigKind::Connection,
                "codex-1",
                &test_connection("codex-1", "codex", json!({ "name": "Codex", "options": { "controls": [] } })),
                now_ms(),
            )
            .unwrap();
        app.save_employee(&crate::agents::input(
            json!({ "id": "lead-r", "name": "PMO", "connection": "codex-1", "lead": true }),
        ))
        .unwrap();
        app.save_employee(&crate::agents::input(json!({ "id": "dev", "name": "研发", "connection": "codex-1" })))
            .unwrap();
        app.save_employee(&crate::agents::input(json!({ "id": "dev-1", "name": "专员", "connection": "codex-1" })))
            .unwrap();
        let ws = app
            .save_workspace(&crate::agents::input(json!({
                "name": "W", "path": dir.to_string_lossy(), "lead": "lead-r",
                "members": [{ "employee": "lead-r", "clones": 4 }, { "employee": "dev", "clones": 3 }, { "employee": "dev-1" }]
            })))
            .unwrap();
        assert!(ws.members[0].clones.is_none(), "lead never stores >1 clones");
        assert_eq!(ws.members[1].clones, Some(3));
        let (_, members) = app.members_for(&ws).unwrap();
        let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["lead", "dev-1-2", "dev-2", "dev-3", "dev-1"]);
        let devs: Vec<&Member> = members.iter().filter(|m| m.employee_id == "dev").collect();
        assert_eq!(devs.len(), 3);
        assert_eq!(devs[0].name, "研发 #1");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
