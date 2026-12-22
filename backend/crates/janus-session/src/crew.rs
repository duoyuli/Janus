//! A goal run's team changed while it is under way: who stays as they are, who is taken in as they
//! are today, and who leaves (`Sessions::recrew`). What that means for the work is the run's.

use crate::{Member, Sessions};
use anyhow::{Error, Result, anyhow};
use janus_base::lang::Lang;
use janus_model::who::{MAX_CLONES, Team};
use std::cmp::Reverse;
use std::collections::HashSet;

/// The people of a run as a change leaves them.
pub struct Recrew {
    /// Everyone its snapshot keeps: who is in it, in the team's order, then those who left.
    pub everyone: Vec<Member>,
    pub joined: Vec<Member>,
    pub left: Vec<Member>,
}

/// The refusal of a team handed in as it was.
pub fn same_team(lang: Lang) -> Error {
    anyhow!(lang.pick(
        "队伍没有变：加人、减人或改分身数后再提交",
        "The team is the same: add or remove someone, or change how many of them work at once",
    ))
}

impl Sessions {
    /// `everyone` of a run once `team` is its team. Who is in it already stays as they are, on the
    /// Agent they went on on and in the version they were taken in; only those who join are taken
    /// as they are today, and their Agents have to run. Of someone's clones the ones with the least
    /// `load` leave, the last of them first.
    pub fn recrew(&self, everyone: &[Member], team: &Team, load: impl Fn(&str) -> usize) -> Result<Recrew> {
        let here: Vec<&Member> = everyone.iter().filter(|m| !m.left).collect();
        let mut stays: HashSet<&str> = HashSet::new();
        for seat in team.people() {
            let clones = if seat.who == team.lead { 1 } else { seat.clones.clamp(1, MAX_CLONES) } as usize;
            let mut theirs: Vec<&str> = here.iter().filter(|m| m.is(&seat.who)).map(|m| m.id.as_str()).collect();
            theirs.sort_by_key(|id| Reverse(load(id)));
            stays.extend(theirs.into_iter().take(clones));
        }
        let joined = self.startable(self.newcomers(team, everyone)?)?;
        let left: Vec<Member> = here
            .iter()
            .filter(|m| !stays.contains(m.id.as_str()))
            .map(|m| Member { left: true, ..(**m).clone() })
            .collect();
        if joined.is_empty() && left.is_empty() {
            return Err(same_team(self.k.language()));
        }
        let stayed = here.iter().filter(|m| stays.contains(m.id.as_str())).map(|m| (**m).clone());
        let mut now: Vec<Member> = stayed.chain(joined.iter().cloned()).collect();
        now.sort_by_key(|m| team.people().position(|s| m.is(&s.who)));
        // Someone who comes back is in it once, as they are today.
        let gone = everyone.iter().filter(|m| m.left && !joined.iter().any(|j| j.id == m.id)).cloned();
        let everyone = now.into_iter().chain(gone).chain(left.iter().cloned()).collect();
        Ok(Recrew { everyone, joined, left })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_library::testkit::people;
    use serde_json::{Value, json};

    fn team(seats: Value) -> Team {
        serde_json::from_value(json!({ "lead": { "employee": "pm" }, "seats": seats })).unwrap()
    }

    /// The people in it by id, `-` before those who left.
    fn ids(members: &[Member]) -> Vec<String> {
        members.iter().map(|m| format!("{}{}", if m.left { "-" } else { "" }, m.id)).collect()
    }

    /// Who stays keeps their snapshot; clones come and go by their work; someone back is taken in
    /// again under the id they had; an Agent is known by the one it joined as.
    #[test]
    fn a_changed_team_keeps_who_stays_as_they_are() {
        let dir = janus_base::testkit::scratch::dir("recrew");
        let s = crate::testkit::sessions(&dir);
        people(&s.library, &[("pm", true), ("dev", false), ("qa", false)]);
        let first = s
            .members_for(&team(
                json!([{ "employee": "pm" }, { "employee": "dev" }, { "agent": "codex-1", "job": "写测试" }]),
            ))
            .unwrap();
        let mut now = first;
        now[1].agent = "elsewhere".into();
        now[2].agent = "elsewhere".into();
        let idle = |_: &str| 0;

        let grown = s
            .recrew(
                &now,
                &team(json!([
                    { "employee": "pm" }, { "employee": "dev", "clones": 3 }, { "agent": "codex-1" }, { "employee": "qa" },
                ])),
                idle,
            )
            .unwrap();
        assert_eq!(ids(&grown.everyone), ["lead", "dev", "dev-2", "dev-3", "codex-1", "qa"]);
        assert_eq!(ids(&grown.joined), ["dev-2", "dev-3", "qa"]);
        assert!(grown.left.is_empty());
        let at = |r: &Recrew, id: &str| r.everyone.iter().find(|m| m.id == id).unwrap().clone();
        assert_eq!((at(&grown, "dev").agent.as_str(), at(&grown, "dev-2").name.as_str()), ("elsewhere", "dev #2"));
        assert_eq!(
            (at(&grown, "codex-1").agent.as_str(), at(&grown, "codex-1").duty.as_str()),
            ("elsewhere", "写测试")
        );

        // `dev-2` is at work: the idle ones leave.
        let two = team(json!([{ "employee": "pm" }, { "employee": "dev" }]));
        let shrunk = s.recrew(&grown.everyone, &two, |id| (id == "dev-2") as usize).unwrap();
        assert_eq!(ids(&shrunk.everyone), ["lead", "dev-2", "-dev", "-dev-3", "-codex-1", "-qa"]);
        let last = s.recrew(&grown.everyone, &two, idle).unwrap();
        assert_eq!(ids(&last.everyone)[..2], ["lead", "dev"], "with nothing to choose by, the first stays");

        let back = s
            .recrew(
                &shrunk.everyone,
                &team(json!([{ "employee": "pm" }, { "employee": "dev", "clones": 2 }, { "employee": "qa" }])),
                idle,
            )
            .unwrap();
        assert_eq!(ids(&back.everyone), ["lead", "dev-2", "dev-1", "qa", "-dev", "-dev-3", "-codex-1"]);
        assert!(!at(&back, "qa").left);

        assert!(
            s.recrew(
                &back.everyone,
                &team(json!([{ "employee": "pm" }, { "employee": "dev", "clones": 2 }, { "employee": "qa" }])),
                idle
            )
            .is_err(),
            "nothing changed"
        );
        assert!(
            s.recrew(&back.everyone, &team(json!([{ "employee": "pm" }, { "employee": "nobody" }])), idle).is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
