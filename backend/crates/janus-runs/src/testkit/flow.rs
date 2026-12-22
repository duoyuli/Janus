//! What goal runs' flow tests, and the service's that start goal runs, share over the scene and
//! the waits every flow uses (`janus_session::testkit::flow`): goal runs behind what serves the
//! sessions (`GoalServing`), starting one and playing its lead, its subtasks, its delivery.

use crate::Runs;
use janus_base::util::now_ms;
use janus_kernel::http::HasKernel;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::session::SessionKey;
use janus_session::testkit::flow::{
    Serving, Stage, action_of, has, release, settle, status, stop_hub, tool, wait_status, wait_until,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// What serves the sessions of a flow test that starts goal runs: the goal runs behind it.
pub trait GoalServing: Serving {
    /// The goal runs.
    fn goal_runs(&self) -> Arc<Runs>;
}

impl<T: GoalServing> GoalServing for Arc<T> {
    fn goal_runs(&self) -> Arc<Runs> {
        (**self).goal_runs()
    }
}

/// Goal runs exit as a process that ends does: their agents are killed and they read and write
/// the database no more, so a restart can make new ones over the same home.
pub async fn stop_runs(runs: &Runs) {
    janus_store::testkit::detach(&runs.k.db);
    for run in janus_session::testkit::drain(&runs.registry) {
        stop_hub(&run.hub).await;
    }
}

/// Wait for a delivery: its event, then the run's stored status, which is set just after the
/// event, so a test that only saw the event may still read the status from before.
pub async fn wait_delivered(app: &impl HasKernel, run: &str) {
    wait_until(app, run, "delivery", |e| has(e, "run.delivered")).await;
    wait_status(app, run, "delivered").await;
}

/// Start a run and play its lead: submit `subtasks` as one orchestration through the board.
/// The scripted lead keeps working until `finish_lead`.
/// A real lead submits from its open session, so its agent already holds a seat when the
/// subtasks ask for theirs: the orchestration waits for that, not just for the lead's token.
pub async fn start(h: &impl Stage<App: GoalServing>, subtasks: Value) -> String {
    let runs = h.app().goal_runs();
    let new = janus_model::run::origin::NewGoal { goal: "测试".into(), project: "ws".into(), ..Default::default() };
    let run = runs.enqueue(new).await.unwrap();
    let open = settle(h.app(), Duration::from_secs(60), || {
        runs.run(&run).is_some_and(|r| r.hub.st.lock().unwrap().sessions.contains_key(&SessionKey::Lead))
    })
    .await;
    assert!(open, "the lead's session of {run} never opened");
    let (text, err) = tool(h.app(), &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    run
}

/// The scripted lead (Claude Code) was already told how to wait in its own way and has done
/// nothing since: its `wait` holds as any lead's does (`NativeWait`). Only a turn under way can have
/// been told, so this waits for the lead's.
pub fn holding_lead(h: &impl Stage<App: GoalServing>, run: &str) {
    let run = h.app().goal_runs().run(run).unwrap();
    for _ in 0..1000 {
        run.tell_lead_rests(true);
        if run.lead_told() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the lead has no turn");
}

pub fn finish_lead(h: &impl Stage) {
    release(h, "lead-go", "目标已完成");
}

pub fn subtask(id: &str, member: &str, extra: Value) -> Value {
    let mut t =
        json!({ "id": id, "title": id, "description": id, "member": member, "accept": [format!("{id} 的结果写清楚")] });
    for (k, v) in extra.as_object().unwrap() {
        t[k] = v.clone();
    }
    t
}

pub fn subtask_event(evs: &[Event], kind: &str, subtask: &str) -> bool {
    evs.iter().any(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask))
}

/// The goal run `goal` in project `ws`, made as the person makes one.
pub async fn new_run(app: &impl GoalServing, goal: &str) -> String {
    let new = janus_model::run::origin::NewGoal { goal: goal.into(), project: "ws".into(), ..Default::default() };
    app.goal_runs().enqueue(new).await.unwrap()
}

/// Wait until goal run `run` is at work in memory.
pub async fn wait_live(app: &impl GoalServing, run: &str) {
    for _ in 0..300 {
        if app.goal_runs().run(run).is_some_and(|r| r.hub.st.lock().unwrap().status == RecordStatus::Running) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{run} did not start: {}", status(app, run));
}

/// A person's action on live goal run `run` of `app`.
pub fn act_on(app: &impl GoalServing, run: &str, a: Value) {
    let runs = app.goal_runs();
    runs.action(&runs.run(run).unwrap(), &action_of(a)).unwrap();
}

/// Wait until the lead of goal run `run` is between turns.
pub async fn lead_idle(app: &impl GoalServing, run: &str) {
    for _ in 0..100 {
        if app.goal_runs().run(run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A run of one subtask, done and delivered.
pub async fn delivered_run(h: &impl Stage<App: GoalServing>) -> String {
    let run = start(h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(h.app(), &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(h);
    wait_delivered(h.app(), &run).await;
    run
}

/// The lead's quiet spell began long ago, as the watchdog sees it.
pub fn quiet_long(run: &crate::orchestrator::Run) {
    run.hub.with_watch(&SessionKey::Lead, 0, |w| w.last_ms = now_ms() - 3_600_000);
}

/// What followed each failed attempt of `id` (`attempt.failed` `data.next`).
pub fn after_failures(evs: &[Event], id: &str) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "attempt.failed" && e.subtask.as_deref() == Some(id))
        .map(|e| e.data.as_ref().unwrap()["next"].as_str().unwrap().to_string())
        .collect()
}

/// A merge back to the branch as an event's data says: its state and its note.
pub fn merge_of(d: &Value) -> (String, String) {
    (d["merge"]["state"].as_str().unwrap_or("").into(), d["merge"]["note"].as_str().unwrap_or("").into())
}
