//! What tests of the packages above need of the model and the service never asks: always compiled,
//! used only by tests (`testkit_is_used_only_by_tests`). Among it, a record's event log built as
//! the orchestrator writes one (`ev`, `Log`), for the tests of what reads logs (the view, the
//! inbox, goal runs, the steward).

use crate::employee::seeds::EmployeeSeed;
use crate::record::log::Event;
use crate::seats::Seats;
use serde_json::Value;
use std::path::Path;
use std::sync::LazyLock;

/// How many of `seats` are taken now.
pub fn seats_taken(seats: &Seats) -> usize {
    seats.st.lock().unwrap().open
}

/// Today's default digital employees, as the service hands them to the kernel and the upgrade: read
/// from the files of `janus-assets` when a test first asks, not built in, so a change to one
/// rebuilds no test. Each is listed by its file name, in no particular order; a file whose id is not
/// its name, or that does not read, fails the test that asks.
pub fn default_employees() -> &'static [EmployeeSeed] {
    static DEFAULTS: LazyLock<Vec<EmployeeSeed>> = LazyLock::new(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../janus-assets/employees");
        let mut ids: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".md").map(str::to_owned))
            .collect();
        ids.sort();
        ids.iter()
            .map(|id| {
                let text = std::fs::read_to_string(dir.join(format!("{id}.md"))).unwrap();
                // Read once for the whole test process, like the bytes built into the service.
                let avatar: &'static [u8] = std::fs::read(dir.join(format!("{id}.png"))).unwrap().leak();
                let seed = EmployeeSeed::parse(&text, avatar).unwrap_or_else(|err| panic!("employees/{id}.md：{err}"));
                assert_eq!(&seed.file.id, id, "employees/{id}.md: the id is the file's name");
                seed
            })
            .collect()
    });
    &DEFAULTS
}

/// An event under construction, as the orchestrator records one; `Janus` speaks unless `actor`.
pub struct E(pub Event);

pub fn ev(kind: &str) -> E {
    E(Event {
        owner: crate::record::LogOwner::Run,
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
    pub fn actor(mut self, a: &str) -> E {
        self.0.actor = a.into();
        self
    }
    pub fn to(mut self, t: &str) -> E {
        self.0.to = Some(t.into());
        self
    }
    pub fn subtask(mut self, t: &str) -> E {
        self.0.subtask = Some(t.into());
        self
    }
    pub fn attempt(mut self, n: i64) -> E {
        self.0.attempt = Some(n);
        self
    }
    pub fn text(mut self, t: &str) -> E {
        self.0.text = t.into();
        self
    }
    pub fn data(mut self, d: Value) -> E {
        self.0.data = Some(d);
        self
    }
}

/// An event log: seq from 1, a second apart from 1_000_000.
#[derive(Default, Clone)]
pub struct Log {
    pub events: Vec<Event>,
}

impl Log {
    pub fn add(&mut self, e: E) {
        let n = self.events.len() as i64;
        self.events.push(Event { seq: n + 1, ts: 1_000_000 + n * 1000, ..e.0 });
    }

    pub fn last_ts(&self) -> i64 {
        self.events.last().unwrap().ts
    }
}
