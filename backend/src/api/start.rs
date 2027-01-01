//! Starting something: the one place that decides what it is. The person says where (a project, or
//! none), who does it (`Who`) and what; one person is a chat, a team is a goal run. It is served
//! here because it meets every part: chats and goal runs, who can work now (`janus_setup`), and a
//! session's controls as the view labels them.

use crate::app::App;
use anyhow::{Result, bail};
use axum::extract::State;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::http::{ApiResult, Body, Wording, blocking, reply};
use janus_library::employee::Employee;
use janus_library::preset::Crew;
use janus_library::project::Project;
use janus_library::quota::QuotaHint;
use janus_model::chat::NewChat;
use janus_model::employee::fixed::Fixed;
use janus_model::record::status::RunOrigin;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_model::run::origin::{NewGoal, Origin};
use janus_model::who::{One, Who};
use janus_model::worktrees::{Checkout, StartedBy, judge};
use janus_ports::SoloStarts;
use janus_setup::readiness;
use janus_view::suggest;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// What the person starts (`POST /api/start`). What only a team can take (`carry`,
/// `tokenReference`) or only one person (`controls`) is refused with the other: a client never
/// shows both.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Start {
    /// The project, by id; empty for a temporary chat.
    #[serde(default)]
    pub project: String,
    pub who: Who,
    #[serde(default)]
    pub text: String,
    /// Images that go with it: `[{data (base64), name}]`, see `attachments`.
    #[serde(default)]
    pub images: Vec<Value>,
    /// The session controls picked for a chat, by control id.
    #[serde(default)]
    pub controls: Map<String, Value>,
    /// Start a team from the person's uncommitted changes too (`worktrees::carry`).
    #[serde(default)]
    pub carry: bool,
    /// Optional display-only token reference for a team, over the service's own.
    #[serde(default)]
    pub token_reference: Option<i64>,
    /// The Agents to use this once in place of ones out of quota, as the draft gave them.
    #[serde(default)]
    pub swap: BTreeMap<String, String>,
}

/// What it became: the record, and which prefix its pages are under.
#[derive(Debug, Serialize)]
pub(crate) struct Started {
    pub id: String,
    pub owner: LogOwner,
}

/// What the person has picked so far on the start page (`POST /api/start/draft`).
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct Draft {
    #[serde(default)]
    pub project: String,
    /// Left out for the Agent the project's work goes to, or a temporary chat's by default.
    #[serde(default)]
    pub who: Option<Who>,
    #[serde(default)]
    pub controls: Map<String, Value>,
    /// The Agents to use in place of ones out of quota; left out for the ones Janus suggests, empty
    /// to use everyone's own.
    #[serde(default)]
    pub swap: Option<BTreeMap<String, String>>,
}

/// What starting it would do, for the page to show before the person does.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Drafted {
    pub who: Option<Who>,
    pub who_name: String,
    /// Whether it is a team's work, not a chat.
    pub team: bool,
    /// Whether others can do it together with them: everyone but 项目主控, who hands work out.
    pub takes_others: bool,
    /// Where it works; `None` for a temporary chat.
    pub place: Option<Place>,
    /// The person's uncommitted changes in the folder; `None` without any.
    pub uncommitted: Option<Uncommitted>,
    /// The session controls a chat would start with; empty for a team, whose members have their own.
    pub controls: Value,
    /// The Agents of those who would do it that are out of quota, and what to use instead.
    pub quota: Vec<QuotaHint>,
    /// The Agents used in place of theirs, to start it with (`Start::swap`).
    pub swap: BTreeMap<String, String>,
    /// What else is at work there, and what the plan mode picked does not keep back. The person may go ahead
    /// anyway.
    pub warnings: Vec<String>,
    /// What keeps it from starting.
    pub problems: Vec<Problem>,
}

/// What the page's composer asks as the person types (`POST /api/start/suggest`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    /// The project, by id; empty for a temporary chat.
    #[serde(default)]
    pub project: String,
    /// What is written before the caret, and after it.
    pub draft: String,
    #[serde(default)]
    pub after: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Place {
    pub folder: String,
    /// The branch checked out; `None` outside Git and on a detached HEAD.
    pub branch: Option<String>,
    /// It works in a copy, not in the folder itself.
    pub copy: bool,
    /// How it works there and why, in words.
    pub line: String,
}

/// How many of the person's changed files the page names; the line says how many there are.
const NAMED_CHANGES: usize = 20;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Uncommitted {
    /// Which, the first `NAMED_CHANGES` of them.
    pub files: Vec<String>,
    /// How many there are, and what becomes of them.
    pub line: String,
    /// Whether the person can choose to bring them (`Start::carry`), which a team in a copy may do
    /// without; a chat in a copy always has them.
    pub can_carry: bool,
}

/// Something to put right first, and the settings page where, when there is one.
#[derive(Debug, Serialize)]
pub(crate) struct Problem {
    pub text: String,
    pub action: Option<String>,
    pub tab: Option<readiness::FixAt>,
}

impl App {
    /// Start what the person asked for: a chat with one person, a goal run for a team.
    pub(crate) async fn start(&self, s: Start) -> Result<Started> {
        if let Some(who) = s.who.one() {
            if s.carry || s.token_reference.is_some() {
                bail!("带上改动和 Token 参考值只有交给团队时才能选");
            }
            let chat = NewChat {
                who,
                project: s.project,
                text: s.text,
                images: s.images,
                controls: s.controls,
                swap: s.swap,
                ..NewChat::default()
            };
            let id = SoloStarts::start_chat(&*self.solos, chat, RunOrigin::User)?;
            return Ok(Started { id, owner: LogOwner::Solo });
        }
        if s.project.is_empty() {
            bail!("临时对话只能和一个人聊：先选一个项目，再交给团队");
        }
        if !s.controls.is_empty() {
            bail!("团队里每个人用自己的模型和权限，不能在这里选");
        }
        let goal = NewGoal {
            project: s.project,
            who: s.who,
            goal: s.text,
            passed: None,
            images: s.images,
            token_reference: s.token_reference,
            carry: s.carry,
            swap: s.swap,
            origin: Origin::User,
        };
        Ok(Started { id: self.runs.enqueue(goal).await?, owner: LogOwner::Run })
    }

    /// What starting `d` would do (`Drafted`), worded in `l`.
    pub(crate) async fn start_draft(&self, d: Draft, l: Lang) -> Result<Drafted> {
        let project = match d.project.as_str() {
            "" => None,
            id => Some(self.library.project(id)?),
        };
        let who = match (d.who, &project) {
            (Some(who), _) => Some(who),
            (None, Some(p)) => Some(p.who.clone().into()),
            (None, None) => self.library.default_agent()?.map(Who::from),
        };
        let team = who.as_ref().is_some_and(|w| w.one().is_none());
        // Someone deleted since is said in the problems.
        let quota = match &who {
            Some(who) => self.library.crew(who).and_then(|c| self.library.out_of_quota(&c.people(), team, l)),
            None => Ok(vec![]),
        }
        .unwrap_or_default();
        let instead = |h: &QuotaHint| h.instead.as_ref().map(|c| (h.agent.id.clone(), c.agent.clone()));
        let swap = d.swap.unwrap_or_else(|| quota.iter().filter_map(instead).collect());
        let problems = self.start_problems(project.as_ref(), who.as_ref(), &swap, l)?;
        // Someone deleted since is said in the problems.
        let fixed = who.as_ref().and_then(Who::one).and_then(|one| self.library.person(&one).ok()?.fixed());
        let mut out = Drafted {
            who_name: who.as_ref().map(|w| self.library.who_name(w, l)).transpose()?.unwrap_or_default(),
            team,
            takes_others: !fixed.is_some_and(Fixed::dispatches),
            place: None,
            uncommitted: None,
            controls: json!([]),
            quota,
            swap,
            warnings: vec![],
            problems,
            who,
        };
        // Someone deleted since has no controls to offer; the problems say so.
        if let Some(one) = out.who.as_ref().and_then(Who::one)
            && let Ok(options) = self.solos.chat_options(&one, &d.controls, &out.swap)
        {
            out.controls = json!(janus_view::session_controls(&options, l));
        }
        if let Some(p) = &project {
            self.look_at(p, team, fixed, &mut out, l).await?;
        }
        if let Some(one) = out.who.as_ref().and_then(Who::one)
            && let Ok(Some(note)) = self.solos.plan_note(&one, &d.controls, &out.swap, l)
        {
            out.warnings.push(note.into());
        }
        Ok(out)
    }

    /// What keeps `who` from starting in `project`, each in words. Whoever's Agent is swapped works
    /// on the other one (`swap`), so that is the one that has to be able to.
    fn start_problems(
        &self,
        project: Option<&Project>,
        who: Option<&Who>,
        swap: &BTreeMap<String, String>,
        l: Lang,
    ) -> Result<Vec<Problem>> {
        let said = |text: String| Problem { text, action: None, tab: None };
        let mut out = vec![];
        if let Some(p) = project
            && !Path::new(&p.path).is_dir()
        {
            out.push(said(tr!(l, "文件夹不在了：{}", "The folder is gone: {}", p.path)));
        }
        let Some(who) = who else {
            let text = l.pick("还没有能用的 Agent，先添加一个", "No Agent can work yet. Add one first.");
            let action = l.pick("添加 Agent", "Add an Agent").to_string();
            out.push(Problem { text: text.into(), action: Some(action), tab: Some(readiness::FixAt::Agents) });
            return Ok(out);
        };
        if project.is_none() && who.one().is_none() {
            out.push(said(l.pick("临时对话只能和一个人聊", "A temporary chat is with one person only").to_string()));
        }
        let now_on = |agent: String| swap.get(&agent).cloned().unwrap_or(agent);
        let on = |one: One| match one {
            One::Agent(id) => One::Agent(now_on(id)),
            one => one,
        };
        let employees = self.library.employees(l)?.into_iter().map(|e| e.employee);
        let employees: Vec<Employee> = employees.map(|e| Employee { agent: now_on(e.agent.clone()), ..e }).collect();
        let agents = self.agents.agents()?;
        let ready = match self.library.crew(who) {
            Ok(Crew::One(one)) => readiness::problems(&[on(one)], &employees, &agents, l),
            Ok(Crew::Team(mut team)) => {
                team.lead = on(team.lead);
                team.seats.iter_mut().for_each(|s| s.who = on(s.who.clone()));
                readiness::team_problems(&team, &employees, &agents, l)
            }
            Err(_) => vec![],
        };
        let unready = !ready.is_empty();
        out.extend(ready.into_iter().map(|p| Problem { text: p.text, action: Some(p.action), tab: Some(p.tab) }));
        // Said only once everyone in it can work: someone deleted fails this check too.
        if !unready && let Err(err) = self.library.checked_who(who) {
            out.push(said(format!("{err:#}")));
        }
        Ok(out)
    }

    /// Where work in `p` is done and why, the person's changes there, and what else is at work in it. The
    /// place is judged as starting it does (`worktrees::judge`), so the page says what will happen;
    /// what is at work in the folder itself does not meet one that works in a copy.
    async fn look_at(&self, p: &Project, team: bool, fixed: Option<Fixed>, out: &mut Drafted, l: Lang) -> Result<()> {
        let folder = Path::new(&p.path);
        let git = janus_base::git::state(folder).await;
        let branch = git.as_ref().map(|g| g.branch.clone()).filter(|b| b != "HEAD");
        let checkout = Checkout::of(folder)?;
        let other = checkout.as_ref().and_then(|c| self.runs.at_work_there(&c.top, ""));
        let placed = judge(checkout.as_ref(), StartedBy::person(fixed), other)?;
        let (copy, words) = (placed.in_copy(), placed.words(l));
        let line = match (&branch, team) {
            (Some(b), true) if placed.commits_there() => {
                tr!(l, "{words}，交付时提交到 {b}", "{words}, committed to {b} on delivery")
            }
            (_, false) if placed.commits_there() => {
                tr!(l, "{words}，你说提交才提交", "{words}, committed when you say so")
            }
            _ => words,
        };
        out.place = Some(Place { folder: p.path.clone(), branch, copy, line });
        if let Some(mut changed) = git.map(|g| g.changed).filter(|c| !c.is_empty()) {
            let files = changed.len();
            let line = if copy && !team {
                match (l, files) {
                    (Lang::En, 1) => "This file comes along".into(),
                    _ => tr!(l, "这 {files} 个文件也带上", "These {files} files come along"),
                }
            } else if copy {
                tr!(l, "带上这 {files} 个文件", "Bring these files: {files}")
            } else {
                match (l, files) {
                    (Lang::En, 1) => "1 file has uncommitted changes".into(),
                    _ => tr!(l, "{files} 个文件有没提交的改动", "{files} files have uncommitted changes"),
                }
            };
            changed.truncate(NAMED_CHANGES);
            out.uncommitted = Some(Uncommitted { files: changed, line, can_carry: copy && team });
        }
        // One that changes nothing meets nobody there either.
        if !copy && StartedBy::person(fixed) != StartedBy::Dispatcher {
            let at_work = self.sessions.at_work_in(folder, l)?;
            out.warnings = at_work.into_iter().map(|(kind, title)| at_work_line(kind, &title, l)).collect();
        }
        Ok(())
    }
}

/// That record `title` of `kind` is at work in the same folder.
fn at_work_line(kind: RecordKind, title: &str, l: Lang) -> String {
    match kind {
        RecordKind::Solo(SoloKind::Chat) => tr!(
            l,
            "这个文件夹里还开着对话「{title}」，两边会改同一批文件。",
            "A chat is still open in this folder: “{title}”. Both would edit the same files."
        ),
        _ => tr!(
            l,
            "任务「{title}」正在这个文件夹里干活，两边会改同一批文件。",
            "The run “{title}” is working in this folder. Both would edit the same files."
        ),
    }
}

/// Start a chat or a team's work.
pub(super) async fn start(State(app): State<Arc<App>>, Body(req): Body<Start>) -> ApiResult {
    reply(json!(app.start(req).await?))
}

/// What the start page shows for what is picked so far.
pub(super) async fn draft(State(app): State<Arc<App>>, Wording(l): Wording, Body(req): Body<Draft>) -> ApiResult {
    reply(json!(app.start_draft(req, l).await?))
}

/// The project's files that match what the person types after `@`. A project is named by id: the files of
/// any other folder are not to be had.
pub(super) async fn suggest(State(app): State<Arc<App>>, Wording(lang): Wording, Body(w): Body<Written>) -> ApiResult {
    // Listing a folder's files is blocking work: on the threads kept for it, not the server's.
    let offered = blocking(move || {
        let folder = match w.project.as_str() {
            "" => None,
            id => Some(app.library.project(id)?.path),
        };
        Ok(suggest::of_files(&suggest::Draft { before: &w.draft, after: &w.after }, lang, |typed| {
            folder.map(|f| app.sessions.files.search(Path::new(&f), typed, suggest::FILES)).unwrap_or_default()
        }))
    });
    reply(offered.await?)
}
