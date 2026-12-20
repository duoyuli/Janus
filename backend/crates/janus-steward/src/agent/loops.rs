//! Telling a run that goes round in circles: the same tool called with the same arguments,
//! giving the same answer each time. Nothing else limits how much a run may do: it may call as
//! many tools, and go on as long, as its work needs (`sidecar` stops only a run gone quiet).

use serde_json::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How many times in a row one call may give the same answer before it is refused: nothing it
/// could learn from it has changed.
const SAME_MAX: usize = 10;
/// How many refusals end the run: a model that keeps calling what was refused is not coming out.
const REFUSED_MAX: usize = 3;

/// The calls a run made and what they answered.
// @project-doc docs/domains/20261202-steward.md#sidecar
#[derive(Default)]
pub(crate) struct Repeats {
    /// For each call (its tool and arguments): its last answer, and how many times in a row it
    /// gave it.
    calls: HashMap<u64, (u64, usize)>,
    refused: usize,
}

fn hash(parts: &[&str]) -> u64 {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

fn call(name: &str, args: &Value) -> u64 {
    hash(&[name, &args.to_string()])
}

impl Repeats {
    /// Whether the call is refused: it gave the same answer `SAME_MAX` times in a row. A refusal
    /// counts towards ending the run.
    pub(crate) fn refuses(&mut self, name: &str, args: &Value) -> bool {
        let refused = self.calls.get(&call(name, args)).is_some_and(|&(_, n)| n >= SAME_MAX);
        if refused {
            self.refused += 1;
        }
        refused
    }

    /// Keep what the call answered.
    pub(crate) fn note(&mut self, name: &str, args: &Value, answer: &str) {
        let answer = hash(&[answer]);
        let e = self.calls.entry(call(name, args)).or_insert((answer, 0));
        if e.0 == answer {
            e.1 += 1;
        } else {
            *e = (answer, 1);
        }
    }

    /// Whether the run is to end: it was refused `REFUSED_MAX` times.
    pub(crate) fn stuck(&self) -> bool {
        self.refused >= REFUSED_MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_same_answer_again_and_again_is_refused_then_the_run_ends() {
        let mut r = Repeats::default();
        let args = json!({ "command": "ls" });
        for _ in 0..SAME_MAX {
            assert!(!r.refuses("shell", &args));
            r.note("shell", &args, "a b");
        }
        // Another call, or other arguments, are not held back.
        assert!(!r.refuses("shell", &json!({ "command": "ls -a" })));
        assert!(!r.refuses("wiki_pages", &json!({})));
        for _ in 0..REFUSED_MAX {
            assert!(!r.stuck());
            assert!(r.refuses("shell", &args));
        }
        assert!(r.stuck());
    }

    #[test]
    fn a_call_whose_answer_changes_goes_on() {
        let mut r = Repeats::default();
        let args = json!({ "command": "gh run view 1" });
        for i in 0..SAME_MAX * 4 {
            assert!(!r.refuses("shell", &args), "call {i}");
            // Polling something that moves on: the answer changes.
            r.note("shell", &args, &format!("{} of 40 steps done", i / 3));
        }
        assert!(!r.stuck());
    }
}
