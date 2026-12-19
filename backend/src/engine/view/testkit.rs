//! Building a record's event log in tests, as the orchestrator writes one, and reading it back as
//! the view does: the view's own tests and the inbox's use it.

use super::{Layout, RecordView, RunState, Words, fold};
use janus_base::lang::Lang;
use janus_model::record::log::Event;
use serde_json::{Value, json};

/// An event under construction, as the orchestrator records one; `Janus` speaks unless `actor`.
pub(crate) struct E(pub(crate) Event);

pub(crate) fn ev(kind: &str) -> E {
    E(Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "r1".into(),
        seq: 0,
        ts: 0,
        kind: kind.into(),
        actor: "janus".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: String::new(),
        data: None,
    })
}

impl E {
    pub(crate) fn actor(mut self, a: &str) -> E {
        self.0.actor = a.into();
        self
    }
    pub(crate) fn to(mut self, t: &str) -> E {
        self.0.to = Some(t.into());
        self
    }
    pub(crate) fn subtask(mut self, t: &str) -> E {
        self.0.subtask = Some(t.into());
        self
    }
    pub(crate) fn attempt(mut self, n: i64) -> E {
        self.0.attempt = Some(n);
        self
    }
    pub(crate) fn text(mut self, t: &str) -> E {
        self.0.text = t.into();
        self
    }
    pub(crate) fn data(mut self, d: Value) -> E {
        self.0.data = Some(d);
        self
    }
}

/// An event log: seq from 1, a second apart from 1_000_000.
#[derive(Default, Clone)]
pub(crate) struct Log {
    pub(crate) events: Vec<Event>,
}

impl Log {
    pub(crate) fn add(&mut self, e: E) {
        let n = self.events.len() as i64;
        self.events.push(Event { seq: n + 1, ts: 1_000_000 + n * 1000, ..e.0 });
    }

    pub(crate) fn state(&self) -> RunState {
        fold(&self.events).state
    }

    /// The view as the person reads it in Chinese, members named by their ids.
    pub(crate) fn view(&self) -> RecordView {
        fold(&self.events).view(
            true,
            false,
            &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
            Layout::default(),
        )
    }

    pub(crate) fn view_in(&self, lang: Lang, live: bool, config: &Value) -> RecordView {
        fold(&self.events).view(live, false, &Words::of(lang, config, jiff::tz::TimeZone::system()), Layout::default())
    }

    pub(crate) fn last_ts(&self) -> i64 {
        self.events.last().unwrap().ts
    }
}

/// A goal with two subtasks on the board and the first one at work.
pub(crate) fn goal_run() -> Log {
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
pub(crate) fn ask(log: &mut Log, text: &str) {
    let id = format!("m{}", log.events.len() + 1);
    log.add(ev("user.message").actor("user").to("lead").data(json!({ "id": id, "text": text })));
    log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
}

/// The run delivers `d`.
pub(crate) fn delivered(log: &mut Log, d: Value) {
    log.add(ev("run.delivered").data(d));
}
