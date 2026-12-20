//! Reading a record's event log in tests as the view does (`Folded`), and the logs the view's
//! tests and the inbox's start from: always compiled, used only by tests
//! (`testkit_is_used_only_by_tests`). The logs themselves are built with `janus_model::testkit`.

use super::{Layout, RecordView, RunState, Words, fold};
use janus_base::lang::Lang;
use janus_model::testkit::{Log, ev};
use serde_json::{Value, json};

/// A test's log read as the view reads it.
pub trait Folded {
    /// The run's state after its last event.
    fn state(&self) -> RunState;
    /// The view as the person reads it in Chinese, members named by their ids.
    fn view(&self) -> RecordView;
    /// The view in `lang`, `live` or not, with the members of `config`.
    fn view_in(&self, lang: Lang, live: bool, config: &Value) -> RecordView;
}

impl Folded for Log {
    fn state(&self) -> RunState {
        fold(&self.events).state
    }

    fn view(&self) -> RecordView {
        fold(&self.events).view(
            true,
            false,
            &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
            Layout::default(),
        )
    }

    fn view_in(&self, lang: Lang, live: bool, config: &Value) -> RecordView {
        fold(&self.events).view(live, false, &Words::of(lang, config, jiff::tz::TimeZone::system()), Layout::default())
    }
}

/// A goal with two subtasks on the board and the first one at work.
pub fn goal_run() -> Log {
    let mut log = Log::default();
    log.add(
        ev("run.created").actor("user").data(
            json!({ "mode": "goal", "goal": "给 divide 增加除零保护\n细节……", "workdir": "/tmp/x", "git": true }),
        ),
    );
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "调研", "member": "researcher", "deps": [], "accept": ["列出调用方"] },
        { "id": "T2", "title": "实现", "member": "implementer", "deps": ["T1"], "accept": ["测试通过", "有除零保护"] },
    ]})));
    log.add(ev("subtask.ready").subtask("T1"));
    log.add(
        ev("attempt.started")
            .to("researcher")
            .subtask("T1")
            .attempt(1)
            .data(json!({ "session": "s1", "workdir": "/tmp/x" })),
    );
    log
}

/// The person writes to the lead after a delivery: the message, then its routing as a prompt.
pub fn ask(log: &mut Log, text: &str) {
    let id = format!("m{}", log.events.len() + 1);
    log.add(ev("user.message").actor("user").to("lead").data(json!({ "id": id, "text": text })));
    log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
}

/// The run delivers `d`.
pub fn delivered(log: &mut Log, d: Value) {
    log.add(ev("run.delivered").data(d));
}
