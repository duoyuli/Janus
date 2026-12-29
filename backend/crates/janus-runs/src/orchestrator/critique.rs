//! Before a round is delivered: what the lead left on the board undone is told to it once, and
//! what the team changed is looked at by someone else, twice at most, and what they find is fixed
//! (`run::critique`). Janus arranges it: who looks, what goes back to whom, and when it stops.
//! What each round is told and how it hands in is an attempt like any other (`attempts::critique`).

use super::lifecycle::round_subtasks;
use super::*;
use crate::crew::as_goal;
use janus_agents::kinds::{AgentKind, NativeWait};
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::run::critique::{Critique, Critiques, Scope, Step, Summary};
use janus_model::run::issues::{Issue, IssueKind};
use janus_model::run::subtasks::{MAX_ATTEMPTS, owns_clashes, upstream_of};
use janus_model::run::traces::Actor as Editor;
use janus_model::session::delivery::PromptChannel;

/// What a subtask of the round leaves undone, as the board has it.
enum Undone {
    /// It failed, and nobody retried or cancelled it.
    Failed,
    /// It waits for someone to do it: whoever was to left the team.
    Nobody,
    /// It waits for `target`, whose critique stopped with issues left to fix.
    Waits { target: String },
    /// Its work is to follow the fix of `issue`, which `by` made after it could go along.
    Follows { issue: String, by: String },
}

impl Undone {
    fn of(run: &Run, st: &RunState, critiques: &Critiques, t: &Subtask) -> Option<Undone> {
        if run.unassigned(t) {
            return Some(Undone::Nobody);
        }
        match t.status() {
            SubtaskStatus::Failed if t.def.critique.is_none() => Some(Undone::Failed),
            SubtaskStatus::Pending => {
                let held = |id: &&String| {
                    st.subtasks.iter().any(|x| {
                        x.def.id == **id && x.status() == SubtaskStatus::Succeeded && !x.ready_for_others(critiques)
                    })
                };
                critiques.waits_on(&t.def).iter().find(held).map(|target| Undone::Waits { target: target.clone() })
            }
            _ => None,
        }
    }
}

/// Someone in the team who could critique the work.
struct Candidate {
    id: String,
    kind: AgentKind,
    lead: bool,
    /// It did some of the work.
    worked: bool,
    out_of_quota: bool,
    /// Critiques of this round it failed to hand in.
    failed: usize,
    /// It is on another subtask now.
    busy: bool,
    /// Critiques of this round it was given.
    given: usize,
}

/// Who critiques work done on agents of kinds `did`: someone who did none of it, on another kind of
/// agent if there is one; else someone who did. Whoever failed to hand one in, or is out of quota,
/// comes last. With who it is, whether it runs on a kind that did the work.
fn pick<'a>(candidates: &'a [Candidate], did: &[AgentKind]) -> Option<(&'a Candidate, bool)> {
    let same = |c: &Candidate| did.contains(&c.kind);
    let c = candidates
        .iter()
        .min_by_key(|c| (c.out_of_quota, c.failed, c.worked, !c.worked && same(c), c.lead, c.busy, c.given))?;
    Some((c, same(c)))
}

impl Runs {
    /// Deliver `run`'s round once nothing more comes of it: what the lead left undone was told to
    /// it, and what the team changed was critiqued and what was found was fixed. Returns
    /// whether it delivered. The scheduler and a round after delivery both come here; recovering a
    /// delivery does not.
    // @project-doc docs/domains/20261223-runs.md#delivery
    pub fn deliver_once_sound(&self, run: &Run) -> bool {
        if self.hold_for_critique(run) {
            return false;
        }
        self.deliver(run);
        true
    }

    /// Start what comes before the delivery of `run`'s round, if anything does: `false` when it can be
    /// delivered. A lead whose session is gone for good, or whose turn the person ended, is asked nothing.
    fn hold_for_critique(&self, run: &Run) -> bool {
        {
            let st = run.hub.st.lock().unwrap();
            if st.main.sid().is_none() && !st.lead.comes_back() {
                return false;
            }
        }
        let since = self.last_delivery_seq(&run.hub.id);
        let Some(this_round) =
            janus_base::config::logged(self.k.db.events(&run.hub.id, since), "reading the round before delivery")
        else {
            return false;
        };
        if ended_by_person(as_goal(&this_round)) {
            return false;
        }
        let first = !this_round.iter().any(|e| e.kind() == EventKind::RunDeliveryHeld);
        let results = if reported_too_early(run, &this_round) {
            // It is reading the board right now: look again once it has.
            if run.hub.st.lock().unwrap().lead.waits > 0 {
                return true;
            }
            Some(self.results_words(run))
        } else {
            None
        };
        if self.tell_undone(run, since, first, results.as_deref()) {
            return true;
        }
        if let Some(results) = results {
            let text = tr!(
                run.hub.lang,
                "[Janus] {results}\n上一轮的回复写在这些结果之前，没有交付。看过结果再决定：还要派活就接着派；没有别的事，这一轮的最后一条回复就写交付报告，按负责人说明里交付的格式写。",
                "[Janus] {results}\nThe reply of your last turn was written before these results and was not delivered. Decide with them in hand: hand out more work if it is needed; if nothing else is, make the last reply of this turn the delivery report, in the delivery format of your brief."
            );
            self.hold_for_lead(run, &text);
            return true;
        }
        let files = self.files_print(run);
        let changed = self.changed(run, &files, since);
        let step = {
            let critiques = run.critiques.lock().unwrap();
            if !changed && critiques.last(None).is_none() {
                return false;
            }
            critiques.next(None, &files)
        };
        if step != Step::Done {
            self.take_step(run, None, step, &files);
        }
        step != Step::Done
    }

    /// That the subtasks the lead left at work have all ended, with what the board has since it last looked.
    fn results_words(&self, run: &Run) -> String {
        let lang = run.hub.lang;
        let cursor = run.hub.st.lock().unwrap().lead.cursor;
        let mut words = lang
            .pick(
                "你结束上一轮时还没做完的子任务，现在都有了结果。",
                "The subtasks still open when you ended your last turn have all come to a result.",
            )
            .to_string();
        if let Some((entries, _)) = self.take_entries(run, cursor, cursor, |_| true) {
            words.push_str(&tr!(lang, "看板上的新消息：\n{entries}", " New on the board:\n{entries}"));
        }
        words
    }

    /// The critiques the lead asked for one subtask's work go on: a round starts, or what it left
    /// goes back, as the scheduler comes by.
    pub(super) fn critique_subtasks(&self, run: &Run) {
        let steps: Vec<(String, Step)> = {
            let st = run.hub.st.lock().unwrap();
            let critiques = run.critiques.lock().unwrap();
            st.subtasks
                .iter()
                .filter(|t| t.being_critiqued(&critiques))
                .map(|t| (t.def.id.clone(), critiques.next(Some(&t.def.id), "")))
                .collect()
        };
        for (target, step) in steps {
            self.take_step(run, Some(&target), step, "");
        }
    }

    /// Do what comes next in `scope`, whose files are `files` now.
    fn take_step(&self, run: &Run, scope: Scope<'_>, step: Step, files: &str) {
        match step {
            Step::Critique(round) => self.open_critique(run, scope, round),
            Step::SendBack => self.send_back(run, scope),
            Step::Settle => self.conclude_again(run, files),
            Step::Wait | Step::Done => {}
        }
    }

    /// Whether `run`'s result changed since its last delivery, at `since`, its files being `files` now.
    pub(super) fn changed(&self, run: &Run, files: &str, since: i64) -> bool {
        let touched = !run.hub.st.lock().unwrap().traces.edited_since(since).is_empty();
        let critiques = run.critiques.lock().unwrap();
        critiques.changed(files, || self.files_at_start(run, files, touched))
    }

    /// What a delivery says of the critiques: the issues still open with the known gaps, and how the
    /// result was looked at, nothing for one that did not change and nobody looked at.
    pub(super) fn critiqued(&self, run: &Run, files: &str, since: i64) -> (Vec<Issue>, Option<Summary>) {
        let changed = self.changed(run, files, since);
        let critiques = run.critiques.lock().unwrap();
        let summary = critiques.summary(files, changed);
        let looked_at = summary.rounds > 0 || summary.missing.is_some();
        (critiques.delivered_with_it(), looked_at.then_some(summary))
    }

    /// What the files of `run`'s working directory are now, in a line: equal for equal files.
    /// Recorded as `outcome` in `run.created`, `critique.opened` and `run.delivered`, which
    /// `Critiques` compares to tell whether the work changed. In the person's folder only the run's own
    /// files count.
    pub(crate) fn files_print(&self, run: &Run) -> String {
        if let Some(direct) = &run.direct {
            self.look(run, false);
            return own_print(run, direct);
        }
        let edited = run.hub.st.lock().unwrap().traces.edited_since(0);
        let edited = edited.iter().map(|p| p.as_str().to_string()).collect();
        janus_base::files::print(run.tree.root(), run.git, &edited)
    }

    /// The files' print (`files_print`) as `run`'s round started, when no event recorded it: in Git
    /// from the commit it started at, or where its result was last merged. Outside Git nothing
    /// says, so they count as they are now (`files`) unless somebody is on record as having changed
    /// some since (`touched`).
    fn files_at_start(&self, run: &Run, files: &str, touched: bool) -> String {
        if run.direct.is_some() {
            return print_of(&[]);
        }
        if run.git {
            let merged = janus_base::config::logged(self.last_merged(&run.hub.id), "reading the last merge").flatten();
            let commit = merged.unwrap_or_else(|| run.base_ref.clone());
            return janus_base::files::print_of_commit(&run.hub.workdir, &commit).unwrap_or_default();
        }
        if touched { String::new() } else { files.to_string() }
    }

    /// Put on record which of the issues somebody was given to fix have had the work changed since,
    /// with nobody looking at it again (`Critiques::reworked`): before someone does, or before the
    /// lead or the person reads what is left. The files are `files` now.
    pub(super) fn note_reworked(&self, run: &Run, files: &str) {
        let ids = {
            let st = run.hub.st.lock().unwrap();
            let critic = |e: &Editor| match e {
                Editor::Lead => false,
                Editor::Subtask(id) => st.subtasks.iter().any(|t| t.def.id == *id && t.def.critique.is_some()),
            };
            let editors = |since| st.traces.editors_since(since).into_iter().filter(|e| !critic(e)).collect();
            run.critiques.lock().unwrap().reworked(files, editors)
        };
        if !ids.is_empty() {
            let title = format!("{} 已经改过，还没有人再确认", ids.join("、"));
            self.sessions.emit(run, ev(EventKind::IssueReworked, Actor::Janus, title).data(json!({ "issues": ids })));
        }
    }

    /// Put round `round` of `scope`'s critique on the board, for whoever `pick` chooses.
    fn open_critique(&self, run: &Run, scope: Scope<'_>, round: i64) {
        // What it reads of the whole result is saved as the delivery would list it.
        if scope.is_none() {
            self.run_changes_after_turn(run);
        }
        let files = self.files_print(run);
        self.note_reworked(run, &files);
        let _one_at_a_time = run.orchestrating.lock().unwrap();
        let Some((member, same_kind)) = self.pick_critic(run, scope) else { return };
        let lang = run.hub.lang;
        let id = {
            let st = run.hub.st.lock().unwrap();
            let taken = |id: &str| st.subtasks.iter().any(|t| t.def.id == id);
            (1..).map(|n| format!("C{n}")).find(|id| !taken(id)).unwrap_or_default()
        };
        let title = match scope {
            Some(target) => tr!(lang, "{target} 第 {round} 轮挑错", "Critique of {target}, round {round}"),
            None => tr!(lang, "第 {round} 轮挑错", "Critique, round {round}"),
        };
        let def = SubtaskDef {
            id: id.clone(),
            title,
            description: lang
                .pick("找出成果哪里不对，只检查不改。", "Find what is wrong with the work; change nothing.")
                .into(),
            deps: vec![],
            accept: vec![],
            member: member.clone(),
            max_attempts: MAX_ATTEMPTS,
            owns: vec![],
            continues: None,
            critiqued: false,
            critique: Some(Critique { round, target: scope.map(str::to_owned) }),
        };
        // On record first, as an orchestration is: a restart rebuilds the board from it.
        let opened = ev(
            EventKind::CritiqueOpened,
            Actor::Janus,
            format!("安排 {} 做{}（{id}）", run.hub.member_name(&member), def.title),
        );
        let changed = self.changed_before(run, scope);
        let data = json!({ "subtasks": [def], "outcome": files, "sameKind": same_kind, "changed": changed });
        if self.sessions.emit_kept(run, opened.data(data)).is_none() {
            return;
        }
        run.hub.st.lock().unwrap().subtasks.push(Subtask::new(def, member));
        run.wake.notify_one();
    }

    /// The files edited since the round of `scope` before the one about to open, or since the last
    /// delivery: for one subtask's work, those it edited.
    fn changed_before(&self, run: &Run, scope: Scope<'_>) -> Vec<String> {
        let last = run.critiques.lock().unwrap().last_opened(scope);
        let since = last.unwrap_or_else(|| self.last_delivery_seq(&run.hub.id));
        let st = run.hub.st.lock().unwrap();
        let mut changed = st.traces.edited_since(since);
        if let Some(target) = scope {
            let own = st.traces.files(target);
            changed.retain(|p| own.contains(p));
        }
        run.tree.all_said(&changed)
    }

    /// Who critiques `scope` next, and whether that is the kind of agent that did the work. Only
    /// from the team: another Agent would spend a quota, and send the work to a provider, that the
    /// person did not choose.
    fn pick_critic(&self, run: &Run, scope: Scope<'_>) -> Option<(String, bool)> {
        let since = self.last_delivery_seq(&run.hub.id);
        let kinds = [
            EventKind::AttemptStarted,
            EventKind::ArtifactPublished,
            EventKind::CritiqueOpened,
            EventKind::SubtaskFailed,
        ];
        let events =
            janus_base::config::logged(self.k.db.events_of_kinds(&run.hub.id, &kinds), "reading who did the work")
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e.seq > since)
                .collect::<Vec<_>>();
        let st = run.hub.st.lock().unwrap();
        let of = |id: &str| st.subtasks.iter().find(|t| t.def.id == id);
        let mut did: HashSet<String> = match scope {
            Some(target) => of(target).map(|t| t.member.clone()).into_iter().collect(),
            None => events
                .iter()
                .filter(|e| e.kind() == EventKind::AttemptStarted)
                .filter(|e| e.subtask.as_deref().and_then(of).is_some_and(|t| t.def.critique.is_none()))
                .filter_map(|e| Some(e.to()?.as_str().to_string()))
                .collect(),
        };
        let lead_published = || events.iter().any(Event::published_work);
        if scope.is_none() && (did.is_empty() || !st.traces.lead_edited_since(since).is_empty() || lead_published()) {
            did.insert(Actor::Lead.as_str().to_string());
        }
        let everyone = run.hub.everyone();
        let did_on: Vec<AgentKind> = everyone.iter().filter(|m| did.contains(&m.id)).map(|m| m.kind).collect();
        let stopped = run.out_of_quota(&st);
        let given: Vec<&Subtask> = events
            .iter()
            .filter(|e| e.kind() == EventKind::CritiqueOpened)
            .filter_map(|e| of(e.data.as_ref()?["subtasks"][0]["id"].as_str()?))
            .collect();
        let candidates: Vec<Candidate> = run
            .hub
            .members()
            .iter()
            .map(|m| Candidate {
                id: m.id.clone(),
                kind: m.kind,
                lead: m.lead,
                worked: did.contains(&m.id),
                out_of_quota: stopped.contains(&m.id),
                failed: given.iter().filter(|t| t.member == m.id && t.status() == SubtaskStatus::Failed).count(),
                busy: st.subtasks.iter().any(|t| t.member == m.id && !t.status().terminal()),
                given: given.iter().filter(|t| t.member == m.id).count(),
            })
            .collect();
        pick(&candidates, &did_on).map(|(c, same)| (c.id.clone(), same))
    }

    /// What the last critique of `scope` wants fixed goes to whoever is to fix it: the assignee it
    /// named, or whoever did the work, back into their own session; the rest to the lead. Those
    /// whose work has to follow a fix go back with it, and start once it is made.
    fn send_back(&self, run: &Run, scope: Scope<'_>) {
        let (critique, issues) = left(run, scope);
        let mut back: Vec<Back> = vec![];
        let mut for_lead: Vec<String> = vec![];
        // Whose work should follow a fix and cannot go back with it.
        let mut unsent: Vec<(String, String)> = vec![];
        {
            let st = run.hub.st.lock().unwrap();
            for i in &issues {
                let fixer = [i.fix_by.as_deref(), i.subtask.as_deref()].into_iter().flatten();
                match fixer.into_iter().find(|id| goes_back(run, &st, id, &back)) {
                    None => for_lead.push(i.id.clone()),
                    Some(id) => {
                        Back::of(&mut back, id).issues.push(i.id.clone());
                        for a in &i.affects {
                            if a == id {
                                continue;
                            }
                            // One already waiting on whom it is to follow cannot be waited on in turn.
                            if waits(&back, id, a) || !goes_back(run, &st, a, &back) {
                                unsent.push((a.clone(), i.id.clone()));
                                continue;
                            }
                            let b = Back::of(&mut back, a);
                            b.follows.push(i.id.clone());
                            b.after.push(id.to_string());
                        }
                    }
                }
            }
            in_turn(&st, &mut back);
        }
        for Back { subtask: id, issues: own, follows, .. } in &back {
            let ids = [own.as_slice(), follows].concat();
            let why = run.why_back(&critique, &ids);
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskReopened, Actor::Janus, format!("{critique} 要求改的发回 {id}：{why}"))
                    .subtask(id)
                    .data(json!({ "reason": ReopenReason::Issues.as_str(), "issues": ids, "critique": critique })),
            );
        }
        // A lead still at work on the goal finds its own on the board; one that has ended its turn
        // is told.
        let tell = !for_lead.is_empty() && scope.is_none();
        let last = !run.critiques.lock().unwrap().another(scope);
        let mut data = json!({
            "critique": critique, "lead": for_lead, "asMessage": tell, "last": last,
            "subtasks": back.iter().map(Back::data).collect::<Vec<_>>(),
        });
        if !unsent.is_empty() {
            let unsent = unsent.iter().map(|(subtask, issue)| json!({ "subtask": subtask, "issue": issue }));
            data["unsent"] = unsent.collect();
        }
        let title = format!("{critique} 要求改的交给做的人：{}", run.why_back(&critique, &ids_of(&issues)));
        self.sessions.emit(run, ev(EventKind::IssueSentBack, Actor::Janus, title).to(Actor::Lead).data(data.clone()));
        // Free to start once it is on record who has what: that says what each waits for.
        for b in back {
            let mut st = run.hub.st.lock().unwrap();
            if let Some(t) = Run::subtask_mut(&mut st, &b.subtask).filter(|t| t.status() == SubtaskStatus::Succeeded) {
                t.reopen(Reopen::Issues { ids: [b.issues, b.follows].concat() });
            }
        }
        if tell {
            let words = [run.for_lead_words(&data), run.sent_back_words(&data), run.unsent_words(&data)];
            let words = words.into_iter().flatten().collect::<Vec<_>>().join("\n");
            let next = match last {
                true => run.hub.lang.pick(
                    "这一轮结束后就交付，不再挑错。",
                    "Janus delivers when this turn ends; it is not critiqued again.",
                ),
                false => run.hub.lang.pick(
                    "这一轮结束后，Janus 再请人核对最后一次，然后交付。",
                    "When this turn ends, Janus has it checked one last time, then delivers.",
                ),
            };
            self.tell_before_delivery(run, &words, next);
        }
        run.wake.notify_one();
    }

    /// A subtask about to go back to work on issues of which none is left to fix keeps its result: the
    /// lead declined them, whoever it was to follow changed nothing, or an earlier Janus sent it back
    /// for gaps nobody asked to have closed. One already at work on them is let finish.
    pub(super) fn call_off_moot_rework(&self, run: &Run) {
        let off: Vec<(String, Vec<String>, Option<String>)> = {
            let mut st = run.hub.st.lock().unwrap();
            let critiques = run.critiques.lock().unwrap();
            let waits = |t: &&mut Subtask| matches!(t.status(), SubtaskStatus::Pending | SubtaskStatus::Blocked);
            st.subtasks
                .iter_mut()
                .filter(waits)
                .filter_map(|t| {
                    let Some(Reopen::Issues { ids }) = &t.reopen else { return None };
                    let ids = Some(ids.clone()).filter(|ids| critiques.moot(&t.def.id, ids))?;
                    t.keep_result();
                    Some((t.def.id.clone(), ids, t.result.clone()))
                })
                .collect()
        };
        for (id, ids, result) in off {
            let data = json!({ "summary": result.unwrap_or_default(), "issues": [], "unchanged": ids, "kept": true });
            let title = format!("{id} 没有要改的了，保留原来的结果");
            let done = ev(EventKind::SubtaskSucceeded, Actor::Janus, title).subtask(&id).data(data);
            let seq = self.sessions.emit(run, done);
            if let Some(t) = Run::subtask_mut(&mut run.hub.st.lock().unwrap(), &id) {
                t.success_recorded(seq);
            }
        }
    }

    /// The rounds are over and changed the work since the lead wrote its conclusion: it writes it
    /// again, given the facts alone.
    fn conclude_again(&self, run: &Run, files: &str) {
        self.note_reworked(run, files);
        let lang = run.hub.lang;
        let (critique, since, open) = {
            let critiques = run.critiques.lock().unwrap();
            let left = critiques.delivered_with_it();
            let open: Vec<String> = left.iter().filter(|i| i.wrong()).map(|i| i.line_for_lead(lang)).collect();
            (critiques.last(None).unwrap_or_default().to_string(), critiques.concluded_at(), open)
        };
        let changed = run.tree.all_said(&run.hub.st.lock().unwrap().traces.edited_since(since));
        self.sessions.emit(
            run,
            ev(EventKind::CritiqueSettled, Actor::Janus, "挑错结束，负责人按改过的成果重写结论")
                .to(Actor::Lead)
                .data(json!({ "critique": critique })),
        );
        let changed = match changed.is_empty() {
            true => lang
                .pick("没有逐个文件的记录，看工作目录里的现状", "no file-by-file record; look at what is there now")
                .into(),
            false => changed.join(lang.list_sep()),
        };
        let open = match open.is_empty() {
            true => lang.pick("没有还没解决的问题。", "No issue is left unresolved.").to_string(),
            false => {
                let open = open.join("\n");
                tr!(
                    lang,
                    "还没解决的问题，Janus 会原样列给用户：\n{open}",
                    "Issues still unresolved, which Janus lists for the user as they are:\n{open}"
                )
            }
        };
        self.tell_before_delivery(
            run,
            &tr!(
                lang,
                "挑错结束了，成果在你上次写交付报告之后又改过。\n改过的文件：{changed}\n{open}\n内容过时了的，发布过的 Artifact 也跟着更新。除此以外不要再改成果，改了也没有人再看。",
                "The critique is over, and the result changed after you last wrote your delivery report.\nFiles changed: {changed}\n{open}\nBring any artifact you published up to date too, if it no longer matches. Change nothing else in the result: nobody looks at it again."
            ),
            lang.pick("这一轮结束后就交付。", "Janus delivers when this turn ends."),
        );
    }

    /// Tell the lead `words`, which its round waits on, and what comes once it has answered (`next`):
    /// the last reply of the turn that answers is the report. A session that ended meanwhile is opened again
    /// for it (`Runs::follow_lead`).
    fn tell_before_delivery(&self, run: &Run, words: &str, next: &str) {
        let text = tr!(
            run.hub.lang,
            "[Janus] {words}\n{next}这一轮的最后一条回复是交付报告，按负责人说明里交付的格式写，说的是现在的成果。",
            "[Janus] {words}\n{next} The last reply of this turn is the delivery report, in the delivery format of your brief, about the result as it is now."
        );
        self.hold_for_lead(run, &text);
    }

    /// Send the lead `text`, with the delivery waiting for the turn that answers it.
    fn hold_for_lead(&self, run: &Run, text: &str) {
        // Held before the lead hears, so the scheduler does not deliver ahead of its answer.
        run.hub.st.lock().unwrap().lead.told();
        let m = self.sessions.post_message(run, Sender::Janus, "lead", "", text, &[]);
        if let Err(err) = self.sessions.send_steer(run, janus_session::SendTo::LEAD, Steer::Message(m)) {
            janus_base::config::log(format!("run {}: could not tell the lead before delivery: {err:#}", run.hub.id));
        }
    }

    /// Tell the lead what its round leaves undone (`run.delivery_held`): what failed or waits, once a round
    /// (`first`), and each piece of work that is to follow a fix once that is made. Returns
    /// whether there was anything. Where Janus commits the result, the work not on the branch yet counts, since the
    /// last merge-back: what an earlier delivery held off the branch still holds this one
    /// (`unfinished_to_bring`), and the lead hears it. `results`, what else it has to hear, goes along.
    fn tell_undone(&self, run: &Run, since: i64, first: bool, results: Option<&str>) -> bool {
        let undone = |st: &RunState, critiques: &Critiques| -> Vec<(String, String, Undone)> {
            let named = |t: &Subtask, u| (t.def.id.clone(), t.def.title.clone(), u);
            let mut all: Vec<_> = match first {
                true => st.subtasks.iter().filter_map(|t| Some(named(t, Undone::of(run, st, critiques, t)?))).collect(),
                false => vec![],
            };
            all.extend(critiques.owed().filter_map(|o| {
                let t = st.subtasks.iter().find(|t| t.def.id == o.subtask)?;
                Some(named(t, Undone::Follows { issue: o.issue.clone(), by: o.by.clone() }))
            }));
            all
        };
        let mut left = {
            let st = run.hub.st.lock().unwrap();
            undone(&st, &run.critiques.lock().unwrap())
        };
        if left.is_empty() {
            return false;
        }
        let from = match run.commits() {
            true => self.last_brought_seq(run).min(since),
            false => since,
        };
        let Some(events) =
            janus_base::config::logged(self.k.db.events(&run.hub.id, from), "reading the round before delivery")
        else {
            return false;
        };
        let round = round_subtasks(&events, from);
        left.retain(|(id, _, u)| {
            round.contains(id.as_str()) || matches!(u, Undone::Waits { .. } | Undone::Follows { .. })
        });
        if left.is_empty() {
            return false;
        }
        let lang = run.hub.lang;
        let line = |(id, name, u): &(String, String, Undone)| match u {
            Undone::Failed => tr!(lang, "- {id}「{name}」：失败了", "- {id} \"{name}\": failed"),
            Undone::Nobody => tr!(
                lang,
                "- {id}「{name}」：没有人做，用 janus.retry 带上 member 另派，或者取消",
                "- {id} \"{name}\": nobody does it; give it to someone with janus.retry and member, or cancel it"
            ),
            Undone::Waits { target } => tr!(
                lang,
                "- {id}「{name}」：没有开始，在等 {target} 的问题解决，或者你用 janus.issues 写明不改",
                "- {id} \"{name}\": not started; it waits for {target}'s issues to be resolved, or for you to say with janus.issues why they stay"
            ),
            Undone::Follows { issue, by } => tr!(
                lang,
                "- {id}「{name}」：{by} 已经改好 {issue}，它的成果也受影响，还没有跟着改；用 janus.retry 安排，note 里写明 {by} 改了什么",
                "- {id} \"{name}\": {by} has fixed {issue}, which affects its work too, and it has not followed yet; have it done with janus.retry, saying in note what {by} changed"
            ),
        };
        let lines = left.iter().map(line).collect::<Vec<_>>().join("\n");
        let (work, merge) = match run.commits() {
            true => (
                tr!(lang, "还没放进用户分支的工作里", "The work not on the user's branch yet leaves"),
                tr!(
                    lang,
                    "结果不会放进用户的分支，等用户看过再决定，",
                    "keeps the result off the user's branch until they have looked at it, and "
                ),
            ),
            false => (tr!(lang, "这一轮", "This round leaves"), String::new()),
        };
        let mut text = tr!(
            lang,
            "[Janus] 交付前核对：{work}下面这些还没有处理。\n{lines}\n现在交付，{merge}它们会原样列给用户。同一件事只提醒这一次。这一轮的最后一条回复是交付报告，按负责人说明里交付的格式写。",
            "[Janus] Before delivery: {work} these undone.\n{lines}\nDelivering now {merge}lists them for the user as they are. Janus tells you of each only this once. The last reply of this turn is the delivery report, in the delivery format of your brief."
        );
        if let Some(results) = results {
            text.push_str("\n\n");
            text.push_str(results);
        }
        let mut ids: Vec<&str> = vec![];
        for (id, ..) in &left {
            if !ids.contains(&id.as_str()) {
                ids.push(id);
            }
        }
        let follows: Vec<Value> = left
            .iter()
            .filter_map(|(id, _, u)| match u {
                Undone::Follows { issue, .. } => Some(json!({ "subtask": id, "issue": issue })),
                _ => None,
            })
            .collect();
        let mut data = json!({ "subtasks": ids });
        if !follows.is_empty() {
            data["follows"] = json!(follows);
        }
        self.sessions.emit(
            run,
            ev(
                EventKind::RunDeliveryHeld,
                Actor::Janus,
                format!("交付前把这一轮没处理的事告诉负责人：{}", ids.join("、")),
            )
            .to(Actor::Lead)
            .data(data),
        );
        self.hold_for_lead(run, &text);
        true
    }
}

/// The print of the files `run` ever changed in the person's folder itself that are not as it found them,
/// each with what it holds: the same before and after they are committed, and whatever the person does
/// to other files.
fn own_print(run: &Run, direct: &Direct) -> String {
    let changed = run.tree.changed(&run.base_ref);
    let own = direct.files();
    let held: Vec<(String, String)> = changed
        .iter()
        .filter(|p| own.ever(p.as_str()))
        .map(|p| (p.as_str().to_string(), janus_base::files::state_of(&direct.repo, p.as_str())))
        .collect();
    print_of(&held)
}

fn print_of(files: &[(String, String)]) -> String {
    let mut hash = Sha256::new();
    for (path, holds) in files {
        hash.update(format!("{path}\0{holds}\0"));
    }
    format!("own:{}", janus_base::util::hex(&hash.finalize()))
}

/// The last critique of `scope`, and what it left that goes back to be fixed.
fn left(run: &Run, scope: Scope<'_>) -> (String, Vec<Issue>) {
    let critiques = run.critiques.lock().unwrap();
    (critiques.last(scope).unwrap_or_default().to_string(), critiques.to_send(scope).cloned().collect())
}

fn ids_of(issues: &[Issue]) -> Vec<String> {
    issues.iter().map(|i| i.id.clone()).collect()
}

/// A subtask that goes back: the issues it fixes, those somebody else fixes and it follows, and who
/// it starts after: they do, or they change files it owns too.
#[derive(Default)]
struct Back {
    subtask: String,
    issues: Vec<String>,
    follows: Vec<String>,
    after: Vec<String>,
}

impl Back {
    fn of<'a>(all: &'a mut Vec<Back>, id: &str) -> &'a mut Back {
        let at = all.iter().position(|b| b.subtask == id).unwrap_or_else(|| {
            all.push(Back { subtask: id.to_string(), ..Default::default() });
            all.len() - 1
        });
        &mut all[at]
    }

    fn data(&self) -> Value {
        let mut d = json!({ "subtask": self.subtask, "issues": self.issues });
        if !self.follows.is_empty() {
            d["follows"] = json!(self.follows);
        }
        if !self.after.is_empty() {
            d["after"] = json!(self.after);
        }
        d
    }
}

/// Whether `id` starts only after `on`, directly or through others that go back too.
fn waits(back: &[Back], id: &str, on: &str) -> bool {
    let after = back.iter().filter(|b| b.subtask == id).flat_map(|b| &b.after);
    after.into_iter().any(|a| a == on || waits(back, a, on))
}

/// Those that go back and own a file in common work one after the other, in the order the lead gave them:
/// `goes_back` lets no two be that are in none. Only by what they own: ordered by the files they
/// edited, several could wait on each other and none would start.
fn in_turn(st: &RunState, back: &mut [Back]) {
    let defs: Vec<&SubtaskDef> =
        st.subtasks.iter().map(|t| &t.def).filter(|d| back.iter().any(|b| b.subtask == d.id)).collect();
    let deps: HashMap<&str, &[String]> =
        st.subtasks.iter().map(|x| (x.def.id.as_str(), x.def.deps.as_slice())).collect();
    let all: HashSet<&str> = defs.iter().map(|d| d.id.as_str()).collect();
    for (a, b, _) in owns_clashes(&defs, &all, &HashMap::new()) {
        let (first, then) = if upstream_of(b, &deps).contains(a) { (a, b) } else { (b, a) };
        // Following a fix may have them in the other order already.
        if waits(back, first, then) || waits(back, then, first) {
            continue;
        }
        if let Some(b) = back.iter_mut().find(|b| b.subtask == then) {
            b.after.push(first.to_string());
        }
    }
}

/// Whether what is wrong with subtask `id` can go back to whoever did it: it is done, they are still
/// in the team, and it owns no files with one that is open or goes back too (`back`).
fn goes_back(run: &Run, st: &RunState, id: &str, back: &[Back]) -> bool {
    if back.iter().any(|b| b.subtask == id) {
        return true;
    }
    let Some(t) = st.subtasks.iter().find(|t| t.def.id == id && t.def.critique.is_none()) else { return false };
    if t.status() != SubtaskStatus::Succeeded || run.hub.member(&t.member).is_none() {
        return false;
    }
    let returning = |t: &Subtask| t.def.id == id || back.iter().any(|b| b.subtask == t.def.id);
    let open: Vec<&SubtaskDef> =
        st.subtasks.iter().filter(|t| !t.status().terminal() || returning(t)).map(|t| &t.def).collect();
    let deps: HashMap<&str, &[String]> =
        st.subtasks.iter().map(|x| (x.def.id.as_str(), x.def.deps.as_slice())).collect();
    owns_clashes(&open, &HashSet::from([id]), &deps).is_empty()
}

impl Run {
    /// The issues `ids` name, a line or two each.
    pub fn issue_text(&self, ids: &[String]) -> String {
        let critiques = self.critiques.lock().unwrap();
        ids.iter()
            .filter_map(|id| critiques.issues.get(id))
            .map(|i| match &i.subtask {
                Some(s) => {
                    let line = i.line(self.hub.lang);
                    tr!(self.hub.lang, "{line}（{s}）", "{line} ({s})")
                }
                None => i.line(self.hub.lang),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Why the issues `ids` go back after `critique`, in a line: who raised each and that the critique
    /// wants it fixed.
    fn why_back(&self, critique: &str, ids: &[String]) -> String {
        let critiques = self.critiques.lock().unwrap();
        let why = |i: &Issue| {
            let id = &i.id;
            let by = if i.by == Actor::Janus.as_str() { "Janus".to_string() } else { self.hub.member_name(&i.by) };
            match (i.kind, i.critique.as_deref()) {
                (IssueKind::Gap, _) => format!("{id}（{by} 自己写明的缺口，{critique} 认为要补上）"),
                (IssueKind::Fault, Some(c)) if c == critique => format!("{id}（{critique} 发现）"),
                (IssueKind::Fault, Some(c)) => format!("{id}（{c} 发现，{critique} 核对后还在）"),
                (IssueKind::Fault, None) => format!("{id}（{by} 提出，{critique} 核对后还在）"),
            }
        };
        ids.iter().filter_map(|id| critiques.issues.get(id)).map(why).collect::<Vec<_>>().join("、")
    }

    /// The issues `ids` subtask `id` goes back with, as it reads them: what is still to be fixed, and
    /// for one somebody else fixed, that it is to bring its own work in line with what they did.
    pub fn issues_for(&self, id: &str, ids: &[String]) -> String {
        let lang = self.hub.lang;
        let (own, followed) = {
            let critiques = self.critiques.lock().unwrap();
            let by = critiques.followed(id, ids);
            let live = |i: &&String| critiques.issues.get(i).is_some_and(Issue::to_fix);
            let (followed, own): (Vec<String>, Vec<String>) =
                ids.iter().filter(live).cloned().partition(|i| by.contains_key(i));
            let made = |i: String| by.get(&i).cloned().flatten().map(|by| (i, by));
            (own, followed.into_iter().filter_map(made).collect::<Vec<_>>())
        };
        let mut lines: Vec<String> = vec![self.issue_text(&own)].into_iter().filter(|t| !t.is_empty()).collect();
        for (issue, by) in followed {
            let line = self.issue_text(&[issue]);
            let st = self.hub.st.lock().unwrap();
            let result = st.subtasks.iter().find(|t| t.def.id == by).and_then(|t| t.result.clone());
            let result = clip(&result.unwrap_or_default(), 1200);
            lines.push(tr!(
                lang,
                "{line}\n  这条由 {by} 改，已经改完；你只把自己的成果里受影响的地方跟着改对。{by} 交的结果：{result}",
                "{line}\n  {by} fixed this one; only bring what it affects in your own work in line. What {by} handed in: {result}"
            ));
        }
        lines.join("\n")
    }

    /// What `issue.sent_back` (`d`) sent to subtasks, as the lead reads it.
    pub fn sent_back_words(&self, d: &Value) -> Option<String> {
        let lang = self.hub.lang;
        let critique = d["critique"].as_str().unwrap_or_default();
        let back: Vec<String> = d["subtasks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                let id = s["subtask"].as_str().unwrap_or_default();
                let list = |k: &str| ids_in(&s[k]).join(lang.list_sep());
                let (issues, follows, after) = (list("issues"), list("follows"), list("after"));
                let mut parts = vec![];
                if !issues.is_empty() {
                    parts.push(tr!(lang, "改 {issues}", "to fix {issues}"));
                }
                if !follows.is_empty() {
                    parts.push(tr!(lang, "跟着 {follows} 改", "to follow {follows}"));
                }
                if !after.is_empty() {
                    parts.push(tr!(lang, "等 {after} 做完再开始", "once {after} is done"));
                }
                let parts = parts.join(lang.pick("，", ", "));
                tr!(lang, "{id}（{parts}）", "{id} ({parts})")
            })
            .collect();
        let back = (!back.is_empty()).then(|| back.join(lang.list_sep()))?;
        let next = match d["last"] == true {
            true => lang.pick("改完不再挑错", "it is not critiqued again once fixed"),
            false => lang.pick("改完再核对一次", "it is checked once more after that"),
        };
        Some(tr!(
            lang,
            "{critique} 要求改的已经由 Janus 发回执行者去改：{back}。不用你转交，{next}。",
            "Janus sent what {critique} wants fixed back to those who are to fix it: {back}. You need not pass it on; {next}."
        ))
    }

    /// Whose work `issue.sent_back` (`d`) could not have follow a fix, as the lead reads it.
    pub fn unsent_words(&self, d: &Value) -> Option<String> {
        let lang = self.hub.lang;
        let one = |x: &Value| {
            let (subtask, issue) = (x["subtask"].as_str()?, x["issue"].as_str()?);
            Some(tr!(lang, "{subtask}（{issue}）", "{subtask} ({issue})"))
        };
        let unsent: Vec<String> = d["unsent"].as_array().into_iter().flatten().filter_map(one).collect();
        let list = (!unsent.is_empty()).then(|| unsent.join(lang.list_sep()))?;
        Some(tr!(
            lang,
            "这些子任务的成果也要跟着改，但没能一起发回（没有能接手的人，或和别的子任务改同一处）：{list}。那一条改好后 Janus 会提醒你，到时再安排。",
            "The work of these has to follow too, but could not go back with it (nobody to take it, or it changes the same files as another): {list}. Janus reminds you once that issue is fixed; have it done then."
        ))
    }

    /// What `issue.sent_back` (`d`) leaves to the lead, as it reads it.
    pub fn for_lead_words(&self, d: &Value) -> Option<String> {
        let lang = self.hub.lang;
        let critique = d["critique"].as_str().unwrap_or_default();
        let ids = ids_in(&d["lead"]);
        let issues = (!ids.is_empty()).then(|| self.issue_text(&ids))?;
        Some(tr!(
            lang,
            "{critique} 要求改的这些问题没有能直接发回的执行者，由你处理：\n{issues}\n你自己做的部分自己改，别人做的用 janus.retry 交给人改；不该改的用 janus.issues 写明为什么。",
            "Nobody could be sent these issues {critique} wants fixed, so they are yours to deal with:\n{issues}\nFix what you did yourself, and hand what others did to someone with janus.retry; for one that should stay, say why with janus.issues."
        ))
    }
}

/// A subtask the lead has out this round.
#[derive(Default)]
struct Out {
    /// The lead ended a turn since.
    left: bool,
    /// Its last result that came after that; for one that is critiqued, the end of a critique of it too.
    came: Option<i64>,
}

/// Whether the lead ended a turn of the round `events` with subtasks it had handed out still open, which
/// have come to a result it has not answered since. Only a lead whose own way to wait ends its turn
/// (`NativeWait::Monitor`) means to go on when that happens; any other's reply is its report. A turn
/// that ended with nothing open is one too, whether or not the lead looked at the results. A subtask the
/// lead asked to have critiqued is open until that is over and what was found is fixed. What a critique
/// of the whole result sent back is not the lead's: it hears of that once the critique is over
/// (`conclude_again`).
fn reported_too_early(run: &Run, events: &[Event]) -> bool {
    if run.board_wait().native != NativeWait::Monitor {
        return false;
    }
    // Which subtask each critique of one alone looks at.
    let (read_to, looks_at) = {
        let st = run.hub.st.lock().unwrap();
        let target = |t: &Subtask| Some((t.def.id.clone(), t.def.critique.as_ref()?.target.clone()?));
        (st.lead.cursor, st.subtasks.iter().filter_map(target).collect::<HashMap<_, _>>())
    };
    let noted = |e: &Event| {
        let note = e.data.as_ref().and_then(|d| StatusNote::parse(d["note"].as_str()?));
        note.filter(|_| e.kind() == EventKind::MemberStatus && e.actor() == Actor::Lead)
    };
    // A goal that is met is a report as well, one a new session took up in this round (`goal_met`).
    let reports = |e: &&Event| matches!(noted(e), Some(StatusNote::ReportReady | StatusNote::GoalDone));
    let last = events.iter().rfind(reports).map_or(0, |e| e.seq);
    let mut out: HashMap<String, Out> = HashMap::new();
    for e in events {
        let data = e.data.as_ref();
        match e.kind() {
            EventKind::OrchestrationAccepted => {
                let subtasks = data.and_then(|d| d["subtasks"].as_array()).into_iter().flatten();
                out.extend(subtasks.filter_map(|t| Some((t["id"].as_str()?.to_string(), Out::default()))));
            }
            EventKind::SubtaskReopened => {
                let Some(id) = &e.subtask else { continue };
                match data.and_then(|d| ReopenReason::parse(d["reason"].as_str()?)) {
                    Some(ReopenReason::Issues) => {
                        let of_one =
                            data.and_then(|d| d["critique"].as_str()).is_some_and(|c| looks_at.contains_key(c));
                        if !of_one {
                            out.remove(id);
                        }
                    }
                    Some(ReopenReason::MemberLeft) | None => {}
                    Some(ReopenReason::LeadRetry | ReopenReason::Reassigned | ReopenReason::UpstreamRetry) => {
                        out.insert(id.clone(), Out::default());
                    }
                }
            }
            EventKind::SubtaskSucceeded | EventKind::SubtaskFailed => {
                let id = e.subtask.as_ref().map(|id| looks_at.get(id).unwrap_or(id));
                if let Some(o) = id.and_then(|id| out.get_mut(id)).filter(|o| o.left) {
                    o.came = Some(e.seq);
                }
            }
            _ if noted(e) == Some(StatusNote::ReportReady) => out.values_mut().for_each(|o| o.left = true),
            _ => {}
        }
    }
    out.values().filter_map(|o| o.came).any(|at| at > read_to || at > last)
}

/// The person ended the lead's last turn of the round: took it over, or stopped it to deliver what
/// it has. Their call, so Janus tells the lead nothing before delivering, and has nobody critique it.
/// A lead that went on in a new session since is in nobody's hands (`Runs::lead_goal`). One they
/// took over between its turns and let go without a turn is as it was before: they ended none.
fn ended_by_person(events: &[Event]) -> bool {
    let anew = |e: &Event| {
        e.kind() == EventKind::MemberStatus
            && e.actor() == Actor::Lead
            && e.data.as_ref().is_some_and(|d| d["note"] == json!(StatusNote::GoalReopened))
    };
    let from = events.iter().rposition(anew).map_or(0, |i| i + 1);
    let starts_turn = |e: &Event| e.data.as_ref().and_then(PromptChannel::of).is_some_and(PromptChannel::opens_turn);
    let mut ended = false;
    // Held since between two turns, with none run since: what `ended` was before.
    let mut looked_in = None;
    for e in events[from..].iter().filter(|e| e.subtask.is_none() && e.to() == Some(Actor::Lead)) {
        match e.kind() {
            // Janus, in a session opened again: still held as the person left it.
            EventKind::SessionTakenOver if e.actor() == Actor::Janus => {}
            EventKind::SessionTakenOver => {
                let between = e.data.as_ref().is_some_and(|d| d["betweenTurns"] == true);
                looked_in = between.then_some(ended);
                ended = true;
            }
            EventKind::SessionPrompt if starts_turn(e) => looked_in = None,
            EventKind::SessionInterrupted => ended = looked_in.take().unwrap_or(true),
            EventKind::SessionHandedBack => (ended, looked_in) = (false, None),
            _ => {}
        }
    }
    ended
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::testkit::{Log, ev};

    /// A lead whose turn the person took over or stopped is not told; one they handed back, or
    /// that a collaborator's takeover never touched, is.
    #[test]
    fn the_person_ending_the_leads_turn_keeps_it_from_being_told() {
        let lead = |kind: &str| ev(kind).actor("user").to("lead");
        let ended = |kinds: &[&str]| {
            let mut log = Log::default();
            for k in kinds {
                log.add(lead(k));
            }
            ended_by_person(&log.events)
        };
        assert!(!ended(&[]));
        assert!(ended(&["session.interrupted"]), "stopped to deliver what it has");
        assert!(ended(&["session.taken_over"]));
        assert!(!ended(&["session.taken_over", "session.handed_back"]));
        // Its session was gone after a restart: the new one goes on by itself.
        let mut log = Log::default();
        log.add(lead("session.interrupted"));
        log.add(ev("member.status").actor("lead").data(json!({ "status": "thinking", "note": "goal_reopened" })));
        assert!(!ended_by_person(&log.events));
        log.add(lead("session.taken_over"));
        assert!(ended_by_person(&log.events), "taken over again");
        // Taken over between its turns and let go: no turn of its was ended, unless one ran since.
        let between = || lead("session.taken_over").data(json!({ "betweenTurns": true }));
        let mut log = Log::default();
        log.add(between());
        assert!(ended_by_person(&log.events), "held");
        log.add(ev("session.prompt").actor("janus").to("lead").data(json!({ "channel": "board" })));
        log.add(ev("session.taken_over").actor("janus").to("lead"));
        assert!(ended_by_person(&log.events), "still held in the session opened again");
        log.add(lead("session.interrupted"));
        assert!(!ended_by_person(&log.events), "let go as it was");
        log.add(between());
        log.add(ev("session.prompt").actor("janus").to("lead").data(json!({ "channel": "followup" })));
        log.add(lead("session.interrupted"));
        assert!(ended_by_person(&log.events), "its answer to them ended with what it has");
        log.add(between());
        log.add(lead("session.interrupted"));
        assert!(ended_by_person(&log.events), "the turn they ended before stays ended");
        let mut log = Log::default();
        log.add(ev("session.taken_over").actor("user").to("m1").subtask("T1"));
        assert!(!ended_by_person(&log.events), "a collaborator's session is not the lead's");
    }

    fn who(id: &str, kind: AgentKind, worked: bool) -> Candidate {
        Candidate {
            id: id.into(),
            kind,
            lead: id == "lead",
            worked,
            out_of_quota: false,
            failed: 0,
            busy: false,
            given: 0,
        }
    }

    fn picked(candidates: &[Candidate], did: &[AgentKind]) -> (String, bool) {
        let (c, same) = pick(candidates, did).unwrap();
        (c.id.clone(), same)
    }

    /// Someone who did none of the work on another kind of agent, else on the same kind, else
    /// someone who did: the delivery says when it is the same kind.
    #[test]
    fn whoever_did_none_of_it_critiques_it_on_another_agent_if_possible() {
        use AgentKind::{Claude, Codex};
        let did = [Claude];
        let mut team = vec![who("m1", Claude, true), who("m2", Claude, false), who("m3", Codex, false)];
        assert_eq!(picked(&team, &did), ("m3".into(), false), "did none, another kind");
        team.pop();
        assert_eq!(picked(&team, &did), ("m2".into(), true), "did none, the same kind");
        team.pop();
        assert_eq!(picked(&team, &did), ("m1".into(), true), "only those who did are left");
        assert!(pick(&[], &did).is_none());
    }

    /// The lead's Agent is a candidate like any other, after the collaborators alike; whoever
    /// failed to hand one in or is out of quota comes last, and the turns are shared.
    #[test]
    fn the_leads_seat_counts_and_whoever_cannot_comes_last() {
        use AgentKind::{Claude, Codex};
        let did = [Claude];
        let team = [who("m1", Claude, true), who("lead", Codex, false)];
        assert_eq!(picked(&team, &did), ("lead".into(), false));
        let team = [who("lead", Codex, false), who("m2", Codex, false)];
        assert_eq!(picked(&team, &did).0, "m2", "a collaborator first");
        let mut team = [who("m1", Claude, true), who("m2", Claude, false), who("m3", Codex, false)];
        team[2].failed = 1;
        assert_eq!(picked(&team, &did).0, "m2");
        team[1].out_of_quota = true;
        assert_eq!(picked(&team, &did).0, "m1", "one that can, before one that waits for quota");
        let mut team = [who("m2", Codex, false), who("m3", Codex, false)];
        team[0].given = 1;
        assert_eq!(picked(&team, &did).0, "m3");
        team[1].busy = true;
        assert_eq!(picked(&team, &did).0, "m2", "one that is free, before one that is not");
    }
}
