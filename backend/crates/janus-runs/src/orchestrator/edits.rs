//! Files a session's tool calls edited: recorded as traces, with the conflicts they make with
//! other subtasks reported to the lead and noticed in the running turns.

use super::*;
use janus_base::tr;

impl Runs {
    /// A collaborator's tool call edited these files. Two kinds of trace are reported to the lead
    /// on the board (`subtask.conflict`), each once per pair and file:
    /// - another subtask running at the same time edited one of them: both work in the same
    ///   directory and may overwrite each other; both sides whose agent takes steering get a
    ///   notice in their running turn.
    /// - one of them belongs to another open subtask that may run alongside (`owns`):
    ///   `data.owned` is true, and only the subtask that stepped over hears about it.
    // @project-doc docs/domains/20261031-goal_mode.md#conflicts
    ///
    /// Files outside the working directory are recorded apart and conflict with nothing: the
    /// delivery does not bring them back. What a critique changes is recorded and nothing more: it
    /// was to change none, which it leaves as an issue (`Runs::critique_succeeded`).
    pub(super) fn record_edits(&self, run: &Run, subtask: &str, paths: &[String], seq: i64) {
        let (shared, owned) = {
            let mut guard = run.hub.st.lock().unwrap();
            let st = &mut *guard;
            let paths = &st.traces.record(subtask, paths, seq);
            if st.subtasks.iter().any(|t| t.def.id == subtask && t.def.critique.is_some()) {
                return;
            }
            let shared: Vec<(String, Vec<String>)> = st
                .subtasks
                .iter()
                .filter(|t| t.status() == SubtaskStatus::Running && t.def.id != subtask)
                .filter_map(|t| {
                    let theirs = st.traces.files(&t.def.id);
                    let common: Vec<String> = paths.iter().filter(|p| theirs.contains(*p)).cloned().collect();
                    (!common.is_empty()).then(|| (t.def.id.clone(), common))
                })
                .collect();
            let board: Vec<(&SubtaskDef, SubtaskStatus)> = st.subtasks.iter().map(|t| (&t.def, t.status())).collect();
            let mut owned: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for p in paths {
                if let Some(o) = janus_model::run::subtasks::owner_of(p, subtask, &board) {
                    owned.entry(o.to_string()).or_default().push(p.clone());
                }
            }
            let shared: Vec<(String, Vec<String>)> = shared
                .into_iter()
                .filter_map(|(other, common)| {
                    let fresh: Vec<String> = common
                        .into_iter()
                        .filter(|p| st.traces.first_report(Overlap::Same, subtask, &other, p))
                        .collect();
                    (!fresh.is_empty()).then_some((other, fresh))
                })
                .collect();
            let owned: Vec<(String, Vec<String>)> = owned
                .into_iter()
                .filter_map(|(other, files)| {
                    let fresh: Vec<String> = files
                        .into_iter()
                        .filter(|p| st.traces.first_report(Overlap::Owned, subtask, &other, p))
                        .collect();
                    (!fresh.is_empty()).then_some((other, fresh))
                })
                .collect();
            (shared, owned)
        };
        let name = |id: &str| {
            run.hub
                .st
                .lock()
                .unwrap()
                .subtasks
                .iter()
                .find(|t| t.def.id == id)
                .and_then(|t| run.hub.member(&t.member))
                .map(|m| m.name.clone())
                .unwrap_or_default()
        };
        for (other, files) in shared {
            let list = files.join("、");
            self.sessions.emit(
                run,
                ev(
                    EventKind::SubtaskConflict,
                    Actor::Janus,
                    format!("{subtask} 和 {other} 都改了 {}", clip(&list, 80)),
                )
                .subtask(subtask)
                .to(Actor::Lead)
                .data(json!({ "other": other, "paths": files })),
            );
            for (me, them) in [(subtask, other.as_str()), (other.as_str(), subtask)] {
                let (who, list) = (name(them), files.join(run.hub.lang.pick("、", ", ")));
                self.notify(run, me, &tr!(
                    run.hub.lang,
                    "[Janus] 子任务 {them}（{who}）也在改 {list}。再改这些文件前先读最新内容，不要覆盖它的改动；分工不清时用 janus.ask 问负责人。",
                    "[Janus] Subtask {them} ({who}) is also changing {list}. Read the latest content before you change these files again, and do not overwrite its changes; if the split of work is unclear, ask the lead with janus.ask."
                ));
            }
        }
        for (other, files) in owned {
            let list = files.join("、");
            self.sessions.emit(
                run,
                ev(
                    EventKind::SubtaskConflict,
                    Actor::Janus,
                    format!("{subtask} 改了 {other} 负责的 {}", clip(&list, 80)),
                )
                .subtask(subtask)
                .to(Actor::Lead)
                .data(json!({ "other": other, "paths": files, "owned": true })),
            );
            let (who, list) = (name(&other), files.join(run.hub.lang.pick("、", ", ")));
            self.notify(run, subtask, &tr!(
                run.hub.lang,
                "[Janus] {list} 归子任务 {other}（{who}）负责，它可能正在改。不要再改这些文件；确实需要改时用 janus.ask 问负责人，说明原因。",
                "[Janus] {list} belongs to subtask {other} ({who}), which may be changing it. Do not change these files again; if you really need to, ask the lead with janus.ask and say why."
            ));
        }
    }

    /// The lead's own session edited these files: record them in `traces` so finished subtasks'
    /// conclusions are marked stale (`负责人 改`), and warn both the lead and any running
    /// collaborator subtask whose owned or concurrently edited files were touched. A subtask that has
    /// not started yet will read the lead's change when it does (the lead settling a shared
    /// contract before fanning out), so it is not a conflict.
    pub fn record_lead_edits(&self, run: &Run, paths: &[String], seq: i64) {
        // Once this round handed out a subtask the lead only manages: an edit of its own is
        // reported to it, and the delivery lists it (`leadEdits`). Janus does not stop it; what the
        // lead may do is up to its agent's own permission mode. A round that hands out nothing
        // (the lead working alone, or resolving what stopped bringing the result back) is its own,
        // and so is what it fixes when Janus hands it issues.
        // @project-doc docs/domains/20261031-goal_mode.md#lead_role
        let handed_out = self.lead_only_manages(run);
        let (shared, owned, after_plan) = {
            let mut guard = run.hub.st.lock().unwrap();
            let st = &mut **guard;
            let paths = &st.traces.record_lead(paths, seq);
            let after_plan = if handed_out { st.traces.record_lead_after_plan(paths) } else { vec![] };
            let mut shared: Vec<(String, Vec<String>)> = vec![];
            let mut owned: Vec<(String, Vec<String>)> = vec![];
            for t in st.subtasks.iter().filter(|t| t.status() == SubtaskStatus::Running) {
                let id = &t.def.id;
                let theirs = st.traces.files(id);
                // The edited paths that overlap the subtask's files (`overlaps`) and were not
                // reported to it before as this kind of overlap.
                let mut fresh = |how: Overlap, overlaps: &dyn Fn(&str) -> bool| -> Vec<String> {
                    let (lead, subtask) =
                        (janus_model::run::traces::Actor::Lead, janus_model::run::traces::Actor::subtask(id));
                    paths
                        .iter()
                        .filter(|p| overlaps(p))
                        .filter(|p| st.traces.first_actor_report(how, lead.clone(), subtask.clone(), p))
                        .cloned()
                        .collect()
                };
                let owned_files =
                    fresh(Overlap::Owned, &|p| t.def.owns.iter().any(|o| janus_model::run::subtasks::overlaps(o, p)));
                if !owned_files.is_empty() {
                    owned.push((id.clone(), owned_files));
                    continue;
                }
                let common = fresh(Overlap::Same, &|p| theirs.contains(p));
                if !common.is_empty() {
                    shared.push((id.clone(), common));
                }
            }
            (shared, owned, after_plan)
        };
        if !after_plan.is_empty() {
            self.sessions.emit(
                run,
                ev(
                    EventKind::LeadEdited,
                    Actor::Janus,
                    format!("负责人派出子任务后改了 {}", clip(&after_plan.join("、"), 80)),
                )
                .to(Actor::Lead)
                .data(json!({ "paths": after_plan })),
            );
        }
        for (other, files) in owned {
            let list = files.join("、");
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskConflict, Actor::Janus, format!("负责人改了 {other} 负责的 {}", clip(&list, 80)))
                    .subtask(&other)
                    .to(Actor::Lead)
                    .data(json!({ "other": "lead", "byLead": true, "owned": true, "paths": files })),
            );
            self.notify(
                run,
                &other,
                &tr!(
                    run.hub.lang,
                    "[Janus] 负责人刚改了归你负责的 {list}，以负责人的改动为准。继续前先读最新内容。",
                    "[Janus] The lead has just changed {list}, which you own, and the lead's changes hold. Read the latest content before you go on."
                ),
            );
        }
        for (other, files) in shared {
            let list = files.join("、");
            self.sessions.emit(
                run,
                ev(EventKind::SubtaskConflict, Actor::Janus, format!("负责人和 {other} 都改了 {}", clip(&list, 80)))
                    .subtask(&other)
                    .to(Actor::Lead)
                    .data(json!({ "other": "lead", "byLead": true, "paths": files })),
            );
            self.notify(
                run,
                &other,
                &tr!(
                    run.hub.lang,
                    "[Janus] 负责人刚也改了 {list}。再改这些文件前先读最新内容，不要覆盖负责人的改动。",
                    "[Janus] The lead has just changed {list} too. Read the latest content before you change these files again, and do not overwrite the lead's changes."
                ),
            );
        }
    }

    /// A notice from Janus into a subtask's running turn, for an agent that takes steering: queued
    /// until the turn ends, it would arrive after the fact, so other agents do not get it.
    fn notify(&self, run: &Run, subtask: &str, text: &str) {
        let tx = {
            let st = run.hub.st.lock().unwrap();
            let key = SessionKey::subtask(subtask);
            st.sessions.get(&key).filter(|s| s.steerable()).map(|s| s.steer.clone())
        };
        let Some(tx) = tx else { return };
        let id = janus_base::util::new_id("notice");
        let _ = tx.send(Steer::Message(Msg { id, text: text.to_string(), from: Sender::Janus }));
    }
}
