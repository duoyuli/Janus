//! A chat others are brought into goes on as a goal run: the same record, with everything said so
//! far. It waits in the dispatch queue like any other, and its lead starts from the chat: whoever
//! the chat was with goes on in the session it had, when it leads and its agent can take that
//! session to the run's folder; otherwise the lead starts a new session and reads what was said.

use crate::Runs;
use crate::store::{Adopted, RunsDb};
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::sys::RealPath;
use janus_base::tr;
use janus_base::zh;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use janus_model::run::origin::Origin;
use janus_model::session::SessionKey;
use janus_model::session::delivery::PromptChannel;
use janus_model::who::{Team, Who};
use janus_session::converse::moved_since_session;
use janus_session::history::{Speakers, open_lead_questions, recent_exchanges, restore_notes};
use janus_session::{Ask, LeadPicks, Member, Owner, ProjectOf, RecordSnapshot, WorktreeSnap};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

use crate::orchestrator::Run;

/// What `run.crew` records of the chat the run was: who it was with, whether they lead now, and
/// the folder it worked in.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FromChat {
    /// Who the chat was with, by name.
    pub was: String,
    /// The same person on the same agent leads.
    pub kept: bool,
    /// The chat's folder.
    pub workdir: PathBuf,
}

impl FromChat {
    /// The chat this run was, while its lead has not been given the goal nor handed out work:
    /// until then its session starts from the chat.
    pub fn starting(events: &[Event]) -> Option<FromChat> {
        let begun = |e: &Event| match e.kind() {
            EventKind::OrchestrationAccepted => true,
            EventKind::SessionPrompt => e.data.as_ref().and_then(PromptChannel::of) == Some(PromptChannel::Goal),
            _ => false,
        };
        let fresh = || events.iter().rev().take_while(|e| !begun(e));
        let crew = fresh().find(|e| e.kind() == EventKind::RunCrew)?;
        let mut from = FromChat::deserialize(crew.data.as_ref()?).ok()?;
        // Someone else was put in the lead while the run waited to start.
        let someone_else = |e: &Event| {
            e.kind() == EventKind::RunCrewChanged
                && e.seq > crew.seq
                && e.data.as_ref().is_some_and(|d| d["lead"].is_string())
        };
        from.kept &= !fresh().any(someone_else);
        Some(from)
    }

    /// Whether `lead` can go on in the chat's own session, in `workdir`.
    pub fn loads(&self, lead: &Member, workdir: &Path, events: &[Event]) -> bool {
        let place = |dir: &Path| dir.real_path().unwrap_or_else(|_| dir.to_path_buf());
        let moved = moved_since_session(events) || place(&self.workdir) != place(workdir);
        self.kept && (!moved || lead.kind.profile().loads_elsewhere)
    }
}

/// The events since the run was a chat; all of them for one that never was.
pub fn as_goal(events: &[Event]) -> &[Event] {
    let from = events.iter().rposition(|e| e.kind() == EventKind::RunCrew).map_or(0, |i| i + 1);
    &events[from..]
}

impl Runs {
    /// Chat `row`, whose session is closed, goes on as a goal run `team` works on: queued like a
    /// new one, under the id and with the log and files it had. The caller holds `worktree_writes`.
    // @project-doc docs/domains/20261120-chats.md#bring_in
    pub fn take_chat(&self, row: &RecordRow, team: &Team) -> Result<()> {
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let project = self.library.project(snapshot.project_id().context("临时对话不能拉人")?)?;
        let with = snapshot.members().first().context("no member")?;
        let team = self.library.checked_team(team, |one| with.is(one))?;
        let folder = self.project_dir(&project)?;
        let members = self.sessions.startable_members(&team, snapshot.language)?;
        let lead = members.first().context("no lead")?;
        let from = FromChat {
            was: with.name.clone(),
            kept: (&lead.employee, &lead.agent) == (&with.employee, &with.agent),
            workdir: PathBuf::from(&row.workdir),
        };
        let picks = from.kept.then(|| LeadPicks { model: with.model.clone(), effort: with.effort.clone() });
        let title = janus_model::record::goal_title(&row.goal);
        let goal =
            tr!(snapshot.language, "把前面聊的这件事做完：{title}", "Finish what we talked about above: {title}");
        // What the person and the agent left uncommitted in the project's folder is the work so far.
        let mut config = json!({
            "project": ProjectOf::of(&project), "who": Who::Team(team), "language": snapshot.language, "carry": true,
            "leadPicks": picks,
        });
        // One in a copy goes on in it: what it was made with and all the chat did is there.
        if let Some(copy) = &snapshot.worktree {
            config["worktree"] = json!(copy);
            config["baseRef"] = json!(snapshot.base_ref);
        }
        let mut data = json!(from);
        data["members"] = members.iter().map(|m| json!({ "id": m.id, "name": m.name, "lead": m.lead })).collect();
        let crew =
            ev(EventKind::RunCrew, Actor::User, zh!("拉人进来，{} 当负责人", lead.name)).to(Actor::Lead).data(data);
        let queued = ev(EventKind::RunQueued, Actor::User, format!("排队：{goal}")).data(json!({
            "goal": goal, "project": { "id": project.id, "name": project.name }, "images": [],
            "origin": Origin::User.view(),
        }));
        let moved = self.move_chat_files(&row.id, snapshot.worktree.as_ref())?;
        let adopted = self.k.db.adopt_chat(Adopted {
            id: &row.id,
            goal: &goal,
            workdir: &folder.written(),
            snapshot: &config,
            moved: &moved,
            events: [crew.into_event(&row.id, LogOwner::Run), queued.into_event(&row.id, LogOwner::Run)],
        });
        let events = adopted.inspect_err(|_| {
            // The chat is still a chat: its files go back where it looks for them.
            self.move_chat_back(&row.id, snapshot.worktree.as_ref());
        })?;
        self.k.tell(Happened::BecameGoal(&row.id));
        for e in events {
            let _ = self.k.events.send(e);
        }
        self.k.tell(Happened::Status { id: &row.id, owner: LogOwner::Run, status: RecordStatus::Queued });
        self.pump();
        Ok(())
    }

    /// What Janus keeps of chat `id` moves to where a goal run's is: from and to. Its process logs
    /// follow, and the directory it had before it was put in a project (its own `.git` stayed
    /// there), so deleting the run deletes them too. The copy it works in moves to where a run's is, or
    /// nothing does.
    fn move_chat_files(&self, id: &str, copy: Option<&WorktreeSnap>) -> Result<Vec<(PathBuf, PathBuf)>> {
        let chat = RecordKind::Solo(SoloKind::Chat).dirs(&self.k.cfg.layout, id);
        let goal = RecordKind::Goal.dirs(&self.k.cfg.layout, id);
        for dir in [&goal.data, &goal.logs] {
            std::fs::create_dir_all(dir.parent().context("no parent")?)?;
        }
        std::fs::create_dir_all(&chat.data)?;
        janus_base::sys::rename(&chat.data, &goal.data)
            .with_context(|| format!("对话的文件没能移到 {}", goal.data.display()))?;
        let mut moved = vec![(chat.data, goal.data.clone())];
        if let Some(copy) = copy {
            let from = RecordKind::Solo(SoloKind::Chat).copy_dir(&self.k.cfg.layout, id);
            if from.exists() {
                let gone = janus_model::worktrees::move_copy(&copy.repo, &from, &goal.work);
                gone.inspect_err(|_| self.move_chat_back(id, Some(copy)))?;
                moved.push((from, goal.work));
            }
        }
        for (from, to) in [(chat.logs, goal.logs), (chat.work, goal.data.join("chat-work"))] {
            if from.exists() {
                janus_base::config::logged(
                    janus_base::sys::rename(&from, &to).map_err(Into::into),
                    "moving a chat's files",
                );
            }
        }
        Ok(moved)
    }

    /// What `move_chat_files` moved of chat `id`, whichever of it that is, goes back: its data last, by which a
    /// restart knows there is more to put back (`recover_chats`).
    fn move_chat_back(&self, id: &str, copy: Option<&WorktreeSnap>) {
        let layout = &self.k.cfg.layout;
        let chat = RecordKind::Solo(SoloKind::Chat).dirs(layout, id);
        let goal = RecordKind::Goal.dirs(layout, id);
        let back = |from: &Path, to: &Path| {
            if from.exists() {
                let moved = match copy.filter(|_| from == goal.work) {
                    Some(copy) => janus_model::worktrees::move_copy(&copy.repo, from, to),
                    None => janus_base::sys::rename(from, to).map_err(Into::into),
                };
                janus_base::config::logged(moved, "putting a chat back");
            }
        };
        back(&goal.data.join("chat-work"), &chat.work);
        back(&goal.logs, &chat.logs);
        back(&goal.work, &RecordKind::Solo(SoloKind::Chat).copy_dir(layout, id));
        back(&goal.data, &chat.data);
    }

    /// After a restart: the chats the service stopped in while their files moved to where a goal run's are. The
    /// database has them as chats, so the files go back.
    pub(crate) fn recover_chats(&self) {
        let Ok(entries) = std::fs::read_dir(RecordKind::Goal.dirs(&self.k.cfg.layout, "").data) else { return };
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            let row = janus_base::config::logged(self.k.db.record(&id), &format!("reading {id}")).flatten();
            let Some(row) = row.filter(|r| r.kind == RecordKind::Solo(SoloKind::Chat)) else { continue };
            let snapshot = janus_base::config::logged(RecordSnapshot::of(&row.snapshot), &format!("reading chat {id}"));
            let Some(snapshot) = snapshot else { continue };
            let _writing = self.worktree_writes.take();
            self.move_chat_back(&id, snapshot.worktree.as_ref());
        }
    }

    /// What still waits in `run` as its agents start again: every message not delivered, not joined
    /// into a turn (steer / prompt) and not taken back (one sent after taking back a message the
    /// agent read says so again), the lead's questions to the person, which outlive the session that
    /// asked, and the Agents out of quota its members wait for: they stay stopped.
    pub(crate) fn restore_waiting(&self, run: &Run, events: &[Event]) {
        {
            let mut st = run.hub.st.lock().unwrap();
            let named = |key: &str| self.sessions.named(&run.hub.id, key);
            restore_notes(&mut st, events, &named, run.hub.lang);
            st.quota = janus_model::record::quota::open(events);
        }
        for (key, _) in open_lead_questions(events) {
            let _ =
                self.sessions.add_pending(run, &key, Owner { session: SessionKey::Lead, attempt: 0 }, Ask::Question);
        }
    }
}

/// What a lead that takes over a chat in a new session is told, in its collaboration text: what
/// was said.
pub fn taken_over(from: &FromChat, events: &[Event], lang: Lang) -> String {
    let speakers = if from.kept { Speakers::You } else { Speakers::Named(&from.was) };
    let recent = recent_exchanges(events, speakers, lang);
    let recent = if recent.is_empty() { lang.pick("（无）", "(none)").to_string() } else { recent };
    let with = match from.kept {
        true => lang.pick("你", "you").to_string(),
        false => tr!(lang, "「{}」", "“{}”", from.was),
    };
    tr!(
        lang,
        "

这件事从一段对话开始：用户先和{with}聊，然后拉来了这支队伍。这是一个新会话，之前的上下文不在里面，按下面的记录接上；还没提交的改动已经在工作目录里。目标里说的「前面聊的」指的就是它。

最近的对话：
{recent}",
        "

This began as a chat: the user talked it over with {with}, then brought this team in. This is a new session without the earlier context; pick up from the record below. Changes not committed yet are already in the working directory. “What we talked about above” in the goal means this.

Recent conversation:
{recent}"
    )
}

/// What the agent of a chat is told, in the session it had, once a team was brought in and it leads
/// it: how a lead works (`how`), and to say how it will divide the work before it gets the goal.
pub fn now_leads(how: &str, notes: &str, lang: Lang) -> String {
    let how = how.trim();
    tr!(
        lang,
        "[Janus] 用户拉来了一支队伍，这件事从现在起由你当负责人，带着他们做完。前面聊过、做过的都算数，还没提交的改动已经在工作目录里。

{how}{notes}

这一轮先用一两句话告诉用户你打算怎么分工，不动手，也不派活，说完就结束。Janus 接着把目标发给你。",
        "[Janus] The user brought in a team, and from now on you lead it to finish this. Everything said and done so far still counts, and changes not committed yet are already in the working directory.

{how}{notes}

In this turn, only tell the user in one or two sentences how you will divide the work: change nothing and hand out nothing, then end the turn. Janus sends you the goal next."
    )
}
