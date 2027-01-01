//! The calls still running, each as its newest preview has it (`Kernel::live`): a page opened while one is
//! quiet starts from these, where the broadcast alone would show nothing until the call writes again.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

/// A call of a session: the agent that made it, the subtask it works on, the call's id.
type Call = (String, String, String);

#[derive(Default)]
pub struct Running(Mutex<HashMap<String, BTreeMap<Call, Value>>>);

impl Running {
    /// A frame of `record` goes out: a call's is kept, and a turn that is over leaves none.
    pub fn told(&self, record: &str, frame: &Value) {
        let of = |key: &str| frame[key].as_str().unwrap_or("").to_owned();
        let (member, subtask) = (of("actor"), of("subtask"));
        let mut all = self.0.lock().unwrap();
        match frame["kind"].as_str() {
            Some("tool") => {
                let call = (member, subtask, of("callId"));
                all.entry(record.to_owned()).or_default().insert(call, frame.clone());
            }
            Some("end") => keep(&mut all, record, |c| (&c.0, &c.1) != (&member, &subtask)),
            _ => {}
        }
    }

    /// Call `id` of `member`, at work on `subtask`, is on record.
    pub fn over(&self, record: &str, member: &str, subtask: Option<&str>, id: &str) {
        let of = (member, subtask.unwrap_or(""), id);
        keep(&mut self.0.lock().unwrap(), record, |c| (c.0.as_str(), c.1.as_str(), c.2.as_str()) != of);
    }

    /// The frames of the calls that run in `record`.
    pub fn of(&self, record: &str) -> Vec<Value> {
        self.0.lock().unwrap().get(record).map(|calls| calls.values().cloned().collect()).unwrap_or_default()
    }
}

/// The calls of `record` that `stays` says; a record without any is let go.
fn keep(all: &mut HashMap<String, BTreeMap<Call, Value>>, record: &str, stays: impl Fn(&Call) -> bool) {
    let Some(calls) = all.get_mut(record) else { return };
    calls.retain(|c, _| stays(c));
    if calls.is_empty() {
        all.remove(record);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_running_call_is_kept_until_it_is_over() {
        let running = Running::default();
        let frame = |member: &str, id: &str, output: &str| json!({ "kind": "tool", "actor": member, "subtask": null, "callId": id, "output": output });
        running.told("r", &frame("lead", "a", "1"));
        running.told("r", &frame("lead", "a", "1\n2"));
        running.told("r", &frame("lead", "b", ""));
        running.told("r", &frame("m1", "a", "theirs"));
        running.told("r", &json!({ "kind": "say", "actor": "lead", "text": "on it" }));
        let outputs = || running.of("r").iter().map(|f| f["output"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(outputs(), ["1\n2", "", "theirs"], "each call's newest");
        assert!(running.of("another").is_empty());

        running.over("r", "lead", None, "a");
        assert_eq!(outputs(), ["", "theirs"], "the same id of another agent stays");
        running.told("r", &json!({ "kind": "end", "actor": "lead", "subtask": null }));
        assert_eq!(outputs(), ["theirs"]);
        running.told("r", &json!({ "kind": "end", "actor": "m1" }));
        assert!(running.0.lock().unwrap().is_empty(), "nothing is held of a record at rest");
    }
}
