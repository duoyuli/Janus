//! Chats: a conversation with one digital employee, as a run of its own kind. The employee is the
//! run's one member and holds its main session; there is no board, no goal and no delivery. The
//! conversation works in a scratch directory under Janus home made for it, and everything else
//! (messages, steering, approvals and forms, images, `@` files, controls, usage, reopening after a
//! restart) is the same as in the lead's conversation; only takeover is not: stopping a chat's turn
//! leaves it waiting for the next message.
// @project-doc docs/domains/20261120-chats.md#chat_model

use super::*;
use crate::agents::RoleFile;
use crate::lang::{Lang, tr};

impl App {
    /// Start a chat with a digital employee or an Agent itself (`NewChat`): snapshot it as the
    /// run's one member, work in the person's project folder or a directory made for the chat,
    /// and open its session, which takes the first message as soon as it is open (or waits for
    /// one). An Agent itself is a member with no instructions of its own, given the library the
    /// same way as an employee.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    pub async fn create_chat(self: &Arc<Self>, req: NewChat) -> Result<String> {
        let (with, role) = self.chat_with(&req)?;
        let project = match req.folder.trim() {
            "" => None,
            folder => Some(self.existing_folder(folder)?),
        };
        let member = self.single_member(&role)?;
        let id = crate::util::new_id("r");
        let (dir, cwd) = match project {
            Some(folder) => (ChatDir::Project, folder),
            None => (ChatDir::Own, self.own_workdir(RunKind::Chat, &id)?),
        };
        let place = ChatPlace { with, dir };
        // Titled by its first message, once there is one (`title_chat`).
        let run = self.single_member_run(RunKind::Chat, &id, member, cwd, "", json!({ "chat": place }))?;
        let name = run.team[0].name.clone();
        let mut data = created(&run, &role.id);
        data["chat"] = json!(place);
        if with == ChatWith::Agent {
            data["agent"] = json!({ "id": role.connection, "name": name });
            data.as_object_mut().map(|d| d.remove("role"));
        }
        self.emit(&run, ev(EventKind::RunCreated, "user", format!("和 {name} 开始对话")).data(data));
        self.open_single_member_run(run);
        if !req.text.trim().is_empty() || !req.images.is_empty() {
            let to = SessionTarget { agent: "lead".into(), task: String::new() };
            let action = RunAction::Message { text: req.text, images: req.images, to };
            let first = ActionRequest { command_id: None, expected_sequence: None, action };
            if let Err(refused) = self.request_action(&id, &first).await {
                let why = match refused {
                    Refused::NotFound => "对话不在了".to_string(),
                    Refused::Conflict(why) => why,
                    Refused::Invalid(err) => err.to_string(),
                };
                bail!("对话已开始，第一条消息没有发出：{why}");
            }
        }
        Ok(id)
    }

    /// Who chat `req` is with: the employee or the Agent itself, with the controls picked for
    /// this chat over its own (`with_picks`).
    fn chat_with(&self, req: &NewChat) -> Result<(ChatWith, Role)> {
        let (with, role) = match (req.role.trim(), req.agent.trim()) {
            (role, "") if !role.is_empty() => (ChatWith::Role, self.role(role)?),
            ("", agent) if !agent.is_empty() => (ChatWith::Agent, self.bare_agent(agent)?),
            _ => bail!("选一名数字员工或一个 Agent，只选一个"),
        };
        let options = self.connection(&role.connection).ok().and_then(|c| c.options).unwrap_or_default();
        Ok((with, with_picks(role, &req.controls, &options)))
    }

    /// The session options chat `req` would open with (`POST /api/chats/draft`): its Agent's,
    /// each at the value the chat takes (the pick, else the employee's choice, else the Agent's
    /// default). Null before the Agent's first passing check.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub fn chat_options(&self, req: &NewChat) -> Result<Value> {
        let (_, role) = self.chat_with(req)?;
        let Ok(conn) = self.connection(&role.connection) else { return Ok(Value::Null) };
        let Some(mut options) = conn.options.clone() else { return Ok(Value::Null) };
        for (cat, chosen) in [("model", &role.model), ("effort", &role.effort)] {
            if !chosen.is_empty() && options[cat].is_object() {
                options[cat]["current"] = json!(chosen);
            }
        }
        let session = crate::agents::member_session(&role.session, &conn);
        for c in options["controls"].as_array_mut().into_iter().flatten() {
            if let Some(v) = session.get(c["id"].as_str().unwrap_or_default()) {
                c["current"] = v.clone();
            }
        }
        Ok(options)
    }

    /// An Agent itself, as a chat is with it: a digital employee named after it with no
    /// instructions, model or controls of its own, so it runs on the Agent's defaults.
    fn bare_agent(&self, connection: &str) -> Result<Role> {
        let conn = self.connection(connection)?;
        Ok(Role { name: conn.name, connection: conn.id, session: json!({}), ..Role::default() })
    }

    /// The person opened chat `run_id` in the app. A closed session opens again (`resume_run`),
    /// as a message would open it, so its controls are there before anything is sent; an open one
    /// counts as used just now, last in line to close when too many chats are open (`trim_chats`).
    /// A stopped chat stays as it is. Only a chat opens this way.
    // @project-doc docs/domains/20261120-chats.md#chat_session
    pub(super) async fn open_chat(self: &Arc<Self>, run_id: &str) -> Result<(), Refused> {
        let Some(row) = self.db.run(run_id)? else { return Err(Refused::NotFound) };
        if row.kind != RunKind::Chat {
            return Err(Refused::Invalid(anyhow!("只有对话在打开时连上会话")));
        }
        if let Some(run) = self.run(run_id) {
            let mut st = run.st.lock().unwrap();
            // One closing to free its place opens anew once it has gone (`resume_run`).
            if !st.lead.parked {
                st.lead.idle_since = now_ms();
                return Ok(());
            }
        }
        if row.status == RunStatus::Cancelled {
            return Ok(());
        }
        self.resume_run(run_id).await?;
        Ok(())
    }

    /// The working directory of a run that has its own (a chat, a consolidation), made now: the
    /// path the agent's own tools report, so the files it names resolve against it.
    pub(super) fn own_workdir(&self, kind: RunKind, id: &str) -> Result<PathBuf> {
        let dir = self.cfg.layout.run(kind, id).work;
        std::fs::create_dir_all(&dir).with_context(|| format!("创建目录 {} 失败", dir.display()))?;
        Ok(dir.canonicalize().unwrap_or(dir))
    }

    /// A new single-member run goes live: its session opens and waits for its first message.
    pub(super) fn open_single_member_run(self: &Arc<Self>, run: Arc<Run>) {
        self.runs.lock().unwrap().insert(run.id.clone(), run.clone());
        self.spawn_conversation(run);
    }

    /// A digital employee as the one member of a run's main session (a chat, a Loop's session, a
    /// consolidation),
    /// with the library as it is now, pinned like for a run's team; its agent must be able to run.
    // @project-doc docs/domains/20261116-resource_library.md#delivery
    pub(super) fn single_member(&self, role: &Role) -> Result<Member> {
        let member = self.role_member(role, &self.items()?, true)?;
        self.spec_for(&member.connection)?;
        Ok(member)
    }

    /// Record a run whose only member is `member` (a chat, a Loop's session), working in `cwd`:
    /// its skills bundled, its snapshot (`extra` adds to it) and the run, not yet live.
    pub(super) fn single_member_run(
        &self,
        kind: RunKind,
        id: &str,
        member: Member,
        cwd: PathBuf,
        goal: &str,
        extra: Value,
    ) -> Result<Arc<Run>> {
        let team = vec![member];
        let lang = self.language();
        self.bundle_team(&self.cfg.layout.run(kind, id), &team, lang)?;
        let mut config = json!({ "team": team, "git": false, "baseRef": "", "lang": lang });
        if let (Some(c), Some(more)) = (config.as_object_mut(), extra.as_object()) {
            c.extend(more.clone());
        }
        self.db.insert_run(id, kind, goal, &cwd.to_string_lossy(), &config, now_ms())?;
        Ok(Arc::new(Run::new(RunRecord {
            id: id.to_string(),
            kind,
            goal: goal.to_string(),
            cwd,
            worktree: None,
            team,
            git: false,
            base_ref: String::new(),
            brief: String::new(),
            goal_images: vec![],
            lang,
            last_seq: 0,
            status: RunStatus::Planning,
            asker: Asker::Person,
        })))
    }

    /// A chat is listed by its first message: the first one the person sends titles it.
    pub(super) fn title_chat(&self, run: &Run, text: &str) -> Result<()> {
        if !run.kind.titled_by_first_message() || self.db.run(&run.id)?.is_some_and(|r| !r.goal.is_empty()) {
            return Ok(());
        }
        let title = match text.trim() {
            "" => "看看这些图片",
            t => t,
        };
        self.db.set_run_goal(&run.id, title)
    }
}

/// A project folder as the new-chat page offers it: where it is and what it is called (the
/// workspace's name when a workspace works in it).
#[derive(Serialize)]
pub struct ProjectFolder {
    pub path: String,
    pub name: String,
}

/// What the new-chat page says under a project folder the person picked
/// (`GET /api/chats/folder`): that the chat edits it in place, and its Git state; and a warning
/// for each run already at work in it.
#[derive(Serialize)]
pub struct FolderNote {
    #[serde(flatten)]
    pub folder: ProjectFolder,
    pub line: String,
    pub warnings: Vec<String>,
}

/// How many project folders the new-chat page offers.
const OFFERED_FOLDERS: usize = 6;

impl App {
    /// The project folders the new-chat page offers, the ones chats were started in most
    /// recently first, then the workspaces' folders; only folders that are still there.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub fn project_folders(&self) -> Result<Vec<ProjectFolder>> {
        let workspaces = self.workspaces()?;
        let recent = self.db.chat_folders(OFFERED_FOLDERS)?;
        let mut seen = HashSet::new();
        let folders = recent
            .into_iter()
            .chain(workspaces.iter().map(|w| w.path.clone()))
            .filter(|p| seen.insert(p.clone()) && Path::new(p).is_dir())
            .take(OFFERED_FOLDERS)
            .map(|path| {
                let name = workspaces.iter().find(|w| w.path == path).map(|w| w.name.clone());
                ProjectFolder { name: name.unwrap_or_else(|| folder_name(Path::new(&path))), path }
            })
            .collect();
        Ok(folders)
    }

    /// What a chat in folder `typed` will do there (`FolderNote`), for the person to see before
    /// they start it.
    // @project-doc docs/domains/20261120-chats.md#chat_app
    pub async fn folder_note(&self, typed: &str) -> Result<FolderNote> {
        let path = self.existing_folder(typed)?;
        let l = self.language();
        let mut line =
            vec![l.pick("直接在这个文件夹里改，不另建副本", "Works in this folder itself, no copy").to_string()];
        match crate::setup_view::git_state(&path).await {
            Some(git) => {
                let branch = git.branch;
                line.push(tr!(l, "分支 {branch}", "branch {branch}"));
                if git.dirty > 0 {
                    let n = git.dirty;
                    line.push(tr!(l, "{n} 个文件有没提交的改动", "{n} files with changes not committed"));
                }
            }
            None => line.push(l.pick("不是 Git 仓库", "not a Git repository").into()),
        }
        let warnings = self
            .at_work_in(&path, l)?
            .into_iter()
            .map(|(kind, title)| match kind {
                RunKind::Chat => tr!(
                    l,
                    "这个文件夹里还开着对话「{title}」，两个对话会改同一批文件。",
                    "A chat is still open in this folder: “{title}”. Both chats would edit the same files."
                ),
                _ => tr!(
                    l,
                    "任务「{title}」正在这个文件夹里干活，对话会和它改同一批文件。",
                    "The run “{title}” is working in this folder; the chat would edit the same files."
                ),
            })
            .collect();
        let workspaces = self.workspaces()?;
        let path_text = path.to_string_lossy().into_owned();
        let name = workspaces.iter().find(|w| w.path == path_text).map(|w| w.name.clone());
        let folder = ProjectFolder { name: name.unwrap_or_else(|| folder_name(&path)), path: path_text };
        Ok(FolderNote { folder, line: line.join(" · "), warnings })
    }
}

/// `role` with the controls picked for one chat over its own choices: the model and the effort
/// when the Agent offers the picked value, everything else into its session controls (where
/// `role_session` keeps only what the Agent offers).
fn with_picks(mut role: Role, picks: &serde_json::Map<String, Value>, options: &Value) -> Role {
    for (id, v) in picks {
        let is = |cat: &str| options[cat]["id"].as_str() == Some(id.as_str());
        let offers = |cat: &str| options[cat]["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == *v));
        let value = v.as_str().unwrap_or_default().to_string();
        if is("model") {
            if offers("model") {
                role.model = value;
            }
        } else if is("effort") {
            if offers("effort") {
                role.effort = value;
            }
        } else {
            if !role.session.is_object() {
                role.session = json!({});
            }
            role.session[id] = v.clone();
        }
    }
    role
}

/// The last part of a folder's path, what it is called in the lists.
pub(super) fn folder_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The most digital employees one proposal holds.
const MAX_PROPOSED: usize = 20;

/// One employee of a proposal as the chat put it on record (`roles.proposed`), whole, as it would
/// be saved: a new digital employee, or a change to the saved one `changes` names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProposedEmployee {
    #[serde(flatten)]
    pub role: RoleFile,
    /// The id of the saved digital employee this changes; `None` for a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<String>,
}

/// The digital employees a chat proposed that the person has not created or declined yet: the
/// chat's latest proposal (each new one replaces the one before), by its event's seq.
#[derive(Serialize)]
pub struct Proposal {
    pub proposal: i64,
    pub roles: Vec<ProposedRole>,
}

impl Proposal {
    /// Its employees in groups, listed as the settings list digital employees
    /// (`readiness::role_groups`): each group with its employees' numbers.
    pub fn groups(&self, lang: Lang) -> Vec<crate::agents::readiness::RoleGroup> {
        let numbered: Vec<Value> = self.roles.iter().map(|r| json!({ "id": r.n, "group": r.role.group })).collect();
        crate::agents::readiness::role_groups(&numbered, lang)
    }
}

/// One employee of a proposal, numbered from 1 (`n`, what the person ticks). A new one carries the
/// saved digital employee of the same name, if any, which the app leaves unticked; a change carries
/// the employee it changes as saved now and what it changes there.
#[derive(Serialize)]
pub struct ProposedRole {
    pub n: String,
    #[serde(flatten)]
    pub role: RoleFile,
    pub existing: Option<String>,
    pub change: Option<RoleChange>,
}

/// A proposed change to the saved digital employee `id`.
#[derive(Serialize)]
pub struct RoleChange {
    pub id: String,
    /// It as saved now; `None` when it was deleted since.
    pub was: Option<RoleFile>,
    /// What the change gives it that differs from now.
    pub fields: Vec<RoleField>,
}

impl RoleChange {
    /// The change in one line for the person, in `lang`: what it changes (a new name says the old
    /// one), or that the employee is gone.
    pub fn summary(&self, lang: Lang) -> String {
        let Some(was) = &self.was else {
            return lang
                .pick(
                    "这位数字员工已经删除了，不能再修改",
                    "This digital employee was deleted and can no longer be changed",
                )
                .into();
        };
        let fields: Vec<String> = self
            .fields
            .iter()
            .map(|f| match f {
                RoleField::Name => tr!(lang, "名字（原来叫「{}」）", "name (was “{}”)", was.name),
                f => f.label(lang).to_string(),
            })
            .collect();
        tr!(lang, "改动：{}", "Changes: {}", fields.join(list_sep(lang)))
    }
}

wire_enum! {
    /// What a proposed change sets on a digital employee, as the person reads it.
    pub enum RoleField {
        Name = "name",
        Desc = "desc",
        Group = "group",
        Look = "look",
        Lead = "lead",
        Instructions = "instructions",
    }
}

impl RoleField {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            RoleField::Name => lang.pick("名字", "name"),
            RoleField::Desc => lang.pick("职责", "duty"),
            RoleField::Group => lang.pick("分组", "group"),
            RoleField::Look => lang.pick("头像", "picture"),
            RoleField::Lead => lang.pick("能否担任负责人", "whether it may lead"),
            RoleField::Instructions => lang.pick("指令", "instructions"),
        }
    }

    /// The fields `to` sets differently from `from`.
    pub fn changed(from: &RoleFile, to: &RoleFile) -> Vec<RoleField> {
        RoleField::ALL
            .iter()
            .copied()
            .filter(|f| match f {
                RoleField::Name => from.name != to.name,
                RoleField::Desc => from.desc != to.desc,
                RoleField::Group => from.group != to.group,
                RoleField::Look => from.color != to.color || from.init != to.init,
                RoleField::Lead => from.lead != to.lead,
                RoleField::Instructions => from.prompt != to.prompt,
            })
            .collect()
    }
}

/// A saved digital employee as a proposal reads it: its fields, without its id.
fn as_proposed(role: &Role) -> RoleFile {
    RoleFile { id: String::new(), ..RoleFile::of(role) }
}

impl App {
    /// `propose_employees`: check the employees the chat's digital employee designed, new ones and
    /// changes to saved ones, and put them on record for the person, who sees them in the chat and
    /// saves the ones they pick. A change names the employee by id and gives only what it changes:
    /// the rest stays as saved.
    // @project-doc docs/domains/20261120-chats.md#proposed_employees
    pub(super) fn propose_employees(&self, run: &Run, args: &Value) -> std::result::Result<String, String> {
        let lang = run.lang;
        let list = args["employees"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| {
            tr!(lang, "employees 要列出至少一位数字员工", "employees must list at least one digital employee")
        })?;
        if list.len() > MAX_PROPOSED {
            return Err(tr!(lang, "一次最多 {MAX_PROPOSED} 位", "At most {MAX_PROPOSED} at a time"));
        }
        let saved = self.db.list::<Role>().map_err(|e| e.to_string())?;
        let mut employees: Vec<ProposedEmployee> = vec![];
        for (i, e) in list.iter().enumerate() {
            let n = i + 1;
            let at = |why: String| tr!(lang, "第 {n} 位：{why}", "Employee {n}: {why}");
            let changes = e["id"].as_str().map(str::trim).filter(|id| !id.is_empty());
            let was = match changes {
                None => RoleFile::default(),
                Some(id) => {
                    let Some(role) = saved.iter().find(|r| r.id == id) else {
                        return Err(at(tr!(
                            lang,
                            "没有 id 为 {id} 的数字员工，用 list_employees 看看现有的",
                            "No digital employee has the id {id}; list_employees shows who there is"
                        )));
                    };
                    if employees.iter().any(|p| p.changes.as_deref() == Some(id)) {
                        return Err(at(tr!(lang, "{id} 在这一批里出现了两次", "{id} is in this set twice")));
                    }
                    as_proposed(role)
                }
            };
            // A change keeps what it does not give; a new one starts from nothing.
            let text = |k: &str, now: &str| e[k].as_str().unwrap_or(now).to_string();
            let role = RoleFile {
                id: String::new(),
                name: text("name", &was.name),
                desc: text("desc", &was.desc),
                group: text("group", &was.group),
                color: text("color", &was.color),
                init: text("init", &was.init),
                lead: e["lead"].as_bool().unwrap_or(was.lead),
                prompt: text("instructions", &was.prompt),
            }
            .checked()
            .map_err(at)?;
            if changes.is_none() && role.desc.is_empty() {
                return Err(at(lang.pick("没有职责", "It has no duty").into()));
            }
            if changes.is_some() && role == was {
                return Err(at(lang
                    .pick("和现在一模一样，没有要改的", "It is the same as now: nothing to change")
                    .into()));
            }
            employees.push(ProposedEmployee { role, changes: changes.map(str::to_string) });
        }
        let names = |changes: bool| {
            employees
                .iter()
                .filter(|e| e.changes.is_some() == changes)
                .map(|e| e.role.name.as_str())
                .collect::<Vec<_>>()
        };
        let (new, changed) = (names(false), names(true));
        let mut parts = vec![];
        if !new.is_empty() {
            parts.push(tr!(lang, "新建 {} 位（{}）", "{} new ({})", new.len(), new.join(list_sep(lang))));
        }
        if !changed.is_empty() {
            parts.push(tr!(
                lang,
                "修改 {} 位（{}）",
                "changes to {} ({})",
                changed.len(),
                changed.join(list_sep(lang))
            ));
        }
        let what = parts.join(list_sep(lang));
        let e = ev(EventKind::RolesProposed, "lead", format!("提议了数字员工：{what}"))
            .data(json!({ "employees": employees }));
        self.emit_kept(run, e).ok_or_else(|| tr!(lang, "没能记下这一批", "Could not record them"))?;
        Ok(tr!(
            lang,
            "已交给用户：{what}。用户在对话里逐个看过、勾选后才会保存；再交一批会替换这一批。",
            "Handed to the person: {what}. Nothing is saved until the person reads them in the chat and ticks the ones they want; another proposal replaces this one."
        ))
    }

    /// `list_employees`: the saved digital employees, for a chat that changes some of them; with
    /// `ids`, only those, with their instructions.
    // @project-doc docs/interfaces/20261031-board_mcp.md#chat_tools
    pub(super) fn list_employees(&self, run: &Run, args: &Value) -> std::result::Result<String, String> {
        let lang = run.lang;
        let saved = self.db.list::<Role>().map_err(|e| e.to_string())?;
        let one = |r: &Role, full: bool| {
            let mut v = json!({
                "id": r.id, "name": r.name, "desc": r.desc, "group": r.group, "color": r.color, "init": r.init, "lead": r.lead,
            });
            if full {
                v["instructions"] = json!(r.prompt);
            }
            v
        };
        let out: Vec<Value> = match args["ids"].as_array() {
            None => saved.iter().map(|r| one(r, false)).collect(),
            Some(ids) => {
                ids.iter()
                    .map(|id| {
                        let id = id.as_str().unwrap_or("");
                        saved.iter().find(|r| r.id == id).map(|r| one(r, true)).ok_or_else(|| {
                            tr!(lang, "没有 id 为 {id} 的数字员工", "No digital employee has the id {id}")
                        })
                    })
                    .collect::<std::result::Result<_, _>>()?
            }
        };
        serde_json::to_string_pretty(&out).map_err(|e| e.to_string())
    }

    /// The chat's open proposal, if any (`Proposal`).
    // @project-doc docs/domains/20261120-chats.md#proposed_employees
    pub fn open_proposal(&self, run_id: &str) -> Result<Option<Proposal>> {
        let Some(asked) = self.db.latest_event(run_id, EventKind::RolesProposed)? else { return Ok(None) };
        let settled =
            [EventKind::RolesCreated, EventKind::RolesDeclined].into_iter().try_fold(false, |done, kind| {
                Ok::<_, anyhow::Error>(
                    done || self
                        .db
                        .events_of(run_id, kind, asked.seq)?
                        .iter()
                        .any(|e| e.data.as_ref().is_some_and(|d| d["proposal"] == asked.seq)),
                )
            })?;
        if settled {
            return Ok(None);
        }
        let employees: Vec<ProposedEmployee> =
            asked.data.as_ref().and_then(|d| serde_json::from_value(d["employees"].clone()).ok()).unwrap_or_default();
        let saved = self.db.list::<Role>()?;
        let roles = employees
            .into_iter()
            .enumerate()
            .map(|(i, ProposedEmployee { role, changes })| {
                let (existing, change) = match changes {
                    None => (saved.iter().find(|r| r.name == role.name).map(|r| r.id.clone()), None),
                    Some(id) => {
                        let was = saved.iter().find(|r| r.id == id).map(as_proposed);
                        let fields = was.as_ref().map(|w| RoleField::changed(w, &role)).unwrap_or_default();
                        (None, Some(RoleChange { id, was, fields }))
                    }
                };
                ProposedRole { n: (i + 1).to_string(), role, existing, change }
            })
            .collect();
        Ok(Some(Proposal { proposal: asked.seq, roles }))
    }

    /// The person saves the employees `picks` (their numbers) of the chat's open proposal
    /// `proposal`, and the chat records it: the new ones are created on the agent `connection`,
    /// the changes are made to the saved employees they name, which keep their agent, model and
    /// options. `edits` are the person's changes to some of them, by number, checked as the
    /// proposal itself was: one that does not pass, or a change to an employee deleted since,
    /// saves nobody.
    // @project-doc docs/domains/20261120-chats.md#proposed_employees
    pub fn create_proposed(
        &self,
        run_id: &str,
        proposal: i64,
        picks: &[String],
        edits: &HashMap<String, RoleFile>,
        connection: &str,
    ) -> Result<Vec<Role>> {
        if picks.is_empty() {
            bail!("没有勾选要保存的数字员工；一个也不要时选「不用了」");
        }
        let _one = self.settling.lock().unwrap_or_else(|e| e.into_inner());
        let mut open = self.still_open(run_id, proposal)?.roles;
        // Every change is checked, also one to someone left unticked: one that does not pass
        // saves nobody.
        let mut changed = HashMap::new();
        for (n, edit) in edits {
            if !open.iter().any(|r| &r.n == n) {
                bail!("这一批里没有第 {n} 位");
            }
            let role =
                RoleFile { id: String::new(), ..edit.clone() }.checked().map_err(|why| anyhow!("第 {n} 位：{why}"))?;
            changed.insert(n.as_str(), role);
        }
        let mut edited = vec![];
        let (mut new, mut updates) = (vec![], vec![]);
        for n in picks {
            let at = open.iter().position(|r| &r.n == n).ok_or_else(|| anyhow!("这一批里没有第 {n} 位"))?;
            let ProposedRole { role: proposed, change, .. } = open.swap_remove(at);
            let role = match changed.remove(n.as_str()) {
                Some(role) if role != proposed => {
                    edited.push(n.clone());
                    role
                }
                _ => proposed,
            };
            match change {
                None => new.push(role),
                Some(RoleChange { id, .. }) => {
                    let saved =
                        self.db.get::<Role>(&id)?.ok_or_else(|| anyhow!("第 {n} 位要修改的数字员工已经删除了"))?;
                    if role.lead {
                        self.check_lead_runtime(&role.name, &saved.connection)?;
                    }
                    updates.push((saved, role));
                }
            }
        }
        let made = self.make_roles(new, connection)?;
        let updated =
            updates.into_iter().map(|(saved, role)| self.change_role(&saved, role)).collect::<Result<Vec<_>>>()?;
        let list = |roles: &[Role]| roles.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join("、");
        let mut what = vec![];
        if !made.is_empty() {
            what.push(format!("创建了 {} 位数字员工：{}", made.len(), list(&made)));
        }
        if !updated.is_empty() {
            what.push(format!("修改了 {} 位数字员工：{}", updated.len(), list(&updated)));
        }
        let ids = |roles: &[Role]| roles.iter().map(|r| json!({ "id": r.id, "name": r.name })).collect::<Vec<_>>();
        let e = ev(EventKind::RolesCreated, "user", what.join("；"))
            .data(json!({ "proposal": proposal, "roles": ids(&made), "updated": ids(&updated), "edited": edited }));
        self.note(run_id, e)?;
        Ok(made.into_iter().chain(updated).collect())
    }

    /// The person saves none of the chat's open proposal `proposal`.
    pub fn decline_proposed(&self, run_id: &str, proposal: i64) -> Result<()> {
        let _one = self.settling.lock().unwrap_or_else(|e| e.into_inner());
        self.still_open(run_id, proposal)?;
        self.note(
            run_id,
            ev(EventKind::RolesDeclined, "user", "不要这一批数字员工").data(json!({ "proposal": proposal })),
        )?;
        Ok(())
    }

    /// The chat's open proposal, when it is `proposal`: one already acted on, or replaced by a
    /// newer one, is not acted on again.
    fn still_open(&self, run_id: &str, proposal: i64) -> Result<Proposal> {
        self.open_proposal(run_id)?
            .filter(|p| p.proposal == proposal)
            .ok_or_else(|| anyhow!("这一批数字员工已经处理过，或者被新的一批替换了"))
    }
}

wire_enum! {
    /// A tool a chat has, for what its digital employee may do (`Caller::Hiring`).
    pub(super) enum ChatTool {
        ListEmployees = "list_employees",
        ProposeEmployees = "propose_employees",
    }
}

impl ChatTool {
    /// What `tools/list` says about the tool, in `lang`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#chat_tools
    pub(super) fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let s = |zh, en| json!({ "type": "string", "description": lang.pick(zh, en) });
        let mut d = match self {
            ChatTool::ListEmployees => json!({
                "description": t(
                    "列出用户已有的数字员工：每位的 id、名字、职责、分组、颜色、头像字、能不能当负责人。给了 ids 时只列这几位，并附上指令全文。要修改已有的人之前先用它看看。",
                    "List the person's digital employees: each one's id, name, duty, group, color, picture characters and whether it may lead. With ids, only those, with their full instructions. Use it before changing anyone."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "ids": { "type": "array", "items": { "type": "string" }, "description": t("要看指令全文的数字员工的 id。", "The ids of the digital employees whose instructions to read.") }
                } },
                "annotations": board_read()
            }),
            ChatTool::ProposeEmployees => json!({
                "description": t(
                    "把你为用户设计的一批数字员工交给用户：新的人，或对已有的人的修改（写上它的 id，只写要改的项，没写的保持原样）。用户在对话里逐个看过、勾选后才保存：新的人由用户选好 Agent 后创建，修改不动它的 Agent、模型和权限。这一批没处理之前再调用，新的一批替换它。",
                    "Hand the person a set of digital employees you designed: new ones, or changes to ones they have (give its id and only what changes; the rest stays as it is). Nothing is saved until the person reads them in the chat and ticks the ones they want: new ones are created on the agent the person picks, and a change leaves the employee's agent, model and permissions alone. Calling again before they act replaces this set."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "employees": { "type": "array", "items": { "type": "object", "properties": {
                        "id": s("要修改的数字员工的 id（list_employees 列出的）。新的人不写。", "The id of the digital employee to change (as list_employees gives it). Leave out for a new one."),
                        "name": s("名字。新的人必填。", "Name. Required for a new one."),
                        "desc": s("一句话写什么样的子任务交给它：负责人只凭名字和这句话派活。新的人必填。", "One sentence on which subtasks go to it: a lead assigns work by name and this alone. Required for a new one."),
                        "group": s("分组名，同一支团队用同一个。", "Group name, the same for one team."),
                        "color": s("头像颜色，# 加 6 位十六进制，每人不同。", "Picture color, # and 6 hex digits, different for each."),
                        "init": s("头像上的一两个字。", "One or two characters on the picture."),
                        "lead": { "type": "boolean", "description": t("能不能当负责人。", "Whether it may lead a team.") },
                        "instructions": s("指令全文：用第二人称写给它，怎样做事、做到什么程度算完、怎样核对、什么时候停下来问人。新的人必填；修改时写改好后的全文。", "Its full instructions, addressed to it: how it works, when it is done, how it checks its work, when it stops to ask. Required for a new one; for a change, the whole text as changed.")
                    } } }
                }, "required": ["employees"] },
                "annotations": board_act()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

/// What Janus adds to a chat's system layer: nothing of its own, since a chat's agent works only by
/// the digital employee's instructions (the standing ones that follow), and not by Janus's teamwork
/// rules, which are for an Agent Team. Only a chat that goes on in a new session (its old one could
/// not be loaded) gets what was said so far, so it knows where it left off.
// @project-doc docs/domains/20261120-chats.md#chat_session
pub(super) fn chat_brief(events: &[Event], lang: Lang) -> String {
    let recent = recent_exchanges(events, Speakers::You, lang);
    if recent.is_empty() {
        return String::new();
    }
    tr!(
        lang,
        "和用户的这段对话在新会话中继续。照下面的记录，从上次停下的地方接着说。\n\n最近的对话：\n{recent}",
        "This conversation with the user continues in a new session. Use the history below to pick up where you left off.\n\nRecent conversation:\n{recent}"
    )
}

/// What `run.created` says of a single-member run: its kind, directory and the role it is.
pub(super) fn created(run: &Run, role: &str) -> Value {
    json!({
        "kind": run.kind, "cwd": run.cwd, "git": false, "role": { "id": role, "name": run.team[0].name },
    })
}
