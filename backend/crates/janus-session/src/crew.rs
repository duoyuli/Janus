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
    /// `load` leave, the last of them first. The run is in `lang`.
    pub fn recrew(&self, everyone: &[Member], team: &Team, lang: Lang, load: impl Fn(&str) -> usize) -> Result<Recrew> {
        let here: Vec<&Member> = everyone.iter().filter(|m| !m.left).collect();
        let mut stays: HashSet<&str> = HashSet::new();
        for seat in team.people() {
            let clones = if seat.who == team.lead { 1 } else { seat.clones.clamp(1, MAX_CLONES) } as usize;
            let mut theirs: Vec<&str> = here.iter().filter(|m| m.is(&seat.who)).map(|m| m.id.as_str()).collect();
            theirs.sort_by_key(|id| Reverse(load(id)));
            stays.extend(theirs.into_iter().take(clones));
        }
        let joined = self.startable(self.newcomers(team, everyone, lang)?)?;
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

    /// Work calls a default digital employee by its name in the work's own language, and goes on
    /// so: another of someone in it is called as they are, whatever they are called by then.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_names
    #[test]
    fn a_default_keeps_the_name_it_joined_under() {
        let dir = janus_base::testkit::scratch::dir("recrew-names");
        let s = crate::testkit::sessions(&dir);
        people(&s.library, &[("pm", true)]);
        s.library.sync_seeds().unwrap();
        let bind = |id: &str| {
            let on = serde_json::from_value(json!({ "agent": "codex-1" })).unwrap();
            s.library.bind_employee(id, &on).unwrap();
        };
        bind("qiu-bojun");
        bind("lei-jun");
        let one = team(json!([{ "employee": "pm" }, { "employee": "qiu-bojun" }]));
        let named = |lang| s.members_for(&one, lang).unwrap()[1].name.clone();
        assert_eq!([named(Lang::Zh), named(Lang::En)], ["求伯君", "Bojun"]);

        let first = s.members_for(&one, Lang::En).unwrap();
        let mut renamed = json!(s.library.employee("qiu-bojun").unwrap());
        renamed["name"] = json!("老求");
        s.library.save_employee(&janus_base::testkit::input(renamed)).unwrap();
        let more =
            team(json!([{ "employee": "pm" }, { "employee": "qiu-bojun", "clones": 2 }, { "employee": "lei-jun" }]));
        let grown = s.recrew(&first, &more, Lang::En, |_| 0).unwrap();
        let names: Vec<&str> = grown.everyone.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["pm", "Bojun", "Bojun #2", "Junzi"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name of the person's that ends like a clone's number is all theirs: coming back, or getting
    /// another clone, they are not called like someone else in the run, also once renamed.
    #[test]
    fn a_number_in_someones_own_name_stays() {
        let dir = janus_base::testkit::scratch::dir("recrew-numbers");
        let s = crate::testkit::sessions(&dir);
        people(&s.library, &[("pm", true), ("a", false), ("b", false)]);
        let call = |id: &str, name: &str| {
            let mut draft = json!(s.library.employee(id).unwrap());
            draft["name"] = json!(name);
            s.library.save_employee(&janus_base::testkit::input(draft)).unwrap();
        };
        call("a", "Reviewer");
        call("b", "Reviewer #2");
        let with = |b: Value| team(json!([{ "employee": "pm" }, { "employee": "a" }, b]));
        let both = s.members_for(&with(json!({ "employee": "b" })), Lang::Zh).unwrap();
        call("b", "Someone");
        let names = |members: &[Member]| -> Vec<String> {
            members.iter().filter(|m| !m.left).map(|m| m.name.clone()).collect()
        };
        let without = team(json!([{ "employee": "pm" }, { "employee": "a" }]));
        let alone = s.recrew(&both, &without, Lang::Zh, |_| 0).unwrap().everyone;
        let back = s.recrew(&alone, &with(json!({ "employee": "b" })), Lang::Zh, |_| 0).unwrap().everyone;
        assert_eq!(names(&back), ["pm", "Reviewer", "Reviewer #2"]);
        let more = s.recrew(&both, &with(json!({ "employee": "b", "clones": 2 })), Lang::Zh, |_| 0).unwrap().everyone;
        assert_eq!(names(&more), ["pm", "Reviewer", "Reviewer #2", "Reviewer #2 #2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Who stays keeps their snapshot; clones come and go by their work; someone back is taken in
    /// again under the id they had; an Agent is known by the one it joined as.
    #[test]
    fn a_changed_team_keeps_who_stays_as_they_are() {
        let dir = janus_base::testkit::scratch::dir("recrew");
        let s = crate::testkit::sessions(&dir);
        people(&s.library, &[("pm", true), ("dev", false), ("qa", false)]);
        let first = s
            .members_for(
                &team(json!([{ "employee": "pm" }, { "employee": "dev" }, { "agent": "codex-1", "job": "写测试" }])),
                Lang::Zh,
            )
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
                Lang::Zh,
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
        let shrunk = s.recrew(&grown.everyone, &two, Lang::Zh, |id| (id == "dev-2") as usize).unwrap();
        assert_eq!(ids(&shrunk.everyone), ["lead", "dev-2", "-dev", "-dev-3", "-codex-1", "-qa"]);
        let last = s.recrew(&grown.everyone, &two, Lang::Zh, idle).unwrap();
        assert_eq!(ids(&last.everyone)[..2], ["lead", "dev"], "with nothing to choose by, the first stays");

        let back = s
            .recrew(
                &shrunk.everyone,
                &team(json!([{ "employee": "pm" }, { "employee": "dev", "clones": 2 }, { "employee": "qa" }])),
                Lang::Zh,
                idle,
            )
            .unwrap();
        assert_eq!(ids(&back.everyone), ["lead", "dev-2", "dev-1", "qa", "-dev", "-dev-3", "-codex-1"]);
        assert!(!at(&back, "qa").left);

        assert!(
            s.recrew(
                &back.everyone,
                &team(json!([{ "employee": "pm" }, { "employee": "dev", "clones": 2 }, { "employee": "qa" }])),
                Lang::Zh,
                idle,
            )
            .is_err(),
            "nothing changed"
        );
        assert!(
            s.recrew(&back.everyone, &team(json!([{ "employee": "pm" }, { "employee": "nobody" }])), Lang::Zh, idle)
                .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
