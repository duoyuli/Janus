//! Follow-ups the person ignores (`Dismissed`) or deletes, one or many at once
//! (`POST /api/steward/follow-ups/settle`), and taking such a batch back
//! (`POST /api/steward/follow-ups/settle/{id}/undo`). A batch is one transaction. Each follow-up in it
//! changes only while it stands as the person saw it, and goes back only while it stands as the
//! batch left it: what the steward or another window did meanwhile stays, and the answer says how
//! many changed. What a batch changed is kept in memory, for the notice's 「撤销」 to take back.

use crate::Steward;
use crate::store::wiki::{FollowUpState, Standing, WikiDb};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_base::wire_enum;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};

/// How many batches can still be taken back, the oldest going first.
const KEPT: usize = 16;

wire_enum! {
    /// What the person does with the follow-ups picked.
    pub enum SettleAs {
        /// Not something to follow up. Only an open one can be ignored.
        Dismissed = "dismissed",
        /// Out of every list, open or not.
        Deleted = "deleted",
    }
}

/// The follow-ups picked, and what to do with them.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SettleAsk {
    pub to: SettleAs,
    pub follow_ups: Vec<Picked>,
}

/// One picked: its id, and where it stood as the person saw it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picked {
    pub id: String,
    pub state: FollowUpState,
}

/// A follow-up put from where it stood to where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Resettle {
    pub id: String,
    pub from: Standing,
    pub to: Standing,
}

/// What one batch changed, to take back.
struct Batch {
    id: String,
    changed: Vec<Resettle>,
}

/// The last batches, oldest first.
#[derive(Default)]
pub(crate) struct Settled(VecDeque<Batch>);

impl Settled {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

impl Steward {
    /// Ignore or delete the follow-ups picked. Ignoring passes over those that were settled when the
    /// person saw them; one that stands otherwise than they saw it is left as it is.
    pub fn settle_follow_ups(&self, ask: SettleAsk) -> Result<Value> {
        if ask.follow_ups.is_empty() {
            bail!("还没选跟进");
        }
        let at = now_ms();
        let mut seen = HashSet::new();
        let picked: Vec<Picked> = ask
            .follow_ups
            .into_iter()
            .filter(|p| ask.to == SettleAs::Deleted || p.state == FollowUpState::Open)
            .filter(|p| seen.insert(p.id.clone()))
            .collect();
        let mut asked = vec![];
        for p in &picked {
            let Some(f) = self.k.db.follow_up(&p.id)? else { continue };
            if f.state() == p.state && f.state() != FollowUpState::Deleted {
                let to = match ask.to {
                    SettleAs::Dismissed => Standing::Dismissed { at },
                    SettleAs::Deleted => Standing::Deleted { at },
                };
                asked.push(Resettle { id: f.id, from: f.standing, to });
            }
        }
        let changed = self.k.db.resettle_follow_ups(asked)?;
        let (n, left) = (changed.len(), picked.len() - changed.len());
        let l = self.k.language();
        let undo = (n > 0).then(|| {
            let id = new_id("b");
            let mut kept = self.state.settled.lock().unwrap();
            kept.0.push_back(Batch { id: id.clone(), changed });
            while kept.0.len() > KEPT {
                kept.0.pop_front();
            }
            id
        });
        if n > 0 {
            self.steward_changed();
        }
        let did = match ask.to {
            SettleAs::Dismissed => tr!(l, "忽略了 {n} 条", "Ignored {n}"),
            SettleAs::Deleted => tr!(l, "删除了 {n} 条", "Deleted {n}"),
        };
        Ok(json!({ "changed": n, "said": and_left(did, n, left, l), "undo": undo }))
    }

    /// Take batch `id` back: each follow-up as it stood before, but for those changed since. Once.
    pub fn undo_settled_follow_ups(&self, id: &str) -> Result<Value> {
        // Held to the end: a second undo of it at once finds it gone.
        let mut kept = self.state.settled.lock().unwrap();
        let at = kept.0.iter().position(|b| b.id == id).context("这一次已经撤销过，或者隔得太久，撤销不了了")?;
        let back: Vec<Resettle> = kept.0[at]
            .changed
            .iter()
            .map(|c| Resettle { id: c.id.clone(), from: c.to.clone(), to: c.from.clone() })
            .collect();
        let all = back.len();
        let n = self.k.db.resettle_follow_ups(back)?.len();
        kept.0.remove(at);
        drop(kept);
        if n > 0 {
            self.steward_changed();
        }
        let l = self.k.language();
        Ok(json!({ "changed": n, "said": and_left(tr!(l, "恢复了 {n} 条", "Restored {n}"), n, all - n, l) }))
    }
}

/// What was done (`did`, to `n`), and how many were left as they were for having changed meanwhile.
fn and_left(did: String, n: usize, left: usize, l: Lang) -> String {
    match (n, left) {
        (_, 0) => did,
        (0, _) => tr!(l, "什么也没动：这 {left} 条刚在别处处理过", "Nothing changed: {left} already settled elsewhere"),
        _ => tr!(
            l,
            "{did}，另外 {left} 条刚在别处处理过，没有动",
            "{did}; {left} already settled elsewhere and left as is"
        ),
    }
}

#[cfg(test)]
#[path = "settling_tests.rs"]
pub(crate) mod tests;
