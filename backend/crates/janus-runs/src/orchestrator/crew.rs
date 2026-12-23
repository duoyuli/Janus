//! A goal run's team changed after it was handed over. One that waits to start is given another
//! team whole; once it has its members, the lead stays and people come and go (`Sessions::recrew`):
//! what those who leave had open waits for the lead to give it to someone, and the lead hears of
//! it. A team changed does not start anything itself.

use super::actions::{facts_in, never_started};
use super::recovery::restored_board;
use super::*;
use crate::lead::member_line;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_library::preset::Crew;
use janus_model::record::crew::{CrewChanged, InCrew};
use janus_model::record::{RecordKind, quota};
use janus_model::run::critique::Critique;
use janus_model::who::{MAX_CLONES, One, Team, Who};
use janus_session::SendTo;

impl Run {
    /// Subtask `t` has not ended and whoever was to do it left the team: nobody starts it until
    /// the lead gives it to someone (`retry` with `member`) or cancels it.
    pub fn unassigned(&self, t: &Subtask) -> bool {
        !t.status().terminal() && self.hub.member(&t.member).is_none()
    }

    /// Where subtask `t` stands, as the agents read it.
    pub fn stands(&self, t: &Subtask) -> &'static str {
        match self.unassigned(t) {
            true => self.hub.lang.pick("没有人做，原来的人离开了队伍", "nobody does it, its assignee left the team"),
            false => t.status().label_in(self.hub.lang),
        }
    }

    /// A subtask waits to start and nothing holds it back: what it depends on is ready for it, and
    /// there is someone to do it; or the critique the lead asked for of one goes on. The scheduler
    /// does not end a run while either does.
    pub(super) fn runnable(&self, st: &RunState) -> bool {
        let critiques = self.critiques.lock().unwrap();
        let ready = |id: &String| st.subtasks.iter().any(|t| &t.def.id == id && t.ready_for_others(&critiques));
        st.subtasks.iter().any(|t| match t.status() {
            SubtaskStatus::Pending => critiques.waits_on(&t.def).iter().all(ready) && !self.unassigned(t),
            _ => t.being_critiqued(&critiques),
        })
    }

    /// A subtask is at work or being critiqued, or goes on by itself once what it waits for is done.
    /// One that waits for someone to do it does not, nor one that waits for the lead to decide on
    /// issues, nor what depends on either.
    pub fn going_on(&self, st: &RunState) -> bool {
        self.going_on_but(st, |_| false)
    }

    /// `going_on`, taking the subtasks `waits` tells for ones that do not go on by themselves.
    pub(super) fn going_on_but(&self, st: &RunState, waits: impl Fn(&Subtask) -> bool) -> bool {
        let critiques = self.critiques.lock().unwrap();
        if st.subtasks.iter().any(|t| t.being_critiqued(&critiques)) {
            return true;
        }
        let open = || st.subtasks.iter().filter(|t| !t.status().terminal());
        let undecided = |id: &String| {
            let of = |t: &&Subtask| &t.def.id == id && t.status() == SubtaskStatus::Succeeded;
            st.subtasks.iter().find(of).is_some_and(|t| !t.ready_for_others(&critiques))
        };
        let held = |t: &&Subtask| {
            self.unassigned(t)
                || waits(t)
                || (t.status() == SubtaskStatus::Pending && critiques.waits_on(&t.def).iter().any(undecided))
        };
        let mut stuck: HashSet<&str> = open().filter(held).map(|t| t.def.id.as_str()).collect();
        if stuck.is_empty() {
            return open().next().is_some();
        }
        loop {
            let more: Vec<&str> = open()
                .filter(|t| !stuck.contains(t.def.id.as_str()))
                .filter(|t| critiques.waits_on(&t.def).iter().any(|d| stuck.contains(d.as_str())))
                .map(|t| t.def.id.as_str())
                .collect();
            if more.is_empty() {
                return open().any(|t| !stuck.contains(t.def.id.as_str()));
            }
            stuck.extend(more);
        }
    }
}

/// How much member `id` has to do on the board: of someone's clones the one with the least leaves.
fn load(subtasks: &[Subtask], id: &str) -> usize {
    let of = |t: &Subtask| match t.status() {
        s if s.terminal() => 0,
        SubtaskStatus::Running => 2,
        // Broken off with the service, it was at work.
        _ if t.reload.is_some() => 2,
        _ => 1,
    };
    subtasks.iter().filter(|t| t.member == id).map(of).max().unwrap_or(0)
}

/// Those who `left` give back what they were to do: the subtasks put back to wait for someone. One
/// a failed dependency blocks stays blocked, and a critique ends as one nobody handed in: Janus
/// has someone else do the next (`Critiques::next`).
fn put_back(subtasks: &mut [Subtask], left: &[InCrew]) -> Vec<(String, Option<Critique>)> {
    let theirs = |t: &Subtask| left.iter().any(|m| m.id == t.member);
    subtasks
        .iter_mut()
        .filter(|t| theirs(t) && matches!(t.status(), SubtaskStatus::Pending | SubtaskStatus::Running))
        .map(|t| {
            match t.def.critique {
                Some(_) => t.restore(SubtaskPhase::Failed),
                None => t.put_back(),
            }
            (t.def.id.clone(), t.def.critique.clone())
        })
        .collect()
}

fn in_crew(members: &[Member]) -> Vec<InCrew> {
    members.iter().map(|m| InCrew { id: m.id.clone(), name: m.name.clone() }).collect()
}

/// What the log says of a change: who came and left, whose subtasks wait for someone now, and the
/// waits for quota nobody is left in.
fn events_of(
    changed: &CrewChanged,
    back: &[(String, Option<Critique>)],
    over: &[quota::Settled],
) -> Vec<janus_model::record::log::Ev> {
    let mut all = vec![changed.event()];
    all.extend(back.iter().map(|(id, critique)| {
        match critique {
            Some(c) => ev(EventKind::SubtaskFailed, Actor::Janus, format!("{id} 第 {} 轮挑错没有做成", c.round))
                .subtask(id)
                .data(json!({ "error": "做它的人离开了队伍", "critique": c })),
            None => ev(EventKind::SubtaskReopened, Actor::Janus, format!("做 {id} 的人离开了队伍，等负责人另派"))
                .subtask(id)
                .data(json!({ "reason": ReopenReason::MemberLeft.as_str() })),
        }
    }));
    all.extend(over.iter().map(quota::Settled::event));
    all
}

/// What the lead is told of a changed team: who came, as it was told of the others, who left, and
/// the subtasks nobody does now (`open`, by id and title).
fn note_for_lead(joined: &[Member], left: &[Member], open: &[(String, String)], lang: Lang) -> String {
    let mut p = tr!(
        lang,
        "[Janus] 用户改了这个任务的队伍，协作者以下面说的为准。",
        "[Janus] The user changed this run's team; this is who is in it now."
    );
    if !joined.is_empty() {
        let lines = joined.iter().map(|m| member_line(m, lang)).collect::<Vec<_>>().join("\n");
        p.push_str(&tr!(lang, "\n\n新来的协作者：\n{lines}", "\n\nNew collaborators:\n{lines}"));
    }
    if !left.is_empty() {
        let names = left.iter().map(|m| tr!(lang, "{}（{}）", "{} ({})", m.name, m.id)).collect::<Vec<_>>();
        let names = names.join(lang.list_sep());
        p.push_str(&tr!(lang, "\n\n离开的：{names}。不要再派活给他们。", "\n\nLeft: {names}. Do not hand them work."));
    }
    if !open.is_empty() {
        let lines = open.iter().map(|(id, title)| tr!(lang, "- {id}「{title}」", "- {id} \"{title}\""));
        let lines = lines.collect::<Vec<_>>().join("\n");
        p.push_str(&tr!(
            lang,
            "\n\n这些子任务没有人做了，已经停下，等你另派：\n{lines}\n用 janus.retry 带上 member 交给现在的协作者，不需要了就用 janus.cancel 取消。",
            "\n\nNobody does these subtasks now; they are stopped until you hand them on:\n{lines}\nGive each to someone in the team with janus.retry and member, or cancel it with janus.cancel."
        ));
    }
    if !joined.is_empty() {
        p.push_str(lang.pick(
            "\n\n看一下还没做完的工作，把新来的人排进来。",
            "\n\nLook at what is still to be done and bring the new people in.",
        ));
    }
    p
}

impl Runs {
    /// The person changes the team of goal run `id` to `team`: any team while it waits to start;
    /// afterwards anyone but the lead.
    // @project-doc docs/domains/20261031-run_lifecycle.md#crew_change
    pub(super) async fn change_crew(self: &Arc<Self>, id: &str, team: &Team) -> Result<(), Refused> {
        // Nothing brings the run back halfway through.
        let _turn = self.registry.revival(id).await;
        let Some(row) = self.k.db.record(id)? else { return Err(Refused::NotFound) };
        let live = self.run(id);
        let facts = match &live {
            Some(run) => self.live_facts(run),
            None => self.stored_goal_facts(&row),
        };
        facts.allowed(RecordOp::Crew)?;
        if never_started(&row) {
            self.change_waiting_crew(id, team)?;
        } else {
            self.change_working_crew(id, live.as_ref(), team)?;
        }
        self.k.tell(Happened::Relisted(id));
        Ok(())
    }

    /// Run `id` has no members yet: it is set up with `team`, whoever leads it.
    fn change_waiting_crew(&self, id: &str, team: &Team) -> Result<(), Refused> {
        let team = self.library.checked_team(team)?;
        // The run does not leave the queue meanwhile, and one that just did is refused.
        let _turn = self.queue.turn();
        let row = self.k.db.record(id)?.context("run not found")?;
        self.stored_goal_facts(&row).allowed(RecordOp::Crew)?;
        let lang = Lang::of_snapshot(&row.snapshot);
        self.sessions.startable_members(&team, lang)?;
        // A preset deleted since names nobody: everyone in the new team is new.
        let before = match RecordSnapshot::of(&row.snapshot)?.who.map(|who| self.library.crew(&who)) {
            Some(Ok(Crew::Team(team))) => team,
            _ => Team::default(),
        };
        if before == team {
            return Err(janus_session::crew::same_team(self.k.language()).into());
        }
        let new_lead = before.lead != team.lead;
        let mut snapshot = row.snapshot.clone();
        snapshot["who"] = json!(Who::Team(team.clone()));
        if new_lead && let Some(s) = snapshot.as_object_mut() {
            // The model and effort of a chat's agent are its own.
            s.remove("leadPicks");
        }
        self.k.db.set_snapshot(id, LogOwner::Run, &snapshot)?;
        let changed = CrewChanged {
            joined: self.more_in(&before, &team, lang),
            left: self.more_in(&team, &before, lang),
            lead: new_lead.then(|| self.called_now(&team.lead, lang)),
        };
        // Someone's job alone changed: nothing to say of who is in it.
        if changed != CrewChanged::default() {
            self.sessions.record(id, changed.event())?;
        }
        Ok(())
    }

    /// Who `team` has more of than `other`: people not in it, and further clones of those who are.
    fn more_in(&self, other: &Team, team: &Team, lang: Lang) -> Vec<InCrew> {
        let clones = |t: &Team, who: &One| {
            let seat = t.seats.iter().find(|s| s.who == *who)?;
            Some(if seat.who == t.lead { 1 } else { seat.clones.clamp(1, MAX_CLONES) })
        };
        let mut more = vec![];
        for seat in team.people() {
            let (had, has) = (clones(other, &seat.who).unwrap_or(0), clones(team, &seat.who).unwrap_or(0));
            let name = self.called_now(&seat.who, lang);
            more.extend((had + 1..=has).map(|k| InCrew {
                id: seat.who.id().to_string(),
                name: if has == 1 { name.clone() } else { format!("{name} #{k}") },
            }));
        }
        more
    }

    /// What `one` is called now in a run in `lang`; the id of someone deleted.
    fn called_now(&self, one: &One, lang: Lang) -> String {
        self.library.who_name(&one.clone().into(), lang).unwrap_or_else(|_| one.id().to_string())
    }

    /// Run `id` has its members (`live` when the service holds it): who stays keeps what they are
    /// and do, the lead among them.
    fn change_working_crew(self: &Arc<Self>, id: &str, live: Option<&Arc<Run>>, team: &Team) -> Result<(), Refused> {
        let lang = self.k.language();
        let _one_at_a_time = self.sessions.changing_members();
        // Read again under that turn: a member may just have moved to another Agent.
        let row = self.k.db.record(id)?.context("run not found")?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let everyone = snapshot.members();
        let lead = everyone.iter().find(|m| m.lead).context("no lead")?;
        if !lead.is(&team.lead) {
            let name = &lead.name;
            return Err(Refused::Invalid(anyhow!(tr!(
                lang,
                "任务已经开始，负责人还是「{name}」，不能换：计划和看板都在他的会话里。可以加人、减人或改分身数",
                "This run has started, so “{name}” stays its lead: the plan and the board are in their session. You can add or remove people, or change how many of them work at once"
            ))));
        }
        let team = self.library.checked_team(team)?;
        let mut stored = match live {
            Some(_) => vec![],
            None => restored_board(&self.k.db.events(id, 0)?)?,
        };
        let new = {
            let st = live.map(|run| run.hub.st.lock().unwrap());
            let board = st.as_ref().map_or(&stored, |st| &st.subtasks);
            self.sessions.recrew(everyone, &team, snapshot.language, |m| load(board, m))?
        };
        self.sessions.bundle_members(&RecordKind::Goal.dirs(&self.k.cfg.layout, id), &new.joined, snapshot.language)?;
        let mut kept = row.snapshot.clone();
        kept["members"] = json!(new.everyone);
        kept["who"] = json!(Who::Team(team.clone()));
        kept["team"] = json!(self.team_called(&team)?);
        let changed = CrewChanged { joined: in_crew(&new.joined), left: in_crew(&new.left), lead: None };
        let titles = |open: Vec<&Subtask>| open.iter().map(|t| (t.def.id.clone(), t.def.title.clone())).collect();
        let Some(run) = live else {
            let back = put_back(&mut stored, &changed.left);
            let over = quota::leave(&mut quota::open(&self.k.db.events(id, 0)?), &changed.left);
            self.k.db.set_snapshot(id, LogOwner::Run, &kept)?;
            for e in events_of(&changed, &back, &over) {
                self.sessions.record(id, e)?;
            }
            let here = |t: &Subtask| new.everyone.iter().any(|m| m.id == t.member && !m.left);
            let open: Vec<(String, String)> =
                titles(stored.iter().filter(|t| !t.status().terminal() && !here(t)).collect());
            let note = note_for_lead(&new.joined, &new.left, &open, snapshot.language);
            // Its next session takes it with whatever else was left for it.
            return Ok(self.sessions.record_message(id, Actor::Janus, "lead", &note)?);
        };
        let on_branch = self.result_brought(id, run.worktree.is_some());
        let (conns, open): (Vec<Arc<AcpConn>>, Vec<(String, String)>) = {
            // Changed and recorded under one lock: the scheduler hands nobody work the log does not
            // have in the team, and what one who left had open is not settled in between.
            let mut st = run.hub.st.lock().unwrap();
            facts_in(&st, on_branch).allowed(RecordOp::Crew)?;
            self.k.db.set_snapshot(id, LogOwner::Run, &kept)?;
            run.hub.set_members(new.everyone.iter().cloned().map(Arc::new).collect());
            let back = put_back(&mut st.subtasks, &changed.left);
            let over = quota::leave(&mut st.quota, &changed.left);
            for e in events_of(&changed, &back, &over) {
                self.sessions.emit(run, e);
            }
            let conns = back.iter().filter_map(|(id, _)| st.sessions.remove(&SessionKey::subtask(id))).map(|s| s.conn);
            let conns = conns.collect();
            (conns, titles(st.subtasks.iter().filter(|t| run.unassigned(t)).collect()))
        };
        for conn in conns {
            tokio::spawn(async move { conn.kill().await });
        }
        self.tell_lead(run, &note_for_lead(&new.joined, &new.left, &open, run.hub.lang));
        self.go_on_after_quota(run);
        self.ensure_driver(run);
        Ok(())
    }

    /// Something about the run changed that its lead goes by: an open session hears of it. A lead
    /// resting after a delivery reads it with the person's next message: it is nothing to open a
    /// turn for.
    pub(super) fn tell_lead(&self, run: &Run, text: &str) {
        let resting = {
            let st = run.hub.st.lock().unwrap();
            st.status == RecordStatus::Delivered && !st.main.in_turn()
        };
        let m = self.sessions.post_message(run, Sender::Janus, "lead", "", text, &[]);
        if resting {
            return self.sessions.leave_note(run, "lead", m);
        }
        if let Err(err) = self.sessions.send_steer(run, SendTo::LEAD, Steer::Message(m)) {
            janus_base::config::log(format!("run {}: could not tell the lead what changed: {err:#}", run.hub.id));
        }
    }
}
