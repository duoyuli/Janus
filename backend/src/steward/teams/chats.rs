//! Chats the steward starts: where one may work (a directory of its own, a project the person
//! chatted in, the folder of a team open to the steward), who it is with (a digital employee the
//! steward names, else the Agent the person chatted with last, as they last set it up), and what
//! each turn of one it started said, while the person has not taken it over.

use super::*;
use crate::chat::ChatStart;
use crate::chat::store::ChatsDb;
use janus_agents::Agent;
use janus_kernel::records::RecordsDb;
use janus_library::employee::Employee;
use janus_model::chat::ChatWith;
use janus_model::record::Actor;
use janus_model::record::log::Event;
use std::collections::HashSet;
use std::path::Path;

/// How many of the projects the person chatted in the steward may name, newest first.
const CHATTED_PROJECTS: usize = 20;

/// What folder `path` of a chat is called: the project's or the team's name among `projects`
/// (`steward_projects`), its own name for another, or a new empty one for none.
pub(in crate::steward) fn folder_named(projects: &[(String, String)], path: &str, l: Lang) -> String {
    match path {
        "" => tr!(l, "新的空目录", "a new empty folder"),
        path => projects
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| crate::chat::project_name(Path::new(path))),
    }
}

impl App {
    /// The folders a chat the steward drafts may work in, by path and name: the projects the
    /// person chatted in, newest first, then the folders of the teams open to the steward; only
    /// those still there. Any other folder is the person's to pick, on the draft.
    pub(in crate::steward) fn steward_projects(&self, s: &Settings) -> Result<Vec<(String, String)>> {
        let teams = self.open_teams(s)?;
        let mut seen = HashSet::new();
        Ok(self
            .k
            .db
            .chat_projects(CHATTED_PROJECTS)?
            .into_iter()
            .chain(teams.iter().map(|team| team.path.clone()))
            .filter(|p| seen.insert(p.clone()) && Path::new(p).is_dir())
            .map(|path| {
                let team = teams.iter().find(|team| team.path == path).map(|team| team.name.clone());
                let name = team.unwrap_or_else(|| crate::chat::project_name(Path::new(&path)));
                (path, name)
            })
            .collect())
    }

    /// The project the model names, by path or name, among `steward_projects`; empty for none.
    pub(super) fn steward_project(&self, s: &Settings, typed: &str) -> Result<String> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Ok(String::new());
        }
        let projects = self.steward_projects(s)?;
        let same = |path: &str| {
            let (a, b) = (Path::new(path), Path::new(typed));
            a == b || a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b)
        };
        projects.iter().find(|(path, name)| same(path) || name == typed).map(|(path, _)| path.clone()).context(
            "不能让对话在这个文件夹里做：只能用 list_projects 列出的项目，或者不写 project 在新的空目录里做；别的文件夹请用户在草稿上改",
        )
    }

    /// Who a chat the steward drafts is with: the digital employee it names, or the Agent the
    /// person chatted with last (else the first Agent that can run).
    pub(in crate::steward) fn steward_chat_who(&self, employee: &str) -> Result<ChatWho> {
        let employee = employee.trim();
        if !employee.is_empty() {
            let found = self
                .k
                .db
                .list::<Employee>()?
                .into_iter()
                .find(|e| e.id == employee || e.name == employee)
                .context("没有这名数字员工：不写 employee 就用用户上次对话用的 Agent")?;
            if found.agent.is_empty() {
                bail!("数字员工「{}」还没有绑定 Agent", found.name);
            }
            return Ok(ChatWho::Employee(found.id));
        }
        if let Some(agent) = self.k.db.last_chat_agent()?.filter(|a| self.sessions.spec_for(a).is_ok()) {
            return Ok(ChatWho::Agent(agent));
        }
        self.k
            .db
            .list::<Agent>()?
            .into_iter()
            .find(|a| self.sessions.spec_for(&a.id).is_ok())
            .map(|a| ChatWho::Agent(a.id))
            .context("还没有能用的 Agent：请用户先在设置里添加一个")
    }

    /// Who a chat is with, by name: the employee's or the Agent's, or its id once it is gone.
    pub(super) fn chat_who_name(&self, who: &ChatWho) -> String {
        match who {
            ChatWho::Employee(id) => self.library.employee(id).map(|e| e.name).unwrap_or_else(|_| id.clone()),
            ChatWho::Agent(id) => self.agents.agent(id).map(|a| a.name).unwrap_or_else(|_| id.clone()),
        }
    }

    /// Who dispatch `d` went or goes to, by name, as the activity rows keep it.
    pub(in crate::steward) fn passed(&self, d: &Dispatch) -> PassedTo {
        match &d.to {
            DispatchTo::Team(team) => {
                PassedTo::Team { team: self.library.team(team).map(|team| team.name).unwrap_or_else(|_| team.clone()) }
            }
            DispatchTo::Chat { with, .. } => PassedTo::Chat { with: self.chat_who_name(with) },
        }
    }

    /// `passed`, with the teams already read.
    pub(super) fn passed_among(&self, d: &Dispatch, teams: &[Team]) -> PassedTo {
        match &d.to {
            DispatchTo::Team(team) => PassedTo::Team {
                team: teams.iter().find(|t| &t.id == team).map_or_else(|| team.clone(), |t| t.name.clone()),
            },
            DispatchTo::Chat { with, .. } => PassedTo::Chat { with: self.chat_who_name(with) },
        }
    }

    /// Start the chat draft `d` became, as the steward's, under id `run`: its first message the
    /// goal as the team's lead would read it, with the pictures of the person's message `said`.
    // @project-doc docs/domains/20261206-steward_teams.md#chats
    pub(in crate::steward) fn start_dispatch_chat(
        self: &Arc<Self>,
        d: &Dispatch,
        run: &str,
        said: Option<&Message>,
    ) -> Result<()> {
        let DispatchTo::Chat { project, with } = &d.to else { bail!("这份草稿是给团队的") };
        let (with, employee) = match with {
            ChatWho::Employee(id) => (ChatWith::Employee, self.library.employee(id)?),
            ChatWho::Agent(id) => (ChatWith::Agent, self.agent_as_last_chatted(id)?),
        };
        let images = said.map(|m| self.steward_images_of(m)).unwrap_or_default();
        let text = goal_text(d, &self.k.clock(), self.k.language());
        let start = ChatStart { id: run.to_string(), with, employee, project: project.clone(), text, images };
        self.start_chat(start, janus_model::record::status::RunOrigin::Steward)?;
        Ok(())
    }

    /// Whether the person spoke in chat `d` became themselves: more of their messages there than
    /// the steward put in. From then on, it is theirs, and its turns stay out of the conversation.
    pub(super) fn chat_taken_over(&self, d: &Dispatch, run: &str) -> Result<bool> {
        let said = self
            .k
            .db
            .events_of_kinds(run, &[EventKind::UserMessage])?
            .into_iter()
            .filter(|e| e.actor() == Actor::User && e.subtask.is_none())
            .count();
        Ok(said as i64 > d.chat_sends)
    }

    /// What the agent of chat `run` said last before event `upto` (its last words after its last
    /// tool call), since the message that began the turn; none when it said nothing.
    pub(super) fn chat_last_words(&self, run: &str, upto: i64) -> Result<Option<String>> {
        let said: Vec<Event> = self
            .k
            .db
            .events_of_kinds(run, &[EventKind::UserMessage, EventKind::MemberMessage])?
            .into_iter()
            .filter(|e| e.seq < upto && e.subtask.is_none())
            .collect();
        let last = said.last().filter(|e| e.kind() == EventKind::MemberMessage);
        Ok(last.and_then(|e| e.data.as_ref()).and_then(|d| d["text"].as_str()).map(|t| t.trim().to_string()))
    }
}
