//! Files a session's tool calls edited: recorded as traces, with the conflicts they make with
//! other tasks reported to the lead and noticed in the running turns.

use super::*;
use crate::lang::tr;

impl App {
    /// A collaborator's tool call edited these files. Two kinds of trace are reported to the lead
    /// on the board (`task.conflict`), each once per pair and file:
    /// - another task running at the same time edited one of them: both work in the same
    ///   directory and may overwrite each other; both sides whose agent takes steering get a
    ///   notice in their running turn.
    /// - one of them belongs to another open task that may run alongside (`owns`):
    ///   `data.owned` is true, and only the task that stepped over hears about it.
    // @project-doc docs/domains/20261031-goal_mode.md#conflicts
    pub(super) fn record_edits(&self, run: &Run, task: &str, paths: &[String], seq: i64) {
        let (shared, owned) = {
            let mut guard = run.st.lock().unwrap();
            let st = &mut *guard;
            st.traces.record(task, paths, seq);
            let shared: Vec<(String, Vec<String>)> = st
                .tasks
                .iter()
                .filter(|t| t.status() == TaskStatus::Running && t.def.id != task)
                .filter_map(|t| {
                    let theirs = st.traces.files(&t.def.id);
                    let common: Vec<String> = paths.iter().filter(|p| theirs.contains(*p)).cloned().collect();
                    (!common.is_empty()).then(|| (t.def.id.clone(), common))
                })
                .collect();
            let board: Vec<(&TaskDef, TaskStatus)> = st.tasks.iter().map(|t| (&t.def, t.status())).collect();
            let mut owned: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for p in paths {
                if let Some(o) = crate::teamwork::owner_of(p, task, &board) {
                    owned.entry(o.to_string()).or_default().push(p.clone());
                }
            }
            let shared: Vec<(String, Vec<String>)> = shared
                .into_iter()
                .filter_map(|(other, common)| {
                    let fresh: Vec<String> =
                        common.into_iter().filter(|p| st.traces.first_report(Overlap::Same, task, &other, p)).collect();
                    (!fresh.is_empty()).then_some((other, fresh))
                })
                .collect();
            let owned: Vec<(String, Vec<String>)> = owned
                .into_iter()
                .filter_map(|(other, files)| {
                    let fresh: Vec<String> =
                        files.into_iter().filter(|p| st.traces.first_report(Overlap::Owned, task, &other, p)).collect();
                    (!fresh.is_empty()).then_some((other, fresh))
                })
                .collect();
            (shared, owned)
        };
        let name = |id: &str| {
            run.st
                .lock()
                .unwrap()
                .tasks
                .iter()
                .find(|t| t.def.id == id)
                .and_then(|t| run.member(&t.agent))
                .map(|m| m.name.clone())
                .unwrap_or_default()
        };
        for (other, files) in shared {
            let list = files.join("、");
            self.emit(
                run,
                ev(EventKind::TaskConflict, "janus", format!("{task} 和 {other} 都改了 {}", clip(&list, 80)))
                    .task(task)
                    .to("lead")
                    .data(json!({ "other": other, "paths": files })),
            );
            for (me, them) in [(task, other.as_str()), (other.as_str(), task)] {
                let (who, list) = (name(them), files.join(run.lang.pick("、", ", ")));
                self.notify(run, me, &tr!(
                    run.lang,
                    "[Janus] 子任务 {them}（{who}）也在改 {list}。再改这些文件前先读最新内容，不要覆盖它的改动；分工不清时写一条 blocker。",
                    "[Janus] Subtask {them} ({who}) is also changing {list}. Read the latest content before you change these files again, and do not overwrite its changes; if the split of work is unclear, post a blocker."
                ));
            }
        }
        for (other, files) in owned {
            let list = files.join("、");
            self.emit(
                run,
                ev(EventKind::TaskConflict, "janus", format!("{task} 改了 {other} 负责的 {}", clip(&list, 80)))
                    .task(task)
                    .to("lead")
                    .data(json!({ "other": other, "paths": files, "owned": true })),
            );
            let (who, list) = (name(&other), files.join(run.lang.pick("、", ", ")));
            self.notify(run, task, &tr!(
                run.lang,
                "[Janus] {list} 归子任务 {other}（{who}）负责，它可能正在改。不要再改这些文件；确实需要改时写一条 blocker 说明原因。",
                "[Janus] {list} belongs to subtask {other} ({who}), which may be changing it. Do not change these files again; if you really need to, post a blocker with the reason."
            ));
        }
    }

    /// The lead's own session edited these files: record them in `traces` so finished tasks'
    /// conclusions are marked stale (`负责人 改`), and warn both the lead and any running
    /// collaborator task whose owned or concurrently edited files were touched. A task that has
    /// not started yet will read the lead's change when it does (the lead settling a shared
    /// contract before fanning out), so it is not a conflict.
    pub(super) fn record_lead_edits(&self, run: &Run, paths: &[String], seq: i64) {
        let (shared, owned, after_plan) = {
            let mut guard = run.st.lock().unwrap();
            let st = &mut *guard;
            st.traces.record_lead(paths, seq);
            // Once a subtask is on the board the lead only manages: an edit of its own is
            // reported to it, and the delivery lists it (`leadEdits`). Janus does not stop it; what the
            // lead may do is up to its agent's own permission mode.
            // @project-doc docs/domains/20261031-goal_mode.md#lead_role
            let after_plan = if st.tasks.is_empty() { vec![] } else { st.traces.record_lead_after_plan(paths) };
            let mut shared: Vec<(String, Vec<String>)> = vec![];
            let mut owned: Vec<(String, Vec<String>)> = vec![];
            for t in st.tasks.iter().filter(|t| t.status() == TaskStatus::Running) {
                let id = &t.def.id;
                let owned_files: Vec<String> = paths
                    .iter()
                    .filter(|p| t.def.owns.iter().any(|o| crate::teamwork::overlaps(o, p)))
                    .filter(|p| {
                        st.traces.first_actor_report(
                            Overlap::Owned,
                            crate::traces::Actor::Lead,
                            crate::traces::Actor::task(id),
                            p,
                        )
                    })
                    .cloned()
                    .collect();
                if !owned_files.is_empty() {
                    owned.push((id.clone(), owned_files));
                } else {
                    let theirs = st.traces.files(id);
                    let common: Vec<String> = paths
                        .iter()
                        .filter(|p| theirs.contains(*p))
                        .filter(|p| {
                            st.traces.first_actor_report(
                                Overlap::Same,
                                crate::traces::Actor::Lead,
                                crate::traces::Actor::task(id),
                                p,
                            )
                        })
                        .cloned()
                        .collect();
                    if !common.is_empty() {
                        shared.push((id.clone(), common));
                    }
                }
            }
            (shared, owned, after_plan)
        };
        if !after_plan.is_empty() {
            self.emit(
                run,
                ev(
                    EventKind::LeadEdited,
                    "janus",
                    format!("负责人派出子任务后改了 {}", clip(&after_plan.join("、"), 80)),
                )
                .to("lead")
                .data(json!({ "paths": after_plan })),
            );
        }
        for (other, files) in owned {
            let list = files.join("、");
            self.emit(
                run,
                ev(EventKind::TaskConflict, "janus", format!("负责人改了 {other} 负责的 {}", clip(&list, 80)))
                    .task(&other)
                    .to("lead")
                    .data(json!({ "other": "lead", "byLead": true, "owned": true, "paths": files })),
            );
            self.notify(
                run,
                &other,
                &tr!(
                    run.lang,
                    "[Janus] 负责人刚改了归你负责的 {list}，以负责人的改动为准。继续前先读最新内容。",
                    "[Janus] The lead has just changed {list}, which you own, and the lead's changes hold. Read the latest content before you go on."
                ),
            );
        }
        for (other, files) in shared {
            let list = files.join("、");
            self.emit(
                run,
                ev(EventKind::TaskConflict, "janus", format!("负责人和 {other} 都改了 {}", clip(&list, 80)))
                    .task(&other)
                    .to("lead")
                    .data(json!({ "other": "lead", "byLead": true, "paths": files })),
            );
            self.notify(
                run,
                &other,
                &tr!(
                    run.lang,
                    "[Janus] 负责人刚也改了 {list}。再改这些文件前先读最新内容，不要覆盖负责人的改动。",
                    "[Janus] The lead has just changed {list} too. Read the latest content before you change these files again, and do not overwrite the lead's changes."
                ),
            );
        }
    }

    /// A notice from Janus into a task's running turn, for an agent that takes steering: queued
    /// until the turn ends, it would arrive after the fact, so other agents do not get it.
    fn notify(&self, run: &Run, task: &str, text: &str) {
        let tx = {
            let st = run.st.lock().unwrap();
            let key = SessionKey::task(task);
            st.steerable.contains(&key).then(|| st.live.get(&key).cloned()).flatten()
        };
        let Some(tx) = tx else { return };
        let id = crate::util::new_id("notice");
        let _ = tx.send(Steer::Message(Msg { id, text: text.to_string() }));
    }
}
