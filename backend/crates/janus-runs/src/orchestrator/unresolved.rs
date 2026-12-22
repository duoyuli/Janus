//! Before a round is delivered: the failures, the rejecting verifications and the subtasks with
//! nobody to do them the lead left on the board are told to it once. It decides what to do about them (L-25); whatever it does, the
//! delivery follows the turn that answers, with what is still unresolved listed as risks.

use super::lifecycle::round_subtasks;
use super::*;
use janus_base::tr;
use janus_kernel::records::RecordsDb;

/// What a subtask of the round leaves unresolved.
enum Unresolved {
    /// It failed, and nobody retried, amended or cancelled it.
    Failed,
    /// It waits for someone to do it: whoever was to left the team.
    Nobody,
    /// A verification that still stands on `Rejected` or `Inconclusive` for `target` (one being
    /// checked again is not finished, so it does not count).
    Verdict { target: String, verdict: Verdict },
}

impl Unresolved {
    fn of(run: &Run, t: &Subtask) -> Option<Unresolved> {
        if run.unassigned(t) {
            return Some(Unresolved::Nobody);
        }
        if t.status() == SubtaskStatus::Failed {
            return Some(Unresolved::Failed);
        }
        match (t.verdict(), &t.def.verifies) {
            (Some(verdict @ (Verdict::Rejected | Verdict::Inconclusive)), Some(target)) => {
                Some(Unresolved::Verdict { target: target.clone(), verdict })
            }
            _ => None,
        }
    }
}

impl Runs {
    /// Deliver `run`'s round, unless it is the round's first time here and it leaves some
    /// unresolved: then the lead is told them and the delivery waits for its turn.
    /// Returns whether it delivered. The scheduler and a round after delivery both come here;
    /// recovering a delivery and settling a round without a report do not.
    // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
    pub fn deliver_unless_unresolved(&self, run: &Run) -> bool {
        if self.tell_unresolved(run) {
            return false;
        }
        self.deliver(run);
        true
    }

    /// Tell the lead what its round leaves unresolved, once a round (`run.delivery_held` since the
    /// last delivery), while its session is open and the person did not end its turn. Returns
    /// whether it did. A board with nothing unresolved reads no events. In a worktree the
    /// work not on the branch yet counts, since the last merge-back: what an earlier delivery
    /// held off the branch still holds this one (`unfinished_to_bring`), and the lead hears it.
    fn tell_unresolved(&self, run: &Run) -> bool {
        {
            let st = run.hub.st.lock().unwrap();
            if st.main.sid().is_none() || !st.subtasks.iter().any(|t| Unresolved::of(run, t).is_some()) {
                return false;
            }
        }
        let since = self.last_delivery_seq(&run.hub.id);
        let from = match &run.worktree {
            Some(w) => self.last_brought_seq(&run.hub.id, w).min(since),
            None => since,
        };
        let Some(events) =
            janus_base::config::logged(self.k.db.events(&run.hub.id, from), "reading the round before delivery")
        else {
            return false;
        };
        let this_round = &events[events.partition_point(|e| e.seq <= since)..];
        if this_round.iter().any(|e| e.kind() == EventKind::RunDeliveryHeld) || ended_by_person(this_round) {
            return false;
        }
        let round = round_subtasks(&events, from);
        let lang = run.hub.lang;
        let (ids, lines): (Vec<String>, Vec<String>) = {
            let st = run.hub.st.lock().unwrap();
            let title = |id: &str| st.subtasks.iter().find(|t| t.def.id == id).map_or("", |t| t.def.title.as_str());
            st.subtasks
                .iter()
                .filter_map(|t| Some((t, Unresolved::of(run, t)?)))
                .filter(|(t, u)| {
                    round.contains(t.def.id.as_str())
                        || matches!(u, Unresolved::Verdict { target, .. } if round.contains(target.as_str()))
                })
                .map(|(t, u)| {
                    let (id, name) = (&t.def.id, &t.def.title);
                    let line = match u {
                        Unresolved::Failed => tr!(lang, "- {id}「{name}」：失败了", "- {id} \"{name}\": failed"),
                        Unresolved::Nobody => tr!(
                            lang,
                            "- {id}「{name}」：没有人做，用 janus.retry 带上 member 另派，或者取消",
                            "- {id} \"{name}\": nobody does it; give it to someone with janus.retry and member, or cancel it"
                        ),
                        Unresolved::Verdict { target, verdict } => {
                            let (of, label) = (title(&target), verdict.label_in(lang));
                            tr!(
                                lang,
                                "- {id}：独立验证 {target}「{of}」，判定「{label}」",
                                "- {id}: verifies {target} \"{of}\", verdict \"{label}\""
                            )
                        }
                    };
                    (id.clone(), line)
                })
                .unzip()
        };
        if ids.is_empty() {
            return false;
        }
        // Held before the lead hears, so the scheduler does not deliver ahead of its answer.
        run.hub.st.lock().unwrap().lead.told_unresolved();
        let lines = lines.join("\n");
        let (work, merge) = match run.worktree.is_some() {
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
        let text = tr!(
            lang,
            "[Janus] 交付前核对：{work}下面这些还没有处理。\n{lines}\n现在交付，{merge}它们会作为风险列在交付里。这条核对每一轮只发一次，这一轮结束后就交付；这一轮的最后一条回复是交付报告，按负责人说明里交付的格式写。",
            "[Janus] Before delivery: {work} these unresolved.\n{lines}\nDelivering now {merge}lists them as risks in the delivery. Janus checks this once a round, and delivers when this turn ends; its last reply is the delivery report, in the delivery format of your brief."
        );
        self.sessions.emit(
            run,
            ev(
                EventKind::RunDeliveryHeld,
                Actor::Janus,
                format!("交付前把这一轮没处理的事告诉负责人：{}", ids.join("、")),
            )
            .to(Actor::Lead)
            .data(json!({ "subtasks": ids })),
        );
        let m = self.sessions.post_message(run, Sender::Janus, "lead", "", &text, &[]);
        // A session gone meanwhile hears nothing: the round is delivered as it is.
        match self.sessions.send_steer(run, janus_session::SendTo::LEAD, Steer::Message(m)) {
            Ok(()) => true,
            Err(err) => {
                janus_base::config::log(format!(
                    "run {}: could not tell the lead before delivery: {err:#}",
                    run.hub.id
                ));
                false
            }
        }
    }
}

/// The person ended the lead's last turn of the round: took it over, or stopped it to deliver what
/// it has. Their call, so Janus tells the lead nothing before delivering.
fn ended_by_person(events: &[Event]) -> bool {
    events
        .iter()
        .rfind(|e| {
            matches!(
                e.kind(),
                EventKind::SessionTakenOver | EventKind::SessionHandedBack | EventKind::SessionInterrupted
            ) && e.subtask.is_none()
                && e.to() == Some(Actor::Lead)
        })
        .is_some_and(|e| e.kind() != EventKind::SessionHandedBack)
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
        let mut log = Log::default();
        log.add(ev("session.taken_over").actor("user").to("m1").subtask("T1"));
        assert!(!ended_by_person(&log.events), "a collaborator's session is not the lead's");
    }
}
